//! Text line detection: PP-OCRv5 mobile det (DBNet). Pre- and post-processing follow the model's
//! `inference.yml`: BGR, long side (the model's own is 960) rounded to multiples of 32, ImageNet mean/std, DB with thresh 0.3,
//! box_thresh 0.6, unclip_ratio 1.5, max_candidates 1000.

use super::runtime::{Runtime, Tract};
use crate::types::order;
use crate::{Error, Quad, Result};
use image::{imageops, GenericImageView, GrayImage, Luma, RgbaImage};
use imageproc::geometry::min_area_rect;
use imageproc::point::Point;
use imageproc::region_labelling::{connected_components, Connectivity};
use std::path::Path;

const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const STD: [f32; 3] = [0.229, 0.224, 0.225];
const THRESH: f32 = 0.3;
const BOX_THRESH: f32 = 0.6;
const UNCLIP: f32 = 1.5;
const MAX_CANDIDATES: usize = 1000;
const MIN_SIDE: f32 = 3.0;

pub struct Detector {
    rt: Box<dyn Runtime>,
}

impl Detector {
    pub fn load(path: &Path) -> Result<Self> {
        Ok(Detector { rt: Box::new(Tract::load(path)?) })
    }

    #[doc(hidden)]
    pub fn cached_plans(&self) -> usize {
        self.rt.cached()
    }

    /// Text line quads (clockwise from top-left, in `img`'s pixels) with their mean probability.
    pub fn detect(&self, img: &RgbaImage, long_side: u32) -> Result<Vec<(Quad, f32)>> {
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return Ok(vec![]);
        }
        let ratio = long_side as f32 / w.max(h) as f32;
        let round32 = |v: u32| (((v as f32 * ratio) / 32.0).round() as u32 * 32).max(32);
        let (rw, rh) = (round32(w), round32(h));
        let small = imageops::resize(img, rw, rh, imageops::FilterType::Triangle);
        let bands = bands(rw, rh);
        let mut prob: Vec<f32> = Vec::with_capacity((rw * rh) as usize);
        for b in &bands {
            let part = imageops::crop_imm(&small, 0, b.top, rw, b.len);
            let plane = (rw * b.len) as usize;
            let mut data = vec![0f32; 3 * plane];
            for (x, y, p) in part.pixels() {
                let i = (y * rw + x) as usize;
                let bgr = [p[2], p[1], p[0]];
                for c in 0..3 {
                    data[c * plane + i] = (bgr[c] as f32 / 255.0 - MEAN[c]) / STD[c];
                }
            }
            let (shape, map) = self.rt.run(&[1, 3, b.len as usize, rw as usize], &data)?;
            if shape[shape.len() - 2..] != [b.len as usize, rw as usize] {
                return Err(Error::EngineUnavailable(format!("detector: a map of {shape:?} for {rw}×{}", b.len)));
            }
            prob.extend_from_slice(&map[((b.keep.start - b.top) * rw) as usize..((b.keep.end - b.top) * rw) as usize]);
        }
        let (pw, ph) = (rw, rh);
        let (sx, sy) = (w as f32 / pw as f32, h as f32 / ph as f32);
        Ok(boxes(&prob, pw, ph)
            .into_iter()
            .map(|(q, s)| (q.map(|p| [(p[0] * sx).clamp(0.0, w as f32), (p[1] * sy).clamp(0.0, h as f32)]), s))
            .collect())
    }
}

/// Inputs up to this many pixels go through the network whole: about what 960 px of the long side come to.
const BAND_PIXELS: u32 = 1_000_000;
/// Rows a band sees beyond what is kept of it.
const BAND_MARGIN: u32 = 64;

/// Rows `top..top + len` of the input, of whose map rows `keep` are used (counted in the whole input).
#[derive(Clone, Debug)]
pub struct Band {
    pub top: u32,
    pub len: u32,
    pub keep: std::ops::Range<u32>,
}

/// The `w`×`h` input (multiples of 32) in bands of one height that overlap: the network's memory grows with the pixels of
/// one run, and a phone has little to spare. The maps are joined before boxes are made, so a line on a seam stays whole.
pub fn bands(w: u32, h: u32) -> Vec<Band> {
    let n = (w * h).div_ceil(BAND_PIXELS);
    let len = ((h.div_ceil(n) + 2 * BAND_MARGIN).div_ceil(32) * 32).min(h);
    if n == 1 || len == h {
        return vec![Band { top: 0, len: h, keep: 0..h }];
    }
    let top = |k: u32| (k * (h - len) / (n - 1)).div_ceil(32) * 32;
    let seam = |k: u32| (top(k) + len + top(k + 1)) / 2;
    (0..n).map(|k| Band { top: top(k), len, keep: if k == 0 { 0 } else { seam(k - 1) }..if k == n - 1 { h } else { seam(k) } }).collect()
}

/// DB post-processing on a `pw`×`ph` probability map: components above THRESH, their minimum-area
/// rectangles, scored by mean probability and grown by area × UNCLIP / perimeter.
fn boxes(prob: &[f32], pw: u32, ph: u32) -> Vec<(Quad, f32)> {
    let bitmap = GrayImage::from_fn(pw, ph, |x, y| Luma([u8::from(prob[(y * pw + x) as usize] > THRESH) * 255]));
    let labels = connected_components(&bitmap, Connectivity::Eight, Luma([0u8]));
    let mut comps: Vec<(Vec<Point<i32>>, f32)> = Vec::new();
    for (x, y, l) in labels.enumerate_pixels() {
        let l = l[0] as usize;
        if l == 0 {
            continue;
        }
        if comps.len() < l {
            comps.resize_with(l, || (Vec::new(), 0.0));
        }
        comps[l - 1].0.push(Point::new(x as i32, y as i32));
        comps[l - 1].1 += prob[(y * pw + x) as usize];
    }
    let mut out = Vec::new();
    for (pts, sum) in comps.into_iter().filter(|c| !c.0.is_empty()).take(MAX_CANDIDATES) {
        let score = sum / pts.len() as f32;
        if score < BOX_THRESH || pts.len() < 4 {
            continue;
        }
        let r = min_area_rect(&pts).map(|p| [p.x as f32, p.y as f32]);
        let (a, b) = (dist(r[0], r[1]), dist(r[1], r[2]));
        if a.min(b) < MIN_SIDE {
            continue;
        }
        let d = a * b * UNCLIP / (2.0 * (a + b));
        let q = grow(&r, a, b, d);
        if dist(q[0], q[1]).min(dist(q[1], q[2])) < MIN_SIDE + 2.0 {
            continue;
        }
        out.push((order(q), score));
    }
    out
}

fn dist(p: [f32; 2], q: [f32; 2]) -> f32 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

/// The rectangle `r` (sides a = r0→r1, b = r1→r2) grown by `d` on every side.
fn grow(r: &[[f32; 2]; 4], a: f32, b: f32, d: f32) -> Quad {
    let c = [(r[0][0] + r[2][0]) / 2.0, (r[0][1] + r[2][1]) / 2.0];
    let u = [(r[1][0] - r[0][0]) / a.max(1e-6), (r[1][1] - r[0][1]) / a.max(1e-6)];
    let v = [(r[2][0] - r[1][0]) / b.max(1e-6), (r[2][1] - r[1][1]) / b.max(1e-6)];
    let (ha, hb) = (a / 2.0 + d, b / 2.0 + d);
    let at = |su: f32, sv: f32| [c[0] + u[0] * ha * su + v[0] * hb * sv, c[1] + u[1] * ha * su + v[1] * hb * sv];
    [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)]
}
