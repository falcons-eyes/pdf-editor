//! PaddleOCR: PP-OCRv5 mobile detector + Korean recognizer (11,945 classes: Hangul, Latin, digits), on tract.

#[doc(hidden)]
pub mod det;
pub mod models;
#[doc(hidden)]
pub mod rec;
mod runtime;
pub mod score;

/// The detector's own input long side.
const DET_SIDE: u32 = 960;

/// Prepared tract plans kept per model (one per input shape, least recently used dropped first).
pub const MAX_PLANS: usize = 12;

use crate::{CharBox, FieldRead, FieldRequest, OcrEngine, OcrLine, OcrPage, OcrRequest, Quad, Result};
use models::{load_dictionary, verify, ModelFiles};

#[derive(Clone, Debug)]
pub struct PaddleOptions {
    /// The detector's input long side for a whole page or photo, never more than its own (the model's own setting is 960,
    /// where an A4 page's print under about 6 pt is lost). Smaller images, and parts of one, are read at 960.
    pub det_long_side: u32,
}

impl Default for PaddleOptions {
    fn default() -> Self {
        PaddleOptions { det_long_side: 1600 }
    }
}

pub struct PaddleEngine {
    det: det::Detector,
    rec: rec::Recognizer,
    opts: PaddleOptions,
}

impl PaddleEngine {
    /// Checks every file against its pinned SHA-256 before loading anything.
    pub fn load(files: &ModelFiles, opts: PaddleOptions) -> Result<Self> {
        verify(files)?;
        let dict = load_dictionary(&files.rec_yml)?;
        Ok(PaddleEngine { det: det::Detector::load(&files.det)?, rec: rec::Recognizer::load(&files.rec, dict)?, opts })
    }

    /// Recognise one detected quad of `img`: text, confidence and a box per char (source pixels).
    fn read_quad(&self, img: &image::RgbaImage, q: &Quad) -> Result<Option<OcrLine>> {
        let (line, back) = rec::warp_line(img, q, rec::HEIGHT);
        let l = self.rec.logits(&line)?;
        let d = self.rec.greedy(&l);
        if d.text.trim().is_empty() {
            return Ok(None);
        }
        let stride = line.width() as f32 / l.frames.max(1) as f32;
        let chars = char_columns(&d.spans, stride, line.width() as f32)
            .into_iter()
            .map(|(x0, x1)| CharBox { quad: rec::columns_to_quad(&back, x0, x1, rec::HEIGHT), estimated: false })
            .collect();
        let (text, chars) = with_spaces(&d.text, chars, &rec::missing_spaces(&l, &d));
        Ok(Some(OcrLine { text, quad: *q, conf: d.conf, chars, alternatives: vec![] }))
    }
}

/// The share of each neighbour's box that a space put back between them takes.
const SPACE_SHARE: f32 = 0.2;

/// `text` with a space before each char index in `at`. The space's box is cut from its neighbours' (they met half-way
/// between the two letters, so what it takes is the gap), and the letters keep the rest.
fn with_spaces(text: &str, mut chars: Vec<CharBox>, at: &[usize]) -> (String, Vec<CharBox>) {
    let mut gaps = Vec::with_capacity(at.len());
    for &i in at {
        let lerp = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let (l, r) = (chars[i - 1].quad, chars[i].quad);
        let (lt, lb) = (lerp(l[1], l[0], SPACE_SHARE), lerp(l[2], l[3], SPACE_SHARE));
        let (rt, rb) = (lerp(r[0], r[1], SPACE_SHARE), lerp(r[3], r[2], SPACE_SHARE));
        chars[i - 1].quad = [l[0], lt, lb, l[3]];
        chars[i].quad = [rt, r[1], r[2], rb];
        gaps.push(CharBox { quad: [lt, rt, rb, lb], estimated: true });
    }
    let (mut out, mut boxes) = (String::with_capacity(text.len() + at.len()), Vec::with_capacity(chars.len() + at.len()));
    let mut next = at.iter().zip(gaps).peekable();
    for (i, (c, b)) in text.chars().zip(chars).enumerate() {
        if let Some((_, g)) = next.next_if(|(k, _)| **k == i) {
            out.push(' ');
            boxes.push(g);
        }
        out.push(c);
        boxes.push(b);
    }
    (out, boxes)
}

