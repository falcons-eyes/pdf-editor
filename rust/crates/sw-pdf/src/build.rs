//! `buildPdf`: the saved file. Ported from `buildPdf`, `rebuildForSave`, `pagePicture` and `halfPng` in
//! `web/pdf-editor.html`.
//!
//! * Without a pages subset, cover boxes or a text-free copy, the original document is kept as it is and the
//!   items are drawn on top (the page's own drawing wrapped in `q … Q`, as pdf-lib does).
//! * Otherwise a new document is made from the kept pages, in order. Pages with a cover box, and every page of a
//!   text-free copy, are replaced by a picture of the page (a JPEG at quality 0.9 on a new upright page of the
//!   displayed size), so nothing of their original content (text, vectors, images, annotations) reaches the
//!   file. The picture comes from sw-render ([`BuildOptions::cover_pages`]); build() burns the cover boxes into
//!   it again before encoding, so a box is gone from the file even if the renderer didn't draw it.
//! * Then the No AI notice, last, so it lands on whatever pages the file ends up with.
use crate::embed;
use crate::fx;
use crate::geom::{PageGeom, Placement};
use crate::model::{AssetSource, CoverFill, DrawCtx, GanSide, ImageKind, Item};
use crate::util::{self, add_resource, append_content, flate_stream, name, q_streams, wrap_contents};
use crate::{AiNotice, Error, PdfDoc, Result};
use image::RgbaImage;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The page renders a page saved as a picture at about 200 dpi (`PICTURE_DPI`) …
pub const PICTURE_DPI: f64 = 200.0;
/// … and at most 16 million pixels (`MAX_CANVAS_PX`).
pub const MAX_PICTURE_PX: f64 = 16e6;
/// JPEG quality of a page saved as a picture (`toBlob("image/jpeg", 0.9)`).
pub const PICTURE_JPEG_QUALITY: u8 = 90;

#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// page indices to save, in order; all pages when None (a range of pages saved as its own file)
    pub pages: Option<Vec<usize>>,
    /// every page as a picture (text-free copy)
    pub text_free: bool,
    /// the No AI notice
    pub ai: Option<AiNotice>,
    /// pictures of pages, as displayed (sw-render at [`picture_scale`]): needed for every page in
    /// [`picture_pages`] that is kept (here or in [`cover_jpegs`](Self::cover_jpegs)). Cover boxes are burned in
    /// again by build(). Several pages are encoded side by side.
    pub cover_pages: Vec<(usize, RgbaImage)>,
    /// the same pictures already encoded as JPEG (quality [`PICTURE_JPEG_QUALITY`], e.g. sw-render
    /// `RenderDoc::text_free_jpegs` / `page_pictures_jpeg`), so a text-free copy never holds every page's pixels
    /// at once. Used as they are for pages without a cover box. A page with a cover box is decoded, its boxes
    /// burned in and encoded again (so a box can't be missing from the file), which costs a decode: for those
    /// pages [`cover_pages`](Self::cover_pages) is cheaper. When a page is in both, `cover_pages` wins.
    pub cover_jpegs: Vec<(usize, Vec<u8>)>,
}

/// The pages saved as pictures (`picturePages`): those with a cover box, or every page for the text-free copy.
pub fn picture_pages(page_count: usize, items: &[Item], text_free: bool) -> BTreeSet<usize> {
    if text_free {
        return (0..page_count).collect();
    }
    items.iter().filter(|o| o.cover.is_some() && o.page < page_count).map(|o| o.page).collect()
}

/// The scale (pixels per point) the page renders a picture page at: 200 dpi, capped at 16 Mpx.
pub fn picture_scale(w: f64, h: f64) -> f64 {
    let mut s = PICTURE_DPI / 72.0;
    let px = w * h * s * s;
    if px > MAX_PICTURE_PX {
        s *= (MAX_PICTURE_PX / px).sqrt();
    }
    s
}

