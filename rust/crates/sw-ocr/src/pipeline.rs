//! The page loop with the app's priors (spec "Priors"): skip pages that have real text (but still read photos
//! pasted onto them), straighten cards, read every remaining page in full, turn sideways photos upright, re-read
//! candidate fields from the best source at a higher resolution with a few shifted crops, and carry confirmed
//! field positions over to pages of the same size. What counts as personal data is the caller's call:
//! candidates come in through a callback.
//!
//! Reading happens in an upright frame (the image turned so its text runs left to right, and for cards also
//! flattened); page text, line order and field crops are all worked out there, and only the final boxes are
//! mapped back to the caller's space (view points for a PDF, pixels for a photo).

use crate::field::{FieldRead, FieldRequest, FieldSpec};
use crate::presets::{preset, DocKind};
use crate::rectify::{find_document, rectify};
use crate::{Error, OcrEngine, OcrLine, OcrPage, OcrRequest, Quad, Result};
use image::RgbaImage;
use imageproc::geometric_transformations::{rotate180, rotate270, rotate90, Projection};
use std::sync::atomic::{AtomicBool, Ordering};
use sw_model::PageText;
use sw_render::{PageImage, RenderDoc};

#[derive(Clone, Debug)]
pub struct PipelineOptions {
    /// Free reads render the page so its long side is this many pixels (photos are scaled down to it too).
    pub render_long_side: u32,
    /// Re-reads render the page at this scale (pixels per point) when the region is not inside a photo, capped
    /// at `MAX_REREAD_PX` pixels.
    pub reread_scale: f32,
    /// Crops per re-read (the region, then shifted up and down by 4% of its height, …); majority wins.
    pub jitter: u8,
    /// What the user said the document is (copy for one use); `Other` for anything else.
    pub kind: DocKind,
    /// Words the user typed.
    pub words: Vec<String>,
}

impl Default for PipelineOptions {
    fn default() -> Self {
        PipelineOptions { render_long_side: 1600, reread_scale: 3.0, jitter: 3, kind: DocKind::Other, words: vec![] }
    }
}

/// A re-read never renders more pixels than this (a scan whose MediaBox is in pixels would otherwise be huge).
pub const MAX_REREAD_PX: f64 = 40e6;
/// Photos are read at full resolution up to this long side, scaled down beyond it (a 48 MP photo would not be).
pub const MAX_PHOTO_SIDE: u32 = 4096;
/// Photos on a text page smaller than this share of the page, or than 32 px on a side, are not read.
const MIN_PHOTO_SHARE: f32 = 0.02;

/// A field to read again: a region in view space (points; for a photo, its pixels) and what it should hold.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub page: usize,
    pub region: Quad,
    pub spec: &'static FieldSpec,
}

/// A photo pasted onto a page that has real text: where it sits (view space) and what it says (view space).
#[derive(Debug)]
pub struct ImageText {
    pub view_quad: Quad,
    pub text: PageText,
    /// The engine failed on this photo: it is unread, not clean.
    pub failed: Option<Error>,
}

#[derive(Debug)]
pub enum PageResult {
    /// The page has real text, which the find code reads; photos on it were read here.
    HasText { images: Vec<ImageText> },
    /// OCR text (view space) and the field re-reads (their chars in view space too). `rough`: the document kind
    /// has a known outline but none was found, so preset fields sit at fractions of the whole photo.
    Read { text: PageText, fields: Vec<(Candidate, FieldRead)>, rough: bool },
    /// The engine failed on this page: show it as unread, never as clean.
    Failed(Error),
}

/// The scale to render a `size` (points) page at: `wanted`, or less so that it stays under `max_px` pixels.
pub fn capped_scale(size: (f32, f32), wanted: f32, max_px: f64) -> f32 {
    let px = size.0 as f64 * size.1 as f64 * (wanted as f64).powi(2);
    if px <= max_px {
        wanted
    } else {
        (wanted as f64 * (max_px / px).sqrt()) as f32
    }
}

/// Quarter turns clockwise that make an image upright, and the image's size before turning.
#[derive(Clone, Copy, Debug)]
struct Turn {
    n: u8,
    w: f32,
    h: f32,
}