/// Column ranges per char from CTC spans: a char runs between the midpoints to its neighbours' centres; the
/// first and last mirror their inner half. Frame `t` covers columns `t*stride..(t+1)*stride`.
fn char_columns(spans: &[(usize, usize)], stride: f32, width: f32) -> Vec<(f32, f32)> {
    let c: Vec<f32> = spans.iter().map(|&(a, b)| (a + b + 1) as f32 / 2.0 * stride).collect();
    let n = c.len();
    if n == 0 {
        return vec![];
    }
    if n == 1 {
        return vec![((c[0] - 2.0 * stride).max(0.0), (c[0] + 2.0 * stride).min(width))];
    }
    let mid: Vec<f32> = c.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
    (0..n)
        .map(|i| {
            let x0 = if i == 0 { c[0] - (mid[0] - c[0]) } else { mid[i - 1] };
            let x1 = if i == n - 1 { c[i] + (c[i] - mid[i - 1]) } else { mid[i] };
            (x0.clamp(0.0, width), x1.clamp(0.0, width))
        })
        .collect()
}

impl PaddleEngine {
    /// How likely the crop `region` of `img` is to read `text` (see [`score`]).
    pub fn score_text(&self, img: &image::RgbaImage, region: &Quad, text: &str) -> Result<score::TextScore> {
        let (line, _) = rec::warp_line(img, region, rec::HEIGHT);
        let l = self.rec.logits(&line)?;
        let lp_text = score::ctc_log_prob(&l, &self.rec.dict, text).unwrap_or(f32::NEG_INFINITY);
        Ok(score::TextScore { lp_text, lp_best: score::best_path_log_prob(&l), best: self.rec.greedy(&l).text })
    }
}

impl OcrEngine for PaddleEngine {
    fn read(&self, req: &OcrRequest) -> Result<OcrPage> {
        let (w, h) = req.image.dimensions();
        let [rx, ry, rw, rh] = req.roi.unwrap_or([0, 0, w, h]);
        let (rx, ry) = (rx.min(w), ry.min(h));
        let (rw, rh) = (rw.min(w - rx), rh.min(h - ry));
        let side = if req.roi.is_some() { DET_SIDE } else { w.max(h).min(self.opts.det_long_side).max(DET_SIDE) };
        let crop;
        let img = if [rx, ry, rw, rh] == [0, 0, w, h] {
            req.image
        } else {
            crop = image::imageops::crop_imm(req.image, rx, ry, rw, rh).to_image();
            &crop
        };
        let mut lines = Vec::new();
        crate::progress::set(0, 0);
        let found = self.det.detect(img, side)?;
        for (k, (q, _)) in found.iter().enumerate() {
            let q = *q;
            crate::progress::set(k, found.len());
            if let Some(mut l) = self.read_quad(img, &q)? {
                let shift = |q: &mut Quad| q.iter_mut().for_each(|p| { p[0] += rx as f32; p[1] += ry as f32; });
                shift(&mut l.quad);
                l.chars.iter_mut().for_each(|c| shift(&mut c.quad));
                lines.push(l);
            }
        }
        crate::progress::set(found.len(), found.len());
        Ok(OcrPage { width: w, height: h, lines, engine: "paddle" })
    }

    fn read_field(&self, req: &FieldRequest) -> Result<FieldRead> {
        let (line, back) = rec::warp_line(req.image, &req.region, rec::HEIGHT);
        let l = self.rec.logits(&line)?;
        let Some((text, margin, spans)) = crate::field::constrained_decode(&l, &self.rec.dict, req.spec) else {
            return Ok(FieldRead::default());
        };
        let stride = line.width() as f32 / l.frames.max(1) as f32;
        let chars = char_columns(&spans, stride, line.width() as f32)
            .into_iter()
            .map(|(x0, x1)| CharBox { quad: rec::columns_to_quad(&back, x0, x1, rec::HEIGHT), estimated: false })
            .collect();
        Ok(FieldRead::from_text(req.spec, text, margin, chars))
    }

    fn name(&self) -> &'static str {
        "paddle"
    }
}