/// Fills the cover boxes of `page` into its picture (`pagePicture`): each box turned by its `rot` about its
/// centre, a pixel past the edge so nothing peeks out. `pw`, `ph`: the page's displayed size in points.
pub fn burn_covers(img: &mut RgbaImage, pw: f64, ph: f64, page: usize, items: &[Item]) {
    let (iw, ih) = img.dimensions();
    let sx = iw as f64 / pw.max(1e-9);
    let sy = ih as f64 / ph.max(1e-9);
    let s = sx.min(sy); // the page draws at one scale; ceil() makes the canvas at most a pixel larger
    for o in items.iter().filter(|o| o.page == page) {
        let Some(fill) = o.cover else { continue };
        let px = if fill == CoverFill::White { [255, 255, 255, 255] } else { [0, 0, 0, 255] };
        let (cx, cy) = ((o.x + o.w / 2.0) * s, (o.y + o.h / 2.0) * s);
        let (hw, hh) = (o.w / 2.0 * s + 1.0, o.h / 2.0 * s + 1.0);
        let t = o.rot.to_radians();
        let (c, sn) = (t.cos(), t.sin());
        let ex = hw * c.abs() + hh * sn.abs();
        let ey = hw * sn.abs() + hh * c.abs();
        let x0 = ((cx - ex).floor().max(0.0)) as u32;
        let y0 = ((cy - ey).floor().max(0.0)) as u32;
        let x1 = ((cx + ex).ceil().min(iw as f64)) as u32;
        let y1 = ((cy + ey).ceil().min(ih as f64)) as u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f64 + 0.5 - cx;
                let dy = y as f64 + 0.5 - cy;
                // into the box's frame (canvas rotate: clockwise in y-down space)
                let lx = dx * c + dy * sn;
                let ly = -dx * sn + dy * c;
                if lx.abs() <= hw && ly.abs() <= hh {
                    img.put_pixel(x, y, image::Rgba(px));
                }
            }
        }
    }
}

/// One output page: where it is in the new document and how items map onto it.
pub(crate) struct OutPage {
    pub id: ObjectId,
    pub geom: PageGeom,
    pub flat: bool,
}

