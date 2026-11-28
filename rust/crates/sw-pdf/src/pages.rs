//! Page operations (쪽 정리), ported from `applyPagePlan`, `addPicturePage`, `sheetGrid`, `pictureOf`, `turnBox`
//! and `ganPieces` in `web/pdf-editor.html`.
//!
//! A page edit makes a new document from a *plan*: one [`PlanStep`] per page of the new document, in order (a
//! page of this document, turned or not; a page of another PDF; or an A4 page of pictures). The new document has
//! a fresh catalog, keeps the title, and holds only what its pages use (as pdf-lib `copyPages` into
//! `PDFDocument.create()`). [`remap_items`] makes the placed items follow their page (and turn with it) and lays a
//! seal across pages again across the new page breaks.
use crate::build::{rebuild, Source};
use crate::geom::Placement;
use crate::model::{Fx, Gan, GanSide, Item};
use crate::util;
use crate::{Error, PdfDoc, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use lopdf::Object;
use std::collections::HashMap;
use std::io::Cursor;

pub const PT_PER_MM: f64 = 72.0 / 25.4;
/// A4 portrait in points, as the page has it
pub const A4: (f64, f64) = (595.28, 841.89);
/// margin around a picture page
pub const PAGE_MARGIN: f64 = 12.0 * PT_PER_MM;
/// gap between pictures on a sheet
pub const SHEET_GAP: f64 = 6.0 * PT_PER_MM;
/// pictures per page the app offers
pub const SHEET_PER: [usize; 4] = [1, 2, 4, 6];

/// A picture ready for a picture page: re-encoded as JPEG (quality 0.9) on white, orientation applied.
#[derive(Debug, Clone)]
pub struct SheetImage {
    pub jpeg: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

/// `pictureOf(src, maxSide)`: decodes a picture (PNG or JPEG; a phone photo's EXIF orientation applied), scales it
/// so its longer side is at most `max_side` pixels, flattens it onto white and encodes it as JPEG 0.9.
pub fn sheet_image(bytes: &[u8], max_side: u32) -> Result<SheetImage> {
    let dec = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?.into_decoder()?;
    let mut dec = dec;
    let orient = dec.orientation()?;
    let mut img = DynamicImage::from_decoder(dec)?;
    img.apply_orientation(orient);
    let (nw, nh) = (img.width(), img.height());
    let k = (max_side as f64 / nw.max(nh) as f64).min(1.0);
    let w = ((nw as f64 * k).round() as u32).max(1);
    let h = ((nh as f64 * k).round() as u32).max(1);
    let rgba: RgbaImage = if (w, h) == (nw, nh) {
        img.to_rgba8()
    } else {
        image::imageops::resize(&img.to_rgba8(), w, h, image::imageops::FilterType::Triangle)
    };
    Ok(SheetImage { jpeg: crate::embed::jpeg_bytes(&rgba, 90)?, w, h })
}

/// The largest side a picture keeps for `per` pictures a page (`imagesToPages`).
pub fn max_side_for(per: usize) -> u32 {
    if per > 2 { 1600 } else { 2400 }
}

/// `sheetGrid`: the grid (columns, rows) that shows these pictures largest.
pub fn sheet_grid(imgs: &[SheetImage], per: usize) -> (usize, usize) {
    let opts: &[(usize, usize)] = match per {
        1 => &[(1, 1)],
        2 => &[(1, 2), (2, 1)],
        4 => &[(2, 2)],
        6 => &[(2, 3), (3, 2)],
        _ => &[(1, 1)],
    };
    let (pw, ph) = A4;
    let area = |(c, r): (usize, usize)| {
        let cw = (pw - 2.0 * PAGE_MARGIN - (c as f64 - 1.0) * SHEET_GAP) / c as f64;
        let ch = (ph - 2.0 * PAGE_MARGIN - (r as f64 - 1.0) * SHEET_GAP) / r as f64;
        imgs.iter().fold(0.0, |s, im| {
            let k = (cw / im.w as f64).min(ch / im.h as f64);
            s + im.w as f64 * im.h as f64 * k * k
        })
    };
    let mut best = opts[0];
    for &g in &opts[1..] {
        if area(g) > area(best) {
            best = g;
        }
    }
    best
}

/// `addPicturePage`: where each picture goes on its A4 page (pdf-lib `drawImage` arguments, PDF space).
pub fn sheet_layout(imgs: &[SheetImage], per: usize) -> Vec<(&SheetImage, Placement)> {
    let (pw, ph) = A4;
    let (cols, rows) = sheet_grid(imgs, per);
    let cw = (pw - 2.0 * PAGE_MARGIN - (cols as f64 - 1.0) * SHEET_GAP) / cols as f64;
    let ch = (ph - 2.0 * PAGE_MARGIN - (rows as f64 - 1.0) * SHEET_GAP) / rows as f64;
    imgs.iter()
        .enumerate()
        .map(|(k, im)| {
            let (c, r) = (k % cols, k / cols);
            let s = (cw / im.w as f64).min(ch / im.h as f64);
            let (w, h) = (im.w as f64 * s, im.h as f64 * s);
            let x = PAGE_MARGIN + c as f64 * (cw + SHEET_GAP) + (cw - w) / 2.0;
            let top = PAGE_MARGIN + r as f64 * (ch + SHEET_GAP) + (ch - h) / 2.0;
            (im, Placement { x, y: ph - top - h, width: w, height: h, rotate: 0.0 })
        })
        .collect()
}

/// One page of the new document.
#[derive(Debug, Clone)]
pub enum PlanStep {
    /// page `page` of this document, turned `turn` quarter turns clockwise (0..=3)
    From { page: usize, turn: u8 },
    /// page `page` of the other document given to [`apply`]
    Ext { page: usize },
    /// an A4 portrait page with these pictures, `per` a page (1, 2, 4 or 6)
    Images { imgs: Vec<SheetImage>, per: usize },
}

/// A page edit's result: the new file and the plan that made it (for [`remap_items`]).
#[derive(Debug, Clone)]
pub struct PageEdit {
    pub bytes: Vec<u8>,
    pub plan: Vec<PlanStep>,
}

/// `applyPagePlan`: the new document for `plan`. `ext` is the other document `Ext` steps take pages from.
pub fn apply(doc: &PdfDoc, plan: &[PlanStep], ext: Option<&PdfDoc>) -> Result<Vec<u8>> {
    if plan.is_empty() {
        return Err(Error::NoPages);
    }
    let mut out = doc.doc.clone();
    let mut ext_pages: Vec<lopdf::ObjectId> = vec![];
    if plan.iter().any(|s| matches!(s, PlanStep::Ext { .. })) {
        let e = ext.ok_or_else(|| Error::Pdf("a page of another PDF was asked for but none was given".into()))?;
        let mut ed = e.doc.clone();
        ed.renumber_objects_with(out.max_id + 1);
        ext_pages = ed.get_pages().values().copied().collect();
        out.max_id = ed.max_id.max(out.max_id);
        out.objects.extend(ed.objects);
    }
    let mut sources = vec![];
    for s in plan {
        sources.push(match s {
            PlanStep::From { page, turn } => {
                if *page >= doc.page_count() {
                    return Err(Error::PageOutOfRange(*page));
                }
                Source::PageTurned(*page, *turn % 4)
            }
            PlanStep::Ext { page } => Source::Ext(*ext_pages.get(*page).ok_or(Error::PageOutOfRange(*page))?),
            PlanStep::Images { imgs, per } => Source::Sheet(imgs.clone(), *per),
        });
    }
    let title = doc.title().filter(|t| !t.is_empty()).map(|t| {
        let mut b = vec![0xFE, 0xFF];
        for u in t.encode_utf16() {
            b.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(b, lopdf::StringFormat::Hexadecimal)
    });
    rebuild(&mut out, doc, sources, title)?;
    util::save_modern(&mut out)
}

fn all(n: usize) -> Vec<PlanStep> {
    (0..n).map(|i| PlanStep::From { page: i, turn: 0 }).collect()
}

/// `movePageTo(from, to)`: the page at `from` moves to index `to`.
pub fn plan_move(n: usize, from: usize, to: usize) -> Vec<PlanStep> {
    let to = to.min(n.saturating_sub(1));
    let mut order: Vec<usize> = (0..n).collect();
    let p = order.remove(from);
    order.insert(to, p);
    order.into_iter().map(|i| PlanStep::From { page: i, turn: 0 }).collect()
}

/// The pages in a new order (`order[j]` = old index of new page j).
pub fn plan_reorder(order: &[usize]) -> Vec<PlanStep> {
    order.iter().map(|&i| PlanStep::From { page: i, turn: 0 }).collect()
}

/// `rotatePage(i)`: a quarter turn clockwise.
pub fn plan_rotate(n: usize, i: usize) -> Vec<PlanStep> {
    (0..n).map(|k| PlanStep::From { page: k, turn: u8::from(k == i) }).collect()
}

/// `deletePage`: every page but these.
pub fn plan_delete(n: usize, gone: &[usize]) -> Vec<PlanStep> {
    (0..n).filter(|k| !gone.contains(k)).map(|k| PlanStep::From { page: k, turn: 0 }).collect()
}

/// `addPagesFromPdfBytes`: every page of the other PDF after this document's pages.
pub fn plan_insert_pdf(n: usize, ext_pages: usize) -> Vec<PlanStep> {
    let mut p = all(n);
    p.extend((0..ext_pages).map(|k| PlanStep::Ext { page: k }));
    p
}

/// `imagesToPages`: the pictures `per` a page, after this document's pages.
pub fn plan_insert_images(n: usize, imgs: Vec<SheetImage>, per: usize) -> Vec<PlanStep> {
    let per = if SHEET_PER.contains(&per) { per } else { 1 };
    let mut p = all(n);
    for chunk in imgs.chunks(per) {
        p.push(PlanStep::Images { imgs: chunk.to_vec(), per });
    }
    p
}

fn edit(doc: &PdfDoc, plan: Vec<PlanStep>, ext: Option<&PdfDoc>) -> Result<PageEdit> {
    Ok(PageEdit { bytes: apply(doc, &plan, ext)?, plan })
}

/// Adds every page of `ext` at the end.
pub fn insert_pdf(doc: &PdfDoc, ext: &PdfDoc) -> Result<PageEdit> {
    edit(doc, plan_insert_pdf(doc.page_count(), ext.page_count()), Some(ext))
}

/// Adds pictures (PNG or JPEG bytes) as A4 pages at the end, one a page with a margin.
pub fn insert_images(doc: &PdfDoc, pictures: &[Vec<u8>]) -> Result<PageEdit> {
    images_per_page(doc, pictures, 1)
}

/// Adds pictures as A4 pages at the end, `per` (1, 2, 4 or 6) a page in the grid that shows them largest.
pub fn images_per_page(doc: &PdfDoc, pictures: &[Vec<u8>], per: usize) -> Result<PageEdit> {
    let per = if SHEET_PER.contains(&per) { per } else { 1 };
    let imgs = pictures.iter().map(|b| sheet_image(b, max_side_for(per))).collect::<Result<Vec<_>>>()?;
    edit(doc, plan_insert_images(doc.page_count(), imgs, per), None)
}

/// The pages in a new order (`order[j]` = old index of new page j).
pub fn reorder(doc: &PdfDoc, order: &[usize]) -> Result<PageEdit> {
    edit(doc, plan_reorder(order), None)
}

/// Turns page `i` a quarter turn clockwise.
pub fn rotate(doc: &PdfDoc, i: usize) -> Result<PageEdit> {
    if i >= doc.page_count() {
        return Err(Error::PageOutOfRange(i));
    }
    edit(doc, plan_rotate(doc.page_count(), i), None)
}

/// Removes pages (the app keeps at least one).
pub fn delete(doc: &PdfDoc, gone: &[usize]) -> Result<PageEdit> {
    edit(doc, plan_delete(doc.page_count(), gone), None)
}

/// These pages, in this order, as a new PDF (items are not drawn; for a range saved with its items use
/// [`crate::build`] with `pages`).
pub fn extract(doc: &PdfDoc, pages: &[usize]) -> Result<PageEdit> {
    edit(doc, plan_reorder(pages), None)
}

/// `parseRange("1-3, 5", n)`: page indices in order; `Ok(None)` = every page; `Err(())` = not understood.
#[allow(clippy::result_unit_err)]
pub fn parse_range(s: &str, n: usize) -> std::result::Result<Option<Vec<usize>>, ()> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let mut set = std::collections::BTreeSet::new();
    for part in s.split([',', '，']).map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.find(['-', '~', '–', '—']) {
            Some(i) => {
                let dash_len = part[i..].chars().next().unwrap().len_utf8();
                (part[..i].trim(), Some(part[i + dash_len..].trim()))
            }
            None => (part, None),
        };
        let num = |x: &str| if !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit()) { x.parse::<usize>().ok() } else { None };
        let mut a = num(a).ok_or(())?;
        let mut b = match b {
            Some(b) => num(b).ok_or(())?,
            None => a,
        };
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        if a < 1 || b > n {
            return Err(());
        }
        set.extend(a - 1..b);
    }
    if set.is_empty() {
        return Ok(None);
    }
    let list: Vec<usize> = set.into_iter().collect();
    Ok(if list.len() == n { None } else { Some(list) })
}

