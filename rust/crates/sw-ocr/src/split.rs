//! A word box split into character boxes by advance width, for engines that only give word boxes (Vision).

use crate::{CharBox, Quad};

/// Rough advance of a char in ems: digits are tabular, Hangul and CJK are one em.
fn units(c: char) -> f32 {
    match c {
        '0'..='9' => 0.6,
        ' ' | 'i' | 'l' | 'I' | 'j' | '.' | ',' | ':' | ';' | '!' | '|' | '\'' => 0.3,
        '-' | '(' | ')' | '[' | ']' | 'f' | 't' | 'r' => 0.4,
        'm' | 'w' | 'M' | 'W' | '@' => 0.9,
        'A'..='Z' => 0.7,
        'a'..='z' => 0.55,
        c if c.is_ascii() => 0.6,
        _ => 1.0,
    }
}

/// One estimated box per char of `word`, slicing `q` along its top and bottom edges.
pub fn split_word(q: &Quad, word: &str) -> Vec<CharBox> {
    let u: Vec<f32> = word.chars().map(units).collect();
    let total: f32 = u.iter().sum::<f32>().max(1e-6);
    let lerp = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let mut acc = 0.0;
    u.iter()
        .map(|w| {
            let (t0, t1) = (acc / total, (acc + w) / total);
            acc += w;
            let t1 = if (t1 - 1.0).abs() < 1e-6 { 1.0 } else { t1 };
            CharBox { quad: [lerp(q[0], q[1], t0), lerp(q[0], q[1], t1), lerp(q[3], q[2], t1), lerp(q[3], q[2], t0)], estimated: true }
        })
        .collect()
}