/// Builds the file the page's Save makes. `assets` gives each item's picture.
pub fn build<A: AssetSource + ?Sized>(doc: &PdfDoc, items: &[Item], assets: &A, opts: &BuildOptions) -> Result<Vec<u8>> {
    let n = doc.page_count();
    if n == 0 {
        return Err(Error::NoPages);
    }
    let keep: Vec<usize> = opts.pages.clone().unwrap_or_else(|| (0..n).collect());
    if keep.is_empty() {
        return Err(Error::NoPages);
    }
    if let Some(&bad) = keep.iter().find(|&&i| i >= n) {
        return Err(Error::PageOutOfRange(bad));
    }
    let as_pic = picture_pages(n, items, opts.text_free);
    let fresh = opts.pages.is_some() || keep.iter().any(|i| as_pic.contains(i));
    let mut out = doc.doc.clone();
    let pages: Vec<OutPage> = if fresh {
        let rasters: HashMap<usize, &RgbaImage> = opts.cover_pages.iter().map(|(i, img)| (*i, img)).collect();
        let jpegs: HashMap<usize, &Vec<u8>> = opts.cover_jpegs.iter().map(|(i, j)| (*i, j)).collect();
        let todo: Vec<usize> = keep.iter().copied().filter(|i| as_pic.contains(i)).collect();
        if let Some(&i) = todo.iter().find(|i| !rasters.contains_key(i) && !jpegs.contains_key(i)) {
            return Err(Error::MissingRaster(i));
        }
        let covered = |i: usize| items.iter().any(|o| o.page == i && o.cover.is_some());
        let encode = |i: usize, threads: usize| -> Result<Vec<u8>> {
            let (pw, ph) = doc.geoms[i].size();
            let decoded;
            let img: &RgbaImage = match (rasters.get(&i), jpegs.get(&i)) {
                (Some(img), _) => img,
                (None, Some(j)) if !covered(i) => return Ok((*j).clone()),
                (None, Some(j)) => {
                    decoded = embed::decode_any(j)?;
                    &decoded
                }
                (None, None) => return Err(Error::MissingRaster(i)),
            };
            if covered(i) {
                let mut img = img.clone();
                burn_covers(&mut img, pw, ph, i, items);
                embed::jpeg_bytes_with(&img, PICTURE_JPEG_QUALITY, threads)
            } else {
                embed::jpeg_bytes_with(img, PICTURE_JPEG_QUALITY, threads)
            }
        };
        // one page: its picture is encoded in bands on several threads; several: the pages side by side
        let workers = embed::default_threads().min(todo.len()).max(1);
        let encoded: Vec<Result<Vec<u8>>> = if workers <= 1 {
            todo.iter().map(|&i| encode(i, embed::default_threads())).collect()
        } else {
            let next = std::sync::atomic::AtomicUsize::new(0);
            let mut got: Vec<(usize, Result<Vec<u8>>)> = std::thread::scope(|s| {
                let hs: Vec<_> = (0..workers)
                    .map(|_| {
                        let (next, todo, encode) = (&next, &todo, &encode);
                        s.spawn(move || {
                            let mut mine = vec![];
                            loop {
                                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                if k >= todo.len() {
                                    break mine;
                                }
                                mine.push((k, encode(todo[k], 1)));
                            }
                        })
                    })
                    .collect();
                hs.into_iter().flat_map(|h| h.join().expect("JPEG worker panicked")).collect()
            });
            got.sort_by_key(|(k, _)| *k);
            got.into_iter().map(|(_, r)| r).collect()
        };
        let mut pics = HashMap::new();
        for (&i, r) in todo.iter().zip(encoded) {
            pics.insert(i, r?);
        }
        let plan: Vec<Source> = keep
            .iter()
            .map(|&i| match pics.remove(&i) {
                Some(jpeg) => Source::Picture { size: doc.geoms[i].size(), jpeg },
                None => Source::Page(i),
            })
            .collect();
        rebuild(&mut out, doc, plan, None)?
    } else {
        doc.page_ids
            .iter()
            .zip(&doc.geoms)
            .map(|(&id, g)| OutPage { id, geom: g.clone(), flat: false })
            .collect()
    };
    let where_: HashMap<usize, usize> = keep.iter().enumerate().map(|(j, &i)| (i, j)).collect();

    // items, page by page in the order they were placed
    let mut embedded: HashMap<(String, bool, Option<String>, Option<GanSide>), ObjectId> = HashMap::new();
    let mut ops: Vec<String> = vec![String::new(); pages.len()];
    let mut gs: Vec<HashMap<u64, String>> = vec![HashMap::new(); pages.len()];
    for o in items {
        if o.cover.is_some() || o.slot {
            continue;
        }
        let Some(&j) = where_.get(&o.page) else { continue };
        let Some(a) = assets.image(o, DrawCtx { page: j + 1, pages: keep.len() }) else { continue };
        let side = o.gan.as_ref().map(|g| g.side);
        let key = (a.id.clone(), o.fx.remove_bg, o.fx.ink.clone(), side);
        let xobj = match embedded.get(&key) {
            Some(&id) => id,
            None => {
                let plain = !o.fx.remove_bg && o.fx.ink.is_none();
                let id = if let Some(side) = side {
                    let mut img = embed::decode_any(&a.bytes)?;
                    fx::apply(&mut img, &o.fx);
                    embed::rgba(&mut out, &fx::half(&img, side))
                } else if plain && a.kind == ImageKind::Jpeg {
                    embed::jpeg(&mut out, &a.bytes)?
                } else if plain {
                    embed::png(&mut out, &a.bytes)?
                } else {
                    let mut img = embed::decode_any(&a.bytes)?;
                    fx::apply(&mut img, &o.fx);
                    embed::rgba(&mut out, &img)
                };
                embedded.insert(key, id);
                id
            }
        };
        let p = &pages[j];
        let pl = Placement::of(o.x, o.y, o.w, o.h, o.rot, &p.geom, p.flat);
        let im = add_resource(&mut out, p.id, "XObject", "SwIm", Object::Reference(xobj));
        let opacity = o.opacity.clamp(0.0, 1.0);
        let gs_name = match gs[j].get(&opacity.to_bits()) {
            Some(g) => g.clone(),
            None => {
                let mut d = Dictionary::new();
                d.set("Type", name("ExtGState"));
                d.set("ca", Object::Real(opacity as f32));
                let g = add_resource(&mut out, p.id, "ExtGState", "SwGs", Object::Dictionary(d));
                gs[j].insert(opacity.to_bits(), g.clone());
                g
            }
        };
        ops[j] += &format!("q\n/{gs_name} gs\n{}/{im} Do\nQ\n", pl.ops());
    }
    let (q, qq) = if ops.iter().any(|s| !s.is_empty()) { q_streams(&mut out) } else { ((0, 0), (0, 0)) };
    for (j, s) in ops.iter().enumerate() {
        if s.is_empty() {
            continue;
        }
        wrap_contents(&mut out, pages[j].id, q, qq);
        append_content(&mut out, pages[j].id, s.as_bytes());
    }

    if let Some(ai) = opts.ai {
        crate::ai::add_notice(&mut out, ai)?;
    }
    util::save_modern(&mut out)
}