/// `turnBox`: a quarter turn clockwise of the page (`w` × `h` before the turn) carries an item's box along.
/// `upright`: a cover box, a slot or a repeated pattern keeps being an upright rectangle (w and h swap).
pub fn turn_box(o: &mut Item, _w: f64, h: f64, upright: bool) {
    let (cx, cy) = (o.x + o.w / 2.0, o.y + o.h / 2.0);
    let (ncx, ncy) = (h - cy, cx);
    if upright {
        std::mem::swap(&mut o.w, &mut o.h);
    } else {
        o.rot = (o.rot + 90.0) % 360.0;
    }
    o.x = ncx - o.w / 2.0;
    o.y = ncy - o.h / 2.0;
}

/// A seal across pages to lay again after a page edit (`gans` in `applyPagePlan`).
#[derive(Debug, Clone)]
pub struct GanGroup {
    pub asset_id: String,
    pub full_w: f64,
    pub y_frac: f64,
    pub fx: Fx,
    pub opacity: f64,
}

#[derive(Debug, Clone)]
pub struct Remapped {
    pub items: Vec<Item>,
    /// items whose page was removed
    pub dropped: usize,
    /// seals across pages, to lay again with [`gan_pieces`] over the new pages
    pub gans: Vec<GanGroup>,
}