impl Turn {
    fn image(&self, img: &RgbaImage) -> RgbaImage {
        match self.n {
            1 => rotate90(img),
            2 => rotate180(img),
            3 => rotate270(img),
            _ => img.clone(),
        }
    }
    /// Source point → upright point.
    fn fwd(&self, p: [f32; 2]) -> [f32; 2] {
        match self.n {
            1 => [self.h - p[1], p[0]],
            2 => [self.w - p[0], self.h - p[1]],
            3 => [p[1], self.w - p[0]],
            _ => p,
        }
    }
    /// Upright point → source point.
    fn back(&self, p: [f32; 2]) -> [f32; 2] {
        match self.n {
            1 => [p[1], self.h - p[0]],
            2 => [self.w - p[0], self.h - p[1]],
            3 => [self.w - p[1], p[0]],
            _ => p,
        }
    }
}

pub struct Pipeline<'e> {
    engine: &'e dyn OcrEngine,
    opts: PipelineOptions,
}

/// Lines with conf ≥ 0.5 below this count mean "maybe sideways".
const MIN_GOOD_LINES: usize = 2;

fn map_quad(q: &Quad, f: &dyn Fn([f32; 2]) -> [f32; 2]) -> Quad {
    q.map(f)
}

fn map_text(t: &mut PageText, f: &dyn Fn([f32; 2]) -> [f32; 2]) {
    for b in t.boxes.iter_mut().flatten() {
        b.quad = b.quad.map(f);
    }
}

fn map_read(r: &mut FieldRead, f: &dyn Fn([f32; 2]) -> [f32; 2]) {
    for c in &mut r.chars {
        c.quad = c.quad.map(f);
    }
}

fn bounds(q: &Quad) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in q {
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    b
}

fn rect(b: [f32; 4]) -> Quad {
    [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
}

fn is_blank(img: &RgbaImage) -> bool {
    let first = img.get_pixel(0, 0);
    img.pixels().step_by(97).all(|p| p.0.iter().zip(first.0).all(|(a, b)| a.abs_diff(b) < 24))
}

/// `img` scaled down so its long side is at most `max`, and the factor applied.
fn fit(img: &RgbaImage, max: u32) -> (std::borrow::Cow<'_, RgbaImage>, f32) {
    let (w, h) = img.dimensions();
    if w.max(h) <= max {
        return (std::borrow::Cow::Borrowed(img), 1.0);
    }
    let k = max as f32 / w.max(h) as f32;
    let small = image::imageops::resize(img, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle);
    (std::borrow::Cow::Owned(small), k)
}

/// `img` as black ink on white paper, without its specks and grain: grey, a 3×3 maximum filter (the paper grows over
/// lone specks up to 2 px across, the grain and the edges of strokes), a 3×3 minimum filter (strokes 3 px and wider
/// grow back to their width), then a threshold between paper and ink (Otsu's). On a fax or a noisy scan, grain and
/// specks can make Vision's accurate level read nothing at all; this image it reads.
pub fn clean_scan(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let grey: Vec<u8> = img.pixels().map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8) as u8).collect();
    let open = filter3(&filter3(&grey, w as usize, h as usize, std::cmp::max), w as usize, h as usize, std::cmp::min);
    let t = otsu(&open);
    let mut out = RgbaImage::new(w, h);
    for (p, v) in out.pixels_mut().zip(open) {
        let v = if v > t { 255 } else { 0 };
        *p = image::Rgba([v, v, v, 255]);
    }
    out
}

/// `img` (black and white, as [`clean_scan`] makes it) without the black that runs in from its edges: a strip of desk
/// or shadow left inside corners set a little wide would otherwise frame the page in thick black. Black pixels joined
/// to the edge (4-connected) turn white, but only within `band` of the shorter side from the edge, so ink that merely
/// comes near the edge stays, and so does anything further in.
pub fn clear_edges(img: &mut RgbaImage, band: f32) {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return;
    }
    let b = ((w.min(h) as f32 * band).ceil() as u32).max(1);
    let near = |x: u32, y: u32| x < b || y < b || x + b >= w || y + b >= h;
    let dark = |img: &RgbaImage, x: u32, y: u32| img.get_pixel(x, y)[0] < 128;
    let mut stack: Vec<(u32, u32)> = Vec::new();
    for x in 0..w {
        stack.push((x, 0));
        stack.push((x, h - 1));
    }
    for y in 0..h {
        stack.push((0, y));
        stack.push((w - 1, y));
    }
    while let Some((x, y)) = stack.pop() {
        if !near(x, y) || !dark(img, x, y) {
            continue;
        }
        img.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
        if x > 0 {
            stack.push((x - 1, y));
        }
        if y > 0 {
            stack.push((x, y - 1));
        }
        if x + 1 < w {
            stack.push((x + 1, y));
        }
        if y + 1 < h {
            stack.push((x, y + 1));
        }
    }
}

