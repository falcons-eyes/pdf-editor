//! `OcrPage` → `PageText`: lines in reading order, separators, NFC, pixels to points.

use crate::types::{max_x, max_y, min_x, min_y, slice, union, CharBox, OcrLine, OcrPage, Quad};
use sw_model::{CharQuad, PageText};
use unicode_normalization::UnicodeNormalization;

impl OcrPage {
    /// The page's text for the find code. `scale` is pixels per point (the render scale), so boxes come out
    /// in view-space points like `TextRun::view_bbox`.
    ///
    /// Lines whose vertical centres are within half a line height share a row; rows run top to bottom and
    /// lines in a row left to right. Within a row a gap wider than two line heights is `\t`, otherwise a space;
    /// rows are joined with `\n`. Text is NFC (Hangul as composed syllables).
    pub fn to_page_text(&self, scale: f32) -> PageText {
        let mut order: Vec<&OcrLine> = self.lines.iter().filter(|l| !l.text.is_empty()).collect();
        order.sort_by(|a, b| min_y(&a.quad).total_cmp(&min_y(&b.quad)));
        let mut rows: Vec<Vec<&OcrLine>> = Vec::new();
        for l in order {
            let (c, h) = centre_height(&l.quad);
            match rows.last_mut() {
                Some(row) if { let (rc, rh) = centre_height(&row[0].quad); (c - rc).abs() < 0.5 * h.min(rh) } => row.push(l),
                _ => rows.push(vec![l]),
            }
        }
        let k = if scale > 0.0 { 1.0 / scale } else { 1.0 };
        let mut out = PageText::default();
        for (ri, row) in rows.iter_mut().enumerate() {
            if ri > 0 {
                out.push_char('\n', None);
            }
            row.sort_by(|a, b| min_x(&a.quad).total_cmp(&min_x(&b.quad)));
            for (li, l) in row.iter().enumerate() {
                if li > 0 {
                    let prev = &row[li - 1].quad;
                    let gap = min_x(&l.quad) - max_x(prev);
                    let h = centre_height(prev).1.min(centre_height(&l.quad).1);
                    out.push_char(if gap > 2.0 * h { '\t' } else { ' ' }, None);
                }
                push_line(&mut out, l, k);
            }
        }
        out
    }
}

fn centre_height(q: &Quad) -> (f32, f32) {
    let (y0, y1) = (min_y(q), max_y(q));
    ((y0 + y1) / 2.0, y1 - y0)
}

fn push_line(out: &mut PageText, l: &OcrLine, k: f32) {
    let src: Vec<char> = l.text.chars().collect();
    let boxes: Vec<CharBox> = if l.chars.len() == src.len() {
        l.chars.clone()
    } else {
        (0..src.len()).map(|i| CharBox { quad: slice(&l.quad, i, src.len()), estimated: true }).collect()
    };
    // NFC in chunks: a chunk grows while the next char composes with it, so each composed char knows which
    // source chars (and boxes) it came from.
    let mut i = 0;
    while i < src.len() {
        let mut j = i + 1;
        while j < src.len() && composes(&src[i..j], src[j]) {
            j += 1;
        }
        let nfc: Vec<char> = src[i..j].iter().copied().nfc().collect();
        if nfc.len() == j - i {
            for (n, c) in nfc.iter().enumerate() {
                out.push_char(*c, Some(to_points(&boxes[i + n], k)));
            }
        } else {
            let quads: Vec<Quad> = boxes[i..j].iter().map(|b| b.quad).collect();
            let estimated = boxes[i..j].iter().any(|b| b.estimated);
            let joined = CharBox { quad: union(&quads), estimated };
            for c in nfc {
                out.push_char(c, Some(to_points(&joined, k)));
            }
        }
        i = j;
    }
}

/// Does `c` change the NFC form of `chunk` other than by being appended?
fn composes(chunk: &[char], c: char) -> bool {
    let a: Vec<char> = chunk.iter().copied().nfc().collect();
    let b: Vec<char> = chunk.iter().copied().chain(std::iter::once(c)).nfc().collect();
    !(b.len() == a.len() + 1 && b[..a.len()] == a[..] && b[a.len()] == c)
}

fn to_points(b: &CharBox, k: f32) -> CharQuad {
    let q = b.quad.map(|p| [p[0] * k, p[1] * k]);
    CharQuad { quad: q, estimated: b.estimated }
}
