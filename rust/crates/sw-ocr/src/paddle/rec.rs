//! Line recognition: korean_PP-OCRv5_mobile_rec (CTC). Input: a line warped flat to height 48, BGR,
//! `(x/255 - 0.5)/0.5`, padded right with zeros. Output: per frame, probabilities over blank (class 0),
//! the 11,945 dictionary entries (classes 1..=11,945) and a space (the last class).

use super::runtime::{Runtime, Tract};
use crate::{Error, Quad, Result};
use image::{Rgba, RgbaImage};
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};
use std::path::Path;

pub const HEIGHT: u32 = 48;
const MAX_WIDTH: u32 = 3200;
/// Widths are padded up to a multiple of this, so tract builds few plans.
const WIDTH_STEP: u32 = 128;

/// Softmaxed scores, row-major `frames × classes`.
#[derive(Clone, Debug)]
pub struct Logits {
    pub frames: usize,
    pub classes: usize,
    pub data: Vec<f32>,
}

impl Logits {
    pub fn row(&self, t: usize) -> &[f32] {
        &self.data[t * self.classes..(t + 1) * self.classes]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decoded {
    pub text: String,
    /// Mean probability of the emitted characters.
    pub conf: f32,
    /// First and last frame of each character of `text`.
    pub spans: Vec<(usize, usize)>,
}

pub struct Recognizer {
    rt: Box<dyn Runtime>,
    pub dict: Vec<String>,
}

impl Recognizer {
    pub fn load(onnx: &Path, dict: Vec<String>) -> Result<Self> {
        Ok(Recognizer { rt: Box::new(Tract::load(onnx)?), dict })
    }

    /// Run a flat line image (any size; it is scaled to height 48).
    pub fn logits(&self, line: &RgbaImage) -> Result<Logits> {
        let (w, h) = line.dimensions();
        if w == 0 || h == 0 {
            return Err(Error::Image("empty line image".into()));
        }
        let rw = ((HEIGHT as f32 * w as f32 / h as f32).ceil() as u32).clamp(1, MAX_WIDTH);
        let small = image::imageops::resize(line, rw, HEIGHT, image::imageops::FilterType::Triangle);
        let pw = rw.div_ceil(WIDTH_STEP) * WIDTH_STEP;
        let plane = (pw * HEIGHT) as usize;
        let mut data = vec![0f32; 3 * plane];
        for (x, y, p) in small.enumerate_pixels() {
            let i = (y * pw + x) as usize;
            let bgr = [p[2], p[1], p[0]];
            for c in 0..3 {
                data[c * plane + i] = (bgr[c] as f32 / 255.0 - 0.5) / 0.5;
            }
        }
        let (shape, mut v) = self.rt.run(&[1, 3, HEIGHT as usize, pw as usize], &data)?;
        let (frames, classes) = (shape[shape.len() - 2], shape[shape.len() - 1]);
        // The exported model ends in a softmax; normalise anyway if a row does not sum to 1.
        for t in 0..frames {
            let row = &mut v[t * classes..(t + 1) * classes];
            if (row.iter().sum::<f32>() - 1.0).abs() > 1e-2 {
                let m = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let s: f32 = row.iter_mut().map(|x| { *x = (*x - m).exp(); *x }).sum();
                row.iter_mut().for_each(|x| *x /= s);
            }
        }
        // Frames past the real width only see padding.
        let real = ((frames as f32 * rw as f32 / pw as f32).ceil() as usize).min(frames);
        v.truncate(real * classes);
        Ok(Logits { frames: real, classes, data: v })
    }

    pub fn greedy(&self, l: &Logits) -> Decoded {
        greedy(l, &self.dict)
    }
}

/// The text of class `k` (1-based into `dict`; one past the dictionary is the space).
pub fn class_text(dict: &[String], k: usize) -> &str {
    if k == dict.len() + 1 { " " } else { &dict[k - 1] }
}

/// Best class per frame; repeats merge and blanks drop out.
pub fn greedy(l: &Logits, dict: &[String]) -> Decoded {
    let mut text = String::new();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut probs = Vec::new();
    let mut prev = 0usize;
    for t in 0..l.frames {
        let row = l.row(t);
        let (k, p) = row.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
        if k != 0 && k == prev {
            if let Some(s) = spans.last_mut() {
                s.1 = t;
            }
            let n = probs.len();
            probs[n - 1] = f32::max(probs[n - 1], p);
        } else if k != 0 {
            let s = class_text(dict, k);
            // a dictionary entry is one char; keep spans one per char if it ever is not
            for _ in s.chars() {
                spans.push((t, t));
            }
            text.push_str(s);
            probs.push(p);
        }
        prev = k;
    }
    let conf = if probs.is_empty() { 0.0 } else { probs.iter().sum::<f32>() / probs.len() as f32 };
    Decoded { text, conf, spans }
}

/// A space the network gives at least this much, though a blank beats it, is put back.
const SPACE_P: f32 = 0.1;
/// Marks that join the parts of a number, a date or an address.
const JOINERS: &str = "@._-/:,+";

/// Where the best-class read lost a space: the indices of `d`'s letters that a space goes before. Korean lines lose every
/// fifth space to the blank class, more on a scan, while the space is still far likelier there than inside a word. Never
/// inside what must stay in one piece (see [`joined`]): there only a space that is the best class counts.
pub fn missing_spaces(l: &Logits, d: &Decoded) -> Vec<usize> {
    let c: Vec<char> = d.text.chars().collect();
    (1..c.len())
        .filter(|&i| c[i] != ' ' && c[i - 1] != ' ' && !joined(&c, i))
        .filter(|&i| (d.spans[i - 1].1..=d.spans[i].0).any(|t| l.row(t)[l.classes - 1] >= SPACE_P))
        .collect()
}

/// Are the letters before and at `i` parts of one number, Latin word or address? Two ASCII letters or digits are, and so is
/// a joiner between two of them, on either side (a comma only between digits, a full stop not before a capital: "end.The").
/// A space already read on the joiner's other side changes nothing: "a @b.kr" must not become "a @ b.kr".
fn joined(c: &[char], i: usize) -> bool {
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    // a joiner at k, with its two sides
    let joins = |k: usize| {
        let (before, after) = (c[..k].iter().rev().find(|c| **c != ' '), c[k + 1..].iter().find(|c| **c != ' '));
        JOINERS.contains(c[k]) && word(before) && word(after) && match c[k] {
            ',' => before.is_some_and(char::is_ascii_digit) && after.is_some_and(char::is_ascii_digit),
            '.' => !after.is_some_and(char::is_ascii_uppercase),
            _ => true,
        }
    };
    (word(c.get(i - 1)) && word(c.get(i))) || joins(i - 1) || joins(i)
}

/// Warp the quad flat to `height` pixels high, keeping its aspect. Returns the line and the projection from
/// line pixels back to the source image.
pub fn warp_line(img: &RgbaImage, q: &Quad, height: u32) -> (RgbaImage, Projection) {
    let d = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
    let len = (d(q[0], q[1]) + d(q[3], q[2])) / 2.0;
    let tall = ((d(q[0], q[3]) + d(q[1], q[2])) / 2.0).max(1.0);
    let w = ((height as f32 * len / tall).round() as u32).max(1);
    let (wf, hf) = (w as f32, height as f32);
    let src = q.map(|p| (p[0], p[1]));
    let dst = [(0.0, 0.0), (wf, 0.0), (wf, hf), (0.0, hf)];
    let fwd = Projection::from_control_points(src, dst).unwrap_or_else(|| Projection::scale(1.0, 1.0));
    let mut out = RgbaImage::new(w, height);
    warp_into(img, fwd, Interpolation::Bilinear, Border::Constant(Rgba([255, 255, 255, 255])), &mut out);
    (out, fwd.invert())
}

/// The source quad of line columns `x0..x1` (line pixels), through `back`.
pub fn columns_to_quad(back: &Projection, x0: f32, x1: f32, height: u32) -> Quad {
    let h = height as f32;
    [(x0, 0.0), (x1, 0.0), (x1, h), (x0, h)].map(|p| {
        let (x, y) = *back * p;
        [x, y]
    })
}