/// The grey level that best splits `px` into two classes (Otsu: the largest between-class variance); 0 for an
/// image of one level, so it all reads as paper.
fn otsu(px: &[u8]) -> u8 {
    let mut hist = [0f64; 256];
    for &v in px {
        hist[v as usize] += 1.0;
    }
    let n = px.len() as f64;
    let total: f64 = hist.iter().enumerate().map(|(i, c)| i as f64 * c).sum();
    let (mut wb, mut sb, mut best, mut t) = (0f64, 0f64, 0f64, 0u8);
    for (i, &c) in hist.iter().enumerate() {
        wb += c;
        if wb == 0.0 {
            continue;
        }
        let wf = n - wb;
        if wf == 0.0 {
            break;
        }
        sb += i as f64 * c;
        let between = wb * wf * (sb / wb - (total - sb) / wf).powi(2);
        if between > best {
            best = between;
            t = i as u8;
        }
    }
    t
}

/// `f` over each pixel's 3×3 neighbourhood (rows, then columns), clipped at the edges.
fn filter3(src: &[u8], w: usize, h: usize, f: fn(u8, u8) -> u8) -> Vec<u8> {
    let mut rows = vec![0u8; w * h];
    for (r, out) in src.chunks_exact(w).zip(rows.chunks_exact_mut(w)) {
        for x in 0..w {
            let mut v = r[x];
            if x > 0 {
                v = f(v, r[x - 1]);
            }
            if x + 1 < w {
                v = f(v, r[x + 1]);
            }
            out[x] = v;
        }
    }
    let mut out = rows.clone();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if y > 0 {
                out[i] = f(out[i], rows[i - w]);
            }
            if y + 1 < h {
                out[i] = f(out[i], rows[i + w]);
            }
        }
    }
    out
}

/// Quarter turns clockwise that make a read's lines run left to right: Vision reads text turned a quarter too, and
/// its line quads start along the text (Paddle's always run left to right). 0 when the lines already do, or don't
/// agree on a direction.
fn text_turn(p: &OcrPage) -> u8 {
    let good: Vec<&OcrLine> = p.lines.iter().filter(|l| l.conf >= 0.5).collect();
    let lines = if good.is_empty() { p.lines.iter().collect() } else { good };
    let (mut sx, mut sy, mut len) = (0.0f32, 0.0f32, 0.0f32);
    for l in lines {
        let (dx, dy) = (l.quad[1][0] - l.quad[0][0], l.quad[1][1] - l.quad[0][1]);
        sx += dx;
        sy += dy;
        len += dx.hypot(dy);
    }
    if len == 0.0 || sx.hypot(sy) < 0.5 * len {
        return 0;
    }
    match (sx.abs() >= sy.abs(), sx > 0.0, sy > 0.0) {
        (true, true, _) => 0,
        (true, false, _) => 2,
        (false, _, true) => 3, // running down: a quarter turn anticlockwise
        (false, _, false) => 1,
    }
}

impl<'e> Pipeline<'e> {
    pub fn new(engine: &'e dyn OcrEngine, opts: PipelineOptions) -> Self {
        Pipeline { engine, opts }
    }