/// [`build`] for the store's items (`sw_model::Item`, e.g. `documents.json` → `overlays`).
pub fn build_model<A: AssetSource + ?Sized>(doc: &PdfDoc, items: &[sw_model::Item], assets: &A, opts: &BuildOptions) -> Result<Vec<u8>> {
    build(doc, &crate::model::items_from_model(items), assets, opts)
}

/// A page of a rebuilt document.
pub(crate) enum Source {
    /// page i of the source, turned by `turn` quarter turns clockwise
    Page(usize),
    PageTurned(usize, u8),
    /// page k of another document (its objects already merged into the output)
    Ext(ObjectId),
    /// a picture page of this displayed size (points)
    Picture { size: (f64, f64), jpeg: Vec<u8> },
    /// an A4 page of pictures (receipts sheet)
    Sheet(Vec<crate::pages::SheetImage>, usize),
}

const INHERITABLE: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

/// A new document holding only `plan`'s pages (pdf-lib `PDFDocument.create` + `copyPages` + `addPage`): a fresh
/// catalog and page tree, no `/Info` (except `title`), and nothing the kept pages don't use. References to pages
/// that aren't kept, and to annotations of pages that aren't kept as they are, become null, so the content of a
/// page that was left out or saved as a picture can't ride along through a link or a form field.
pub(crate) fn rebuild(out: &mut Document, src: &PdfDoc, plan: Vec<Source>, title: Option<Object>) -> Result<Vec<OutPage>> {
    let root = out.new_object_id();
    let mut kids = vec![];
    let mut pages = vec![];
    let mut used: HashSet<ObjectId> = HashSet::new();
    for s in plan {
        match s {
            Source::Page(i) | Source::PageTurned(i, _) => {
                let turn = if let Source::PageTurned(_, t) = s { t } else { 0 };
                let orig = src.page_ids[i];
                let mut d = out.get_dictionary(orig)?.clone();
                for k in INHERITABLE {
                    if !d.has(k) {
                        if let Some(v) = util::inherited(&src.doc, orig, k) {
                            d.set(k.to_vec(), v);
                        }
                    }
                }
                d.set("Parent", Object::Reference(root));
                if turn % 4 != 0 {
                    let a = d.get(b"Rotate").ok().and_then(util::num).unwrap_or(0.0) as i64;
                    d.set("Rotate", ((a + 90 * turn as i64) % 360 + 360) % 360);
                }
                let id = if used.insert(orig) {
                    *out.get_object_mut(orig)? = Object::Dictionary(d);
                    orig
                } else {
                    out.add_object(Object::Dictionary(d))
                };
                kids.push(Object::Reference(id));
                pages.push(OutPage { id, geom: PageGeom::of(out, id), flat: false });
            }
            Source::Ext(id) => {
                let mut d = out.get_dictionary(id)?.clone();
                for k in INHERITABLE {
                    if !d.has(k) {
                        if let Some(v) = util::inherited(out, id, k) {
                            d.set(k.to_vec(), v);
                        }
                    }
                }
                d.set("Parent", Object::Reference(root));
                *out.get_object_mut(id)? = Object::Dictionary(d);
                kids.push(Object::Reference(id));
                pages.push(OutPage { id, geom: PageGeom::of(out, id), flat: false });
            }
            Source::Picture { size: (w, h), jpeg } => {
                let im = embed::jpeg(out, &jpeg)?;
                let id = picture_page(out, root, w, h, &[(im, Placement { x: 0.0, y: 0.0, width: w, height: h, rotate: 0.0 })]);
                kids.push(Object::Reference(id));
                pages.push(OutPage { id, geom: PageGeom::upright(w, h), flat: true });
            }
            Source::Sheet(imgs, per) => {
                let mut placed = vec![];
                for (im, pl) in crate::pages::sheet_layout(&imgs, per) {
                    placed.push((embed::jpeg(out, &im.jpeg)?, pl));
                }
                let (w, h) = crate::pages::A4;
                let id = picture_page(out, root, w, h, &placed);
                kids.push(Object::Reference(id));
                // a new page: items map onto it like any upright page
                pages.push(OutPage { id, geom: PageGeom::upright(w, h), flat: false });
            }
        }
    }
    // what is dropped: pages not kept as they are, the old page tree, and annotations only those pages had
    let kept: HashSet<ObjectId> = pages.iter().filter(|p| !p.flat).map(|p| p.id).collect();
    let mut kept_annots: HashSet<ObjectId> = HashSet::new();
    for &id in &kept {
        kept_annots.extend(annot_ids(out, id));
    }
    let mut drop: HashSet<ObjectId> = HashSet::new();
    for &id in &src.page_ids {
        if !kept.contains(&id) {
            drop.insert(id);
            drop.extend(annot_ids(&src.doc, id).into_iter().filter(|a| !kept_annots.contains(a)));
        }
    }
    for (&id, o) in &src.doc.objects {
        if let Ok(d) = o.as_dict() {
            let ty = d.get(b"Type").and_then(|t| t.as_name()).ok();
            if ty == Some(b"Pages".as_slice()) {
                drop.insert(id);
            }
            // a stray page object outside the page tree (pdf-lib's copyPages makes one for each page a link points
            // to, so files edited by the Electron app have them): drop it too, or a link drags its text along
            if ty == Some(b"Page".as_slice()) && !kept.contains(&id) && !src.page_ids.contains(&id) {
                drop.insert(id);
                drop.extend(annot_ids(&src.doc, id).into_iter().filter(|a| !kept_annots.contains(a)));
            }
        }
    }
    util::null_refs(out, &drop);

    let count = kids.len() as i64;
    let mut pd = Dictionary::new();
    pd.set("Type", name("Pages"));
    pd.set("Kids", Object::Array(kids));
    pd.set("Count", count);
    out.objects.insert(root, Object::Dictionary(pd));
    let mut cat = Dictionary::new();
    cat.set("Type", name("Catalog"));
    cat.set("Pages", Object::Reference(root));
    let cat_id = out.add_object(Object::Dictionary(cat));
    let mut trailer = Dictionary::new();
    trailer.set("Root", Object::Reference(cat_id));
    if let Some(t) = title {
        let mut info = Dictionary::new();
        info.set("Title", t);
        let info_id = out.add_object(Object::Dictionary(info));
        trailer.set("Info", Object::Reference(info_id));
    }
    out.trailer = trailer;
    out.prune_objects();
    Ok(pages)
}

