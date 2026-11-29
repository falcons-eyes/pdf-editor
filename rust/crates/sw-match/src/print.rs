//! Fingerprints: per page, each line's text (NFC), its place (0..1 of the page), a SHA-256 of the text and a
//! MinHash of its character 3-grams, plus a 64-bit average hash of the page picture. Lines come from the
//! PDF's text layer and from OCR of the page as drawn, so amounts and dates that were stamped as pictures
//! are in it too.

use crate::{Error, Result};
use image::RgbaImage;
use sha2::{Digest, Sha256};
use sw_ocr::{OcrEngine, OcrRequest};
use unicode_normalization::UnicodeNormalization;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LinePrint {
    pub text: String,
    /// x0, y0, x1, y1 as shares of the page (origin top-left).
    pub bbox: [f32; 4],
    pub digest: [u8; 32],
    #[serde(with = "serde_minhash")]
    pub minhash: [u32; 64],
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PagePrint {
    pub page: usize,
    pub size_pt: (f32, f32),
    pub lines: Vec<LinePrint>,
    pub ink_hash: u64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DocPrint {
    pub version: u32,
    pub pages: Vec<PagePrint>,
    pub doc_digest: [u8; 32],
}

mod serde_minhash {
    pub fn serialize<S: serde::Serializer>(v: &[u32; 64], s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&v.to_vec(), s)
    }
    pub fn deserialize<'d, D: serde::Deserializer<'d>>(d: D) -> Result<[u32; 64], D::Error> {
        let v: Vec<u32> = serde::Deserialize::deserialize(d)?;
        v.try_into().map_err(|_| serde::de::Error::custom("minhash must have 64 values"))
    }
}

/// Text as fingerprinted: NFC, runs of whitespace as one space, trimmed.
pub fn norm(text: &str) -> String {
    text.nfc().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fnv(seed: u32, s: &[char]) -> u32 {
    let mut h: u32 = 0x811c_9dc5 ^ seed.wrapping_mul(0x9e37_79b9);
    for c in s {
        for b in (*c as u32).to_le_bytes() {
            h ^= b as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
    }
    h
}

/// MinHash of the character 3-grams (spaces dropped), 64 seeds. A string shorter than 3 chars is one gram.
pub fn minhash(text: &str) -> [u32; 64] {
    let chars: Vec<char> = norm(text).chars().filter(|c| !c.is_whitespace()).collect();
    let grams: Vec<&[char]> = if chars.len() < 3 { vec![&chars[..]] } else { chars.windows(3).collect() };
    let mut out = [u32::MAX; 64];
    for (i, o) in out.iter_mut().enumerate() {
        for g in &grams {
            *o = (*o).min(fnv(i as u32, g));
        }
    }
    out
}

/// Share of seeds whose minimum agrees (an estimate of the 3-gram Jaccard similarity).
pub fn similarity(a: &[u32; 64], b: &[u32; 64]) -> f32 {
    a.iter().zip(b).filter(|(x, y)| x == y).count() as f32 / 64.0
}

/// Average hash: grey, 32×32, 8×8 blocks against the overall mean, one bit per block.
pub fn ink_hash(img: &RgbaImage) -> u64 {
    let small = image::imageops::resize(&image::imageops::grayscale(img), 32, 32, image::imageops::FilterType::Triangle);
    let mut blocks = [0f32; 64];
    for (x, y, p) in small.enumerate_pixels() {
        blocks[((y / 4) * 8 + x / 4) as usize] += p[0] as f32;
    }
    let mean = blocks.iter().sum::<f32>() / 64.0;
    blocks.iter().enumerate().fold(0u64, |h, (i, v)| if *v < mean { h | (1 << i) } else { h })
}

pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let iw = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let ih = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let i = iw * ih;
    let u = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - i;
    if u <= 0.0 { 0.0 } else { i / u }
}

/// Text-layer lines of page `i` in points: runs on one baseline (within half a font size) joined, a space
/// where they are apart by more than a fifth of it.
fn text_lines(doc: &sw_render::RenderDoc, i: usize) -> Vec<(String, [f32; 4])> {
    let mut runs: Vec<sw_render::TextRun> = doc.text_runs(i).unwrap_or_default().into_iter().filter(|r| r.mode != 3 && !r.text.trim().is_empty()).collect();
    runs.sort_by(|a, b| a.view_bbox[3].total_cmp(&b.view_bbox[3]).then(a.view_bbox[0].total_cmp(&b.view_bbox[0])));
    let mut lines: Vec<(String, [f32; 4], f32)> = Vec::new();
    for r in runs {
        let b = r.view_bbox;
        let size = r.size.max(1.0);
        match lines.last_mut() {
            Some((t, lb, ls)) if (lb[3] - b[3]).abs() < 0.5 * size.max(*ls) => {
                if b[0] - lb[2] > 0.2 * size && !t.ends_with(' ') {
                    t.push(' ');
                }
                t.push_str(&r.text);
                *lb = [lb[0].min(b[0]), lb[1].min(b[1]), lb[2].max(b[2]), lb[3].max(b[3])];
            }
            _ => lines.push((r.text.clone(), b, size)),
        }
    }
    lines.into_iter().map(|(t, b, _)| (t, b)).collect()
}

/// The page picture the print uses (and OCR reads): 200 dpi.
pub const PRINT_DPI: f32 = 200.0;

/// Fingerprint a PDF: text layer plus OCR of each page drawn at 200 dpi (an OCR line overlapping a text-layer
/// line by IoU ≥ 0.5 is the same line and is dropped).
pub fn build_print(pdf: &[u8], engine: &dyn OcrEngine) -> Result<DocPrint> {
    let doc = sw_render::RenderDoc::open(pdf.to_vec()).map_err(|e| Error::Pdf(e.to_string()))?;
    let scale = PRINT_DPI / 72.0;
    let mut pages = Vec::new();
    let mut all = Sha256::new();
    for i in 0..doc.page_count() {
        let (pw, ph) = doc.page_size(i).map_err(|e| Error::Pdf(e.to_string()))?;
        let render = doc.render(i, scale).map_err(|e| Error::Pdf(e.to_string()))?;
        let mut lines: Vec<(String, [f32; 4])> = text_lines(&doc, i);
        let ocr = engine.read(&OcrRequest { image: &render, roi: None, words: &[] })?;
        for l in &ocr.lines {
            // the box around the characters (as returned pages are read), not the detector's padded line box
            let pts: Vec<[f32; 2]> = if l.chars.is_empty() { l.quad.to_vec() } else { l.chars.iter().flat_map(|c| c.quad).collect() };
            let xs = pts.iter().map(|p| p[0] / scale);
            let ys = pts.iter().map(|p| p[1] / scale);
            let b = [xs.clone().fold(f32::MAX, f32::min), ys.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max), ys.fold(f32::MIN, f32::max)];
            if !lines.iter().any(|(_, t)| iou(*t, b) >= 0.5) {
                lines.push((l.text.clone(), b));
            }
        }
        lines.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]).then(a.1[0].total_cmp(&b.1[0])));
        let lines: Vec<LinePrint> = lines
            .into_iter()
            .filter_map(|(t, b)| {
                let text = norm(&t);
                if text.is_empty() {
                    return None;
                }
                let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
                all.update(digest);
                Some(LinePrint { minhash: minhash(&text), digest, text, bbox: [b[0] / pw, b[1] / ph, b[2] / pw, b[3] / ph] })
            })
            .collect();
        pages.push(PagePrint { page: i, size_pt: (pw, ph), lines, ink_hash: ink_hash(&render) });
    }
    Ok(DocPrint { version: 1, pages, doc_digest: all.finalize().into() })
}