/// Items follow their page (`applyPagePlan`): `old_sizes` are the displayed page sizes before the edit;
/// `upright(item)` is true for items that stay upright when their page turns (cover boxes, slots, patterns).
pub fn remap_items(items: &[Item], plan: &[PlanStep], old_sizes: &[(f64, f64)], upright: impl Fn(&Item) -> bool) -> Remapped {
    let mut where_: HashMap<usize, usize> = HashMap::new();
    for (j, s) in plan.iter().enumerate() {
        if let PlanStep::From { page, .. } = s {
            where_.insert(*page, j);
        }
    }
    let mut out = vec![];
    let mut gans: Vec<(String, GanGroup)> = vec![];
    let mut dropped = 0;
    for o0 in items {
        let Some(&(pw, ph)) = old_sizes.get(o0.page) else { continue };
        if let Some(g) = &o0.gan {
            if !gans.iter().any(|(k, _)| k == &g.g) {
                gans.push((
                    g.g.clone(),
                    GanGroup {
                        asset_id: o0.asset_id.clone().unwrap_or_default(),
                        full_w: o0.w * 2.0,
                        y_frac: (o0.y + o0.h / 2.0) / ph,
                        fx: o0.fx.clone(),
                        opacity: o0.opacity,
                    },
                ));
            }
            continue;
        }
        let Some(&j) = where_.get(&o0.page) else {
            dropped += 1;
            continue;
        };
        let mut o = o0.clone();
        o.page = j;
        let turn = match plan[j] {
            PlanStep::From { turn, .. } => turn,
            _ => 0,
        };
        let (mut w, mut h) = (pw, ph);
        let up = o0.cover.is_some() || o0.slot || upright(o0);
        for _ in 0..turn {
            turn_box(&mut o, w, h, up);
            std::mem::swap(&mut w, &mut h);
        }
        out.push(o);
    }
    Remapped { items: out, dropped, gans: gans.into_iter().map(|(_, g)| g).collect() }
}

