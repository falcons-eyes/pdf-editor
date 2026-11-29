//! Checking a known string against a crop: the CTC forward probability of that exact string (all alignments),
//! next to the probability of the single best path. "Is this crop `3,000,000`?" is far more reliable than
//! reading it from scratch, which is what change detection needs when the original text is known.

use super::rec::Logits;

fn lse(a: f32, b: f32) -> f32 {
    if a == f32::NEG_INFINITY {
        return b;
    }
    if b == f32::NEG_INFINITY {
        return a;
    }
    let m = a.max(b);
    m + ((a - m).exp() + (b - m).exp()).ln()
}

fn ln(p: f32) -> f32 {
    if p > 1e-30 { p.ln() } else { -69.0 }
}

/// Class index of each char of `text` (dictionary entry k → class k + 1, a space → the last class), or None
/// if a char is not in the dictionary.
fn labels(dict: &[String], text: &str) -> Option<Vec<usize>> {
    text.chars()
        .map(|c| {
            if c == ' ' {
                return dict.iter().position(|d| d == " ").map(|k| k + 1).or(Some(dict.len() + 1));
            }
            let mut b = [0u8; 4];
            let s: &str = c.encode_utf8(&mut b);
            dict.iter().position(|d| d == s).map(|k| k + 1)
        })
        .collect()
}

/// log P(text | logits), summed over every CTC alignment (blanks between and around the labels, repeats
/// collapsed). `None` if `text` has a char outside the dictionary.
pub fn ctc_log_prob(l: &Logits, dict: &[String], text: &str) -> Option<f32> {
    let lab = labels(dict, text)?;
    let t_len = l.frames;
    if t_len == 0 {
        return Some(if lab.is_empty() { 0.0 } else { f32::NEG_INFINITY });
    }
    let mut ext = Vec::with_capacity(2 * lab.len() + 1);
    ext.push(0usize);
    for &k in &lab {
        ext.push(k);
        ext.push(0);
    }
    let s_len = ext.len();
    let mut a = vec![f32::NEG_INFINITY; s_len];
    let r0 = l.row(0);
    a[0] = ln(r0[0]);
    if s_len > 1 {
        a[1] = ln(r0[ext[1]]);
    }
    for t in 1..t_len {
        let r = l.row(t);
        let mut n = vec![f32::NEG_INFINITY; s_len];
        for s in 0..s_len {
            let mut v = a[s];
            if s >= 1 {
                v = lse(v, a[s - 1]);
            }
            if s >= 2 && ext[s] != 0 && ext[s] != ext[s - 2] {
                v = lse(v, a[s - 2]);
            }
            if v != f32::NEG_INFINITY {
                n[s] = v + ln(r[ext[s]]);
            }
        }
        a = n;
    }
    Some(if s_len > 1 { lse(a[s_len - 1], a[s_len - 2]) } else { a[0] })
}

/// log P of the single most likely path (each frame's best class).
pub fn best_path_log_prob(l: &Logits) -> f32 {
    (0..l.frames).map(|t| ln(l.row(t).iter().copied().fold(0.0, f32::max))).sum()
}

/// A known string checked against a crop.
#[derive(Clone, Debug, PartialEq)]
pub struct TextScore {
    /// log P(the string), all alignments.
    pub lp_text: f32,
    /// log P(the best single path).
    pub lp_best: f32,
    /// What the crop reads as on its own (greedy).
    pub best: String,
}