fn annot_ids(doc: &Document, page: ObjectId) -> Vec<ObjectId> {
    let Ok(d) = doc.get_dictionary(page) else { return vec![] };
    let Ok(a) = d.get(b"Annots") else { return vec![] };
    match util::deref(doc, a) {
        Object::Array(list) => list.iter().filter_map(|o| o.as_reference().ok()).collect(),
        _ => vec![],
    }
}

/// A new upright page `[0 0 w h]` with pictures drawn on it (pdf-lib `addPage([w, h])` + `drawImage`).
fn picture_page(out: &mut Document, parent: ObjectId, w: f64, h: f64, imgs: &[(ObjectId, Placement)]) -> ObjectId {
    let mut xo = Dictionary::new();
    let mut ops = String::new();
    for (k, (im, pl)) in imgs.iter().enumerate() {
        let nm = format!("SwIm{}", k + 1);
        xo.set(nm.clone(), Object::Reference(*im));
        ops += &format!("q\n{}/{nm} Do\nQ\n", pl.ops());
    }
    let content = out.add_object(flate_stream(Dictionary::new(), ops.as_bytes()));
    let mut res = Dictionary::new();
    res.set("XObject", Object::Dictionary(xo));
    let mut d = Dictionary::new();
    d.set("Type", name("Page"));
    d.set("Parent", Object::Reference(parent));
    d.set("MediaBox", Object::Array(vec![0.into(), 0.into(), Object::Real(w as f32), Object::Real(h as f32)]));
    d.set("Resources", Object::Dictionary(res));
    d.set("Contents", Object::Reference(content));
    out.add_object(Object::Dictionary(d))
}