    /// Every page of a PDF. `candidates(page, text)` proposes field re-reads from a page's OCR text;
    /// `progress(page, pages)` is called before each page; `cancel` is checked between pages.
    pub fn run_pdf(
        &self,
        pdf: &[u8],
        candidates: &dyn Fn(usize, &PageText) -> Vec<Candidate>,
        progress: &dyn Fn(usize, usize),
        cancel: &AtomicBool,
    ) -> Result<Vec<PageResult>> {
        let doc = RenderDoc::open(pdf.to_vec()).map_err(|e| Error::Image(e.to_string()))?;
        let n = doc.page_count();
        let mut out = Vec::with_capacity(n);
        // confirmed field regions of the first read page, with its size, for pages of the same size
        let mut layout: Option<((f32, f32), Vec<Candidate>)> = None;
        for i in 0..n {
            if cancel.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
            progress(i, n);
            if cancel.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
            let size = doc.page_size(i).map_err(|e| Error::Image(e.to_string()))?;
            let images = doc.page_images(i).unwrap_or_default();
            if has_text(&doc, i, size, &images) {
                out.push(PageResult::HasText { images: self.read_photos(size, &images) });
                continue;
            }
            let scale = self.opts.render_long_side as f32 / size.0.max(size.1).max(1.0);
            let render = doc.render(i, scale).map_err(|e| Error::Image(e.to_string()))?;
            let (mut text, turn, _) = match self.upright_text(&render) {
                Ok(r) => r,
                Err(e) => {
                    out.push(PageResult::Failed(e));
                    continue;
                }
            };
            map_text(&mut text, &|p| [p[0] / scale, p[1] / scale]);
            let mut cands = candidates(i, &text);
            if let Some((sz, prev)) = &layout {
                if (sz.0 - size.0).abs() < 1.0 && (sz.1 - size.1).abs() < 1.0 {
                    cands.extend(prev.iter().map(|c| Candidate { page: i, ..c.clone() }));
                }
            }
            let mut hi_res: Option<(RgbaImage, f32)> = None;
            let photos: Vec<Option<RgbaImage>> = images.iter().map(|im| RgbaImage::from_raw(im.width, im.height, im.bytes.clone())).collect();
            let mut fields = Vec::new();
            for c in cands {
                let read = self.reread_pdf(&doc, i, size, &images, &photos, &mut hi_res, &c, turn.n);
                fields.push((c, read));
            }
            if layout.is_none() {
                let confirmed: Vec<Candidate> = fields.iter().filter(|(_, f)| f.text.is_some()).map(|(c, _)| c.clone()).collect();
                if !confirmed.is_empty() {
                    layout = Some((size, confirmed));
                }
            }
            out.push(PageResult::Read { text, fields, rough: false });
        }
        Ok(out)
    }

    /// Photos on a text page, each read at its own resolution (capped at `render_long_side`), text in view space.
    fn read_photos(&self, size: (f32, f32), images: &[PageImage]) -> Vec<ImageText> {
        let page_area = size.0 * size.1;
        let mut out = Vec::new();
        for im in images {
            let b = bounds(&im.view_quad);
            if (b[2] - b[0]) * (b[3] - b[1]) < MIN_PHOTO_SHARE * page_area || im.width.min(im.height) < 32 {
                continue;
            }
            let Some(px) = RgbaImage::from_raw(im.width, im.height, im.bytes.clone()) else { continue };
            let (small, _) = fit(&px, self.opts.render_long_side);
            let (sw, sh) = (small.width() as f32, small.height() as f32);
            let Some(to_view) = Projection::from_control_points([(0.0, 0.0), (sw, 0.0), (sw, sh), (0.0, sh)], im.view_quad.map(|p| (p[0], p[1]))) else {
                continue;
            };
            match self.upright_text(&small) {
                Ok((mut text, _, _)) => {
                    map_text(&mut text, &|p| {
                        let (x, y) = to_view * (p[0], p[1]);
                        [x, y]
                    });
                    out.push(ImageText { view_quad: im.view_quad, text, failed: None });
                }
                Err(e) => out.push(ImageText { view_quad: im.view_quad, text: PageText::default(), failed: Some(e) }),
            }
        }
        out
    }