/// `ganPieces`: a stamp `full_w` wide across every page break, centred at `y_frac` of each page's height. The
/// asset's pixel size (`aw` × `ah`) gives the height. `ids` makes new ids (the first call is the group id).
pub fn gan_pieces(
    g: &GanGroup,
    aw: f64,
    ah: f64,
    page_sizes: &[(f64, f64)],
    mut ids: impl FnMut() -> String,
) -> Vec<Item> {
    if page_sizes.len() < 2 {
        return vec![];
    }
    let gid = ids();
    let (w, h) = (g.full_w / 2.0, (g.full_w * ah) / aw);
    let mut out = vec![];
    for k in 0..page_sizes.len() - 1 {
        for (page, side) in [(k, GanSide::L), (k + 1, GanSide::R)] {
            let (pw, ph) = page_sizes[page];
            out.push(Item {
                id: ids(),
                asset_id: Some(g.asset_id.clone()),
                page,
                x: if side == GanSide::L { pw - w } else { 0.0 },
                y: (g.y_frac * ph - h / 2.0).min((ph - h).max(0.0)).max(0.0),
                w,
                h,
                rot: 0.0,
                opacity: g.opacity,
                fx: g.fx.clone(),
                gan: Some(Gan { g: gid.clone(), side }),
                cover: None,
                slot: false,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_like_the_page() {
        assert_eq!(parse_range("", 5), Ok(None));
        assert_eq!(parse_range("1-3, 5", 6), Ok(Some(vec![0, 1, 2, 4])));
        assert_eq!(parse_range("3~1", 6), Ok(Some(vec![0, 1, 2])));
        assert_eq!(parse_range("1-5", 5), Ok(None));
        assert_eq!(parse_range("0", 5), Err(()));
        assert_eq!(parse_range("2-9", 5), Err(()));
        assert_eq!(parse_range("a", 5), Err(()));
        assert_eq!(parse_range("2，4", 5), Ok(Some(vec![1, 3])));
        assert_eq!(parse_range("2 – 3", 5), Ok(Some(vec![1, 2])));
    }

    #[test]
    fn turn_box_quarter() {
        let mut o = Item { x: 10.0, y: 20.0, w: 100.0, h: 50.0, ..Default::default() };
        turn_box(&mut o, 600.0, 800.0, false);
        // centre (60, 45) → (800 - 45, 60)
        assert_eq!((o.x + o.w / 2.0, o.y + o.h / 2.0), (755.0, 60.0));
        assert_eq!(o.rot, 90.0);
        let mut c = Item { x: 10.0, y: 20.0, w: 100.0, h: 50.0, ..Default::default() };
        turn_box(&mut c, 600.0, 800.0, true);
        assert_eq!((c.w, c.h, c.rot), (50.0, 100.0, 0.0));
    }

    #[test]
    fn grid_choice() {
        let tall = SheetImage { jpeg: vec![], w: 300, h: 520 };
        let wide = SheetImage { jpeg: vec![], w: 900, h: 600 };
        assert_eq!(sheet_grid(&[tall.clone(), tall.clone()], 2), (2, 1));
        assert_eq!(sheet_grid(&[wide.clone(), wide.clone()], 2), (1, 2));
        assert_eq!(sheet_grid(&vec![tall; 6], 6), (3, 2));
    }

    #[test]
    fn plans() {
        let p = plan_move(4, 0, 2);
        let order: Vec<usize> = p.iter().map(|s| if let PlanStep::From { page, .. } = s { *page } else { 99 }).collect();
        assert_eq!(order, vec![1, 2, 0, 3]);
        let r = remap_items(
            &[Item { page: 0, x: 0.0, y: 0.0, w: 10.0, h: 10.0, ..Default::default() }, Item { page: 3, ..Default::default() }],
            &plan_delete(4, &[3]),
            &[(100.0, 100.0); 4],
            |_| false,
        );
        assert_eq!((r.items.len(), r.dropped), (1, 1));
    }

    #[test]
    fn gan_layout() {
        let g = GanGroup { asset_id: "s".into(), full_w: 100.0, y_frac: 0.42, fx: Fx::default(), opacity: 1.0 };
        let mut n = 0;
        let ps = gan_pieces(&g, 200.0, 200.0, &[(600.0, 800.0); 3], || {
            n += 1;
            format!("id{n}")
        });
        assert_eq!(ps.len(), 4);
        assert_eq!((ps[0].page, ps[0].x, ps[0].w, ps[0].h), (0, 550.0, 50.0, 100.0));
        assert_eq!((ps[1].page, ps[1].x), (1, 0.0));
        assert!((ps[0].y - (0.42 * 800.0 - 50.0)).abs() < 1e-9);
    }
}
