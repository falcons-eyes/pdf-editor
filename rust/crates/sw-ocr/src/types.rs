//! What an engine is asked and what it returns. Coordinates are the input image's pixels.

/// Four corners, clockwise from the top-left one, in pixels (x right, y down).
pub type Quad = [[f32; 2]; 4];

pub struct OcrRequest<'a> {
    pub image: &'a image::RgbaImage,
    /// Read only this part: x, y, width, height in pixels. Quads still come back in full-image pixels.
    pub roi: Option<[u32; 4]>,
    /// Words the user typed (Vision gets them as custom words).
    pub words: &'a [String],
}

#[derive(Clone, Debug, PartialEq)]
pub struct OcrPage {
    pub width: u32,
    pub height: u32,
    pub lines: Vec<OcrLine>,
    pub engine: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OcrLine {
    pub text: String,
    pub quad: Quad,
    /// 0..1 on the engine's own scale: compare within one engine only.
    pub conf: f32,
    /// One per char of `text` (an engine may leave it empty; then boxes are estimated from `quad`).
    pub chars: Vec<CharBox>,
    /// Other readings with their confidence (Vision's further candidates).
    pub alternatives: Vec<(String, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharBox {
    pub quad: Quad,
    /// Worked out from a larger box (a word split by advance width), not measured.
    pub estimated: bool,
}

pub(crate) fn min_x(q: &Quad) -> f32 {
    q.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min)
}
pub(crate) fn max_x(q: &Quad) -> f32 {
    q.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max)
}
pub(crate) fn min_y(q: &Quad) -> f32 {
    q.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min)
}
pub(crate) fn max_y(q: &Quad) -> f32 {
    q.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max)
}

/// The axis-aligned box around several quads, as a quad.
pub(crate) fn union(qs: &[Quad]) -> Quad {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for q in qs {
        x0 = x0.min(min_x(q));
        y0 = y0.min(min_y(q));
        x1 = x1.max(max_x(q));
        y1 = y1.max(max_y(q));
    }
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// The `i`-th of `n` equal slices of a quad along its top and bottom edges.
pub(crate) fn slice(q: &Quad, i: usize, n: usize) -> Quad {
    let lerp = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
    [lerp(q[0], q[1], t0), lerp(q[0], q[1], t1), lerp(q[3], q[2], t1), lerp(q[3], q[2], t0)]
}

/// Corners clockwise from the top-left, the one with the smallest x + y (the upper of two that tie). They are taken in
/// turn around their middle: naming each by its own extreme gives one corner two names on a sheet turned by about 45°.
pub fn order(mut q: Quad) -> Quad {
    let mid = [0, 1].map(|k| q.iter().map(|p| p[k]).sum::<f32>() / 4.0);
    let angle = |p: &[f32; 2]| (p[1] - mid[1]).atan2(p[0] - mid[0]);
    q.sort_by(|a, b| angle(a).total_cmp(&angle(b)));
    let key = |i: usize| (q[i][0] + q[i][1], q[i][1]);
    let first = (0..4).min_by(|&a, &b| key(a).0.total_cmp(&key(b).0).then(key(a).1.total_cmp(&key(b).1))).unwrap_or(0);
    q.rotate_left(first);
    q
}