    /// A photo (pixels are the view space). Cards are found, flattened and turned upright first when the kind
    /// has an outline; the preset field is read on the flat card.
    pub fn run_photo(&self, img: &RgbaImage, candidates: &dyn Fn(usize, &PageText) -> Vec<Candidate>) -> Result<PageResult> {
        let p = preset(self.opts.kind);
        let flat = p.aspect.and_then(|a| {
            let q = find_document(img, a)?;
            // long side first, so a card held upright is flattened landscape (turning fixes the rest)
            let d = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
            let q = if d(q[0], q[1]) < d(q[1], q[2]) { [q[1], q[2], q[3], q[0]] } else { q };
            Some(rectify(img, &q, 1000, a))
        });
        let rough = p.aspect.is_some() && flat.is_none();
        let (base, to_src): (std::borrow::Cow<'_, RgbaImage>, Option<Projection>) = match &flat {
            Some(r) => (std::borrow::Cow::Borrowed(&r.image), Some(r.to_source)),
            None => {
                let (small, k) = fit(img, MAX_PHOTO_SIDE);
                (small, (k != 1.0).then(|| Projection::scale(1.0 / k, 1.0 / k)))
            }
        };
        let to_src_pt = |q: [f32; 2]| match &to_src {
            Some(b) => {
                let (x, y) = *b * (q[0], q[1]);
                [x, y]
            }
            None => q,
        };
        let from_src_pt = |q: [f32; 2]| match &to_src {
            Some(b) => {
                let (x, y) = b.invert() * (q[0], q[1]);
                [x, y]
            }
            None => q,
        };
        let (mut text, turn, cleaned) = match self.upright_text(&base) {
            Ok(r) => r,
            Err(e) => return Ok(PageResult::Failed(e)),
        };
        // fields are read again on the image the page text came from
        let upright = turn.image(cleaned.as_ref().unwrap_or(&base));
        // page text: upright → base → source
        map_text(&mut text, &|q| to_src_pt(turn.back(q)));
        let cands = candidates(0, &text);
        // reads run on the upright image; regions come in from the source and go back out
        let read_in_upright = |region_upright: Quad, spec: &'static FieldSpec| {
            let mut r = self.vote(&upright, &region_upright, spec);
            map_read(&mut r, &|q| to_src_pt(turn.back(q)));
            r
        };
        let mut fields: Vec<(Candidate, FieldRead)> = Vec::new();
        for c in cands {
            let up = rect(bounds(&map_quad(&c.region, &|q| turn.fwd(from_src_pt(q)))));
            let r = read_in_upright(up, c.spec);
            fields.push((c, r));
        }
        if let Some([fx, fy, fw, fh]) = p.field {
            let (w, h) = (upright.width() as f32, upright.height() as f32);
            let up = rect([fx * w, fy * h, (fx + fw) * w, (fy + fh) * h]);
            let region = map_quad(&up, &|q| to_src_pt(turn.back(q)));
            for name in &p.specs {
                if let Some(spec) = crate::field::spec(name) {
                    fields.push((Candidate { page: 0, region, spec }, read_in_upright(up, spec)));
                }
            }
        }
        Ok(PageResult::Read { text, fields, rough })
    }

    /// Read `img`, turned upright when it looks sideways (few confident lines of two letters or more: the other three turns are tried
    /// and the one with the most confident lines kept). A page that is not blank and still reads no confident line
    /// is read once more cleaned up ([`clean_scan`]); that read is kept when it has confident lines,
    /// and the cleaned image comes back with it (re-reads should look at what was read). Lines read running down or
    /// up the image are turned with it, so the page text is always worked out in the upright frame (lines left to
    /// right) and returned there, with the turn that maps it back.
    fn upright_text(&self, img: &RgbaImage) -> Result<(PageText, Turn, Option<RgbaImage>)> {
        let read = |im: &RgbaImage| self.engine.read(&OcrRequest { image: im, roi: None, words: &self.opts.words });
        // a line of one letter isn't a read: a sideways page gives Paddle a few confident ones ("e", "e", "e")
        let good = |p: &OcrPage| p.lines.iter().filter(|l| l.conf >= 0.5 && l.text.chars().filter(|c| !c.is_whitespace()).count() >= 2).count();
        let (w, h) = (img.width() as f32, img.height() as f32);
        let first = read(img)?;
        let mut best = (first, Turn { n: 0, w, h });
        if good(&best.0) < MIN_GOOD_LINES && !(best.0.lines.is_empty() && is_blank(img)) {
            for n in 1..4u8 {
                let t = Turn { n, w, h };
                let p = read(&t.image(img))?;
                if good(&p) > good(&best.0) {
                    best = (p, t);
                }
            }
        }
        let mut cleaned = None;
        if good(&best.0) == 0 && !is_blank(img) {
            let clean = clean_scan(img);
            // specks on an empty page: nothing left to read
            if !is_blank(&clean) {
                let p = read(&clean)?;
                if good(&p) > 0 {
                    best = (p, Turn { n: 0, w, h });
                    cleaned = Some(clean);
                }
            }
        }
        let (mut page, mut turn) = best;
        let k = text_turn(&page);
        if k != 0 {
            // the read image's size, then the lines turned on with it
            let (rw, rh) = if turn.n % 2 == 1 { (h, w) } else { (w, h) };
            let more = Turn { n: k, w: rw, h: rh };
            for l in &mut page.lines {
                l.quad = l.quad.map(|p| more.fwd(p));
                l.chars.iter_mut().for_each(|c| c.quad = c.quad.map(|p| more.fwd(p)));
            }
            (page.width, page.height) = if k % 2 == 1 { (page.height, page.width) } else { (page.width, page.height) };
            turn = Turn { n: (turn.n + k) % 4, w, h };
        }
        Ok((page.to_page_text(1.0), turn, cleaned))
    }

    /// Re-read a PDF candidate from an embedded photo when the region is inside one, else from a render of the
    /// page (capped at `MAX_REREAD_PX`), turned upright the way the page was. Chars come back in view space.
    #[allow(clippy::too_many_arguments)]
    fn reread_pdf(
        &self,
        doc: &RenderDoc,
        i: usize,
        size: (f32, f32),
        images: &[PageImage],
        photos: &[Option<RgbaImage>],
        hi_res: &mut Option<(RgbaImage, f32)>,
        c: &Candidate,
        turn: u8,
    ) -> FieldRead {
        let inside = |im: &PageImage| {
            let b = bounds(&im.view_quad);
            c.region.iter().all(|p| p[0] >= b[0] - 1.0 && p[0] <= b[2] + 1.0 && p[1] >= b[1] - 1.0 && p[1] <= b[3] + 1.0)
        };
        if let Some(k) = images.iter().position(inside) {
            let im = &images[k];
            let (w, h) = (im.width as f32, im.height as f32);
            let to_px = Projection::from_control_points(im.view_quad.map(|p| (p[0], p[1])), [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]);
            if let (Some(to_px), Some(Some(pixels))) = (to_px, photos.get(k)) {
                let region = c.region.map(|p| {
                    let (x, y) = to_px * (p[0], p[1]);
                    [x, y]
                });
                let back = to_px.invert();
                return self.vote_turned(pixels, &region, c.spec, turn, &|p| {
                    let (x, y) = back * (p[0], p[1]);
                    [x, y]
                });
            }
        }
        if hi_res.is_none() {
            let s = capped_scale(size, self.opts.reread_scale, MAX_REREAD_PX);
            match doc.render(i, s) {
                Ok(img) => *hi_res = Some((img, s)),
                Err(_) => return FieldRead { failed: true, ..FieldRead::default() },
            }
        }
        let (img, s) = hi_res.as_ref().unwrap();
        let s = *s;
        self.vote_turned(img, &c.region.map(|p| [p[0] * s, p[1] * s]), c.spec, turn, &|p| [p[0] / s, p[1] / s])
    }

    /// [`Self::vote`] on `img` turned `n` quarter turns (the region turned with it); chars through `out`.
    fn vote_turned(&self, img: &RgbaImage, region: &Quad, spec: &'static FieldSpec, n: u8, out: &dyn Fn([f32; 2]) -> [f32; 2]) -> FieldRead {
        let t = Turn { n, w: img.width() as f32, h: img.height() as f32 };
        let mut r = if n == 0 {
            self.vote(img, region, spec)
        } else {
            let up = rect(bounds(&region.map(|p| t.fwd(p))));
            self.vote(&t.image(img), &up, spec)
        };
        map_read(&mut r, &|p| out(t.back(p)));
        r
    }

    /// Up to `jitter` field reads of `region` shifted up and down by 4% of its height (then 8%, …), stopping as
    /// soon as one text holds a majority of them; the text most reads agree on wins, the read with the best
    /// margin among those is returned. Every read failing gives
    /// `failed`.
    fn vote(&self, img: &RgbaImage, region: &Quad, spec: &'static FieldSpec) -> FieldRead {
        let b = bounds(region);
        let h = b[3] - b[1];
        let mut reads: Vec<FieldRead> = Vec::new();
        let mut errors = 0;
        let n = self.opts.jitter.max(1) as usize;
        for k in 0..n as i32 {
            // stop once one text holds a majority of all `n` crops: the rest can't change who wins (on a phone
            // this saves a third of the re-read time whenever two crops agree)
            if reads.iter().filter_map(|r| r.text.as_ref()).any(|t| reads.iter().filter(|o| o.text.as_ref() == Some(t)).count() * 2 > n) {
                break;
            }
            let step = (k + 1) / 2;
            let sign = if k % 2 == 1 { -1.0 } else { 1.0 };
            let dy = sign * step as f32 * 0.04 * h;
            let q = region.map(|p| [p[0], p[1] + dy]);
            match self.engine.read_field(&FieldRequest { image: img, region: q, spec }) {
                Ok(r) => reads.push(r),
                Err(_) => errors += 1,
            }
        }
        if reads.is_empty() && errors > 0 {
            return FieldRead { failed: true, ..FieldRead::default() };
        }
        let mut best: Option<(usize, FieldRead)> = None;
        for r in &reads {
            let Some(t) = &r.text else { continue };
            let votes = reads.iter().filter(|o| o.text.as_ref() == Some(t)).count();
            if best.as_ref().is_none_or(|(v, b)| votes > *v || (votes == *v && r.margin > b.margin)) {
                best = Some((votes, r.clone()));
            }
        }
        best.map(|(_, r)| r).unwrap_or_default()
    }
}

/// A page "has text" when its visible text runs span at least 30% of the page height and no image covers half
/// the page or more (a scan with an OCR layer still gets read).
fn has_text(doc: &RenderDoc, i: usize, size: (f32, f32), images: &[PageImage]) -> bool {
    let page_area = size.0 * size.1;
    if images.iter().any(|im| {
        let b = bounds(&im.view_quad);
        (b[2] - b[0]) * (b[3] - b[1]) >= 0.5 * page_area
    }) {
        return false;
    }
    let runs = doc.text_runs(i).unwrap_or_default();
    let (mut top, mut bottom) = (f32::MAX, f32::MIN);
    for r in runs.iter().filter(|r| r.mode != 3 && !r.text.trim().is_empty()) {
        top = top.min(r.view_bbox[1]);
        bottom = bottom.max(r.view_bbox[3]);
    }
    bottom > top && bottom - top >= 0.3 * size.1
}

/// Typed words found in OCR text: exact for words under four characters, one edit allowed from four on
/// (case and spaces ignored). Returns each word with the char range it matched.
pub fn find_words(text: &PageText, words: &[String]) -> Vec<(String, std::ops::Range<usize>)> {
    let chars: Vec<char> = text.text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
    let mut out = Vec::new();
    for w in words {
        let wc: Vec<char> = w.chars().filter(|c| !c.is_whitespace()).flat_map(|c| c.to_lowercase()).collect();
        let n = wc.len();
        if n == 0 {
            continue;
        }
        let slack = usize::from(n >= 4);
        'scan: for len in n.saturating_sub(slack).max(1)..=n + slack {
            for s in 0..chars.len().saturating_sub(len - 1) {
                let cand = &chars[s..s + len];
                if cand.iter().any(|c| *c == '\n' || *c == '\t') {
                    continue;
                }
                if edit(cand, &wc) <= slack {
                    out.push((w.clone(), s..s + len));
                    break 'scan;
                }
            }
        }
    }
    out
}

fn edit(a: &[char], b: &[char]) -> usize {
    let mut d: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = d[0];
        d[0] = i;
        for j in 1..=b.len() {
            let cur = d[j];
            d[j] = (d[j] + 1).min(d[j - 1] + 1).min(prev + usize::from(a[i - 1] != b[j - 1]));
            prev = cur;
        }
    }
    d[b.len()]
}
