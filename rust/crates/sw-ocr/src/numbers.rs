//! Number candidates for [`crate::pipeline::Pipeline`] and the step that puts its re-reads back into the page text.
//!
//! The candidates are the bench's "priors" (spec E4): any run of digits that could be a registration, card, phone,
//! account or business number gets re-read with that field's charset and pattern. A re-read that passes its own
//! check then replaces what the free read saw in that region, so the find code downstream sees the better text.

use crate::field::{Check, FieldRead};
use crate::pipeline::Candidate;
use crate::Quad;
use regex::Regex;
use std::sync::OnceLock;
use sw_model::{CharQuad, PageText};

fn digits(s: &str) -> usize {
    s.chars().filter(|c| c.is_ascii_digit()).count()
}

fn digit_string(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn bbox(qs: &[Quad]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for q in qs {
        for p in q {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
    }
    b
}

/// Runs of 9 to 26 digits, spaces, dots and dashes that start and end with a digit, each with the fields its
/// digit count could be: 13 registration, 16 card, 9 phone, 10 phone/account/business, 11 phone/account,
/// 12 to 14 account, and 14 or 15 card too (a card read with a repeated digit merged). The region is the run's box grown by 0.15 of a glyph's height (from the chars' own quads, so
/// a sideways run is not grown by its length).
pub fn number_candidates(text: &PageText) -> Vec<Candidate> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[0-9][0-9 .\-]{7,24}[0-9]").unwrap());
    let mut out = Vec::new();
    for m in re.find_iter(&text.text) {
        let (s, e) = (text.char_index(m.start()), text.char_index(m.end()));
        let qs: Vec<Quad> = text.quads(s..e).into_iter().map(|c| c.quad).collect();
        if qs.is_empty() {
            continue;
        }
        let b = bbox(&qs);
        // a glyph's height from its own quad (its left edge), so a sideways run is not padded by its length
        let gh = qs.iter().map(|q| ((q[3][0] - q[0][0]).powi(2) + (q[3][1] - q[0][1]).powi(2)).sqrt()).sum::<f32>() / qs.len() as f32;
        let pad = 0.15 * gh;
        let region = [[b[0] - pad, b[1] - pad], [b[2] + pad, b[1] - pad], [b[2] + pad, b[3] + pad], [b[0] - pad, b[3] + pad]];
        let names: &[&str] = match digits(m.as_str()) {
            13 => &["rrn"],
            16 => &["card"],
            9 => &["phone"],
            10 => &["phone", "account", "bizno"],
            11 => &["phone", "account"],
            12 => &["account"],
            // a card that lost a repeated digit or two ("4111" read as "411"); see `restores_repeats`
            14 => &["account", "card"],
            15 => &["card"],
            _ => &[],
        };
        out.extend(names.iter().filter_map(|n| crate::field::spec(n)).map(|spec| Candidate { page: 0, region, spec }));
    }
    out
}

/// `new` is `free` with nothing changed but some runs of one digit made longer: the one slip a card's re-read may
/// put right (CTC merges a repeated digit, "4111" read as "411"). Any other change that passes Luhn is a guess.
fn restores_repeats(free: &str, new: &str) -> bool {
    let runs = |s: &str| {
        let mut v: Vec<(char, usize)> = Vec::new();
        for c in s.chars().filter(char::is_ascii_digit) {
            match v.last_mut() {
                Some((d, n)) if *d == c => *n += 1,
                _ => v.push((c, 1)),
            }
        }
        v
    };
    let (a, b) = (runs(free), runs(new));
    a.len() == b.len() && a.iter().zip(&b).all(|((c, n), (d, m))| c == d && m >= n)
}

/// A read worth trusting: it has text, did not fail, and passed the check its field has (a card or business
/// number must have its check digit confirmed; a digit-count check was already applied when it was read).
fn usable(c: &Candidate, r: &FieldRead) -> bool {
    r.text.is_some() && !r.failed && (matches!(c.spec.check, Check::None | Check::Digits(..)) || r.checked)
}

/// `text` with every region's best usable re-read in place of the chars whose box centres fall inside the
/// region (on one line: the piece nearest the region's centre; from its first digit to its last). When those chars already fit a field raised for
/// the region they stay, unless the re-read is of that same field with the same digits and no fewer separators (a shape fix). A re-read whose digits are only part of the free read's is not taken (it would drop the rest). Candidates
/// with the same region compete: the highest margin wins. A read whose char boxes don't match its text gets the region's chars' union box sliced evenly.
pub fn splice_fields(text: &PageText, fields: &[(Candidate, FieldRead)]) -> PageText {
    // the best read per region
    let mut best: Vec<(&Candidate, &FieldRead)> = Vec::new();
    for (c, r) in fields.iter().filter(|(c, r)| usable(c, r)) {
        match best.iter_mut().find(|(b, _)| b.region == c.region) {
            Some(slot) if r.margin > slot.1.margin => *slot = (c, r),
            Some(_) => {}
            None => best.push((c, r)),
        }
    }
    let chars: Vec<char> = text.text.chars().collect();
    // each one's char range in `text`
    let mut edits: Vec<(std::ops::Range<usize>, &FieldRead)> = best
        .into_iter()
        .filter_map(|(c, r)| {
            let b = bbox(&[c.region]);
            let inside: Vec<usize> = text
                .boxes
                .iter()
                .enumerate()
                .filter_map(|(i, q)| {
                    let q = q.as_ref()?;
                    let (x, y) = (q.quad.iter().map(|p| p[0]).sum::<f32>() / 4.0, q.quad.iter().map(|p| p[1]).sum::<f32>() / 4.0);
                    (x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3]).then_some(i)
                })
                .collect();
            // one line only: the chars inside, split where a line or column ends, and the piece whose digits sit
            // nearest the region's centre (padding can reach a neighbouring line)
            let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            let centre = |i: usize| {
                let q = text.boxes[i].as_ref().map(|q| q.quad).unwrap_or_default();
                (q.iter().map(|p| p[0]).sum::<f32>() / 4.0, q.iter().map(|p| p[1]).sum::<f32>() / 4.0)
            };
            let mut pieces: Vec<Vec<usize>> = Vec::new();
            for &i in &inside {
                let same = pieces.last().and_then(|p| p.last()).is_some_and(|&j| !chars[j.min(i)..=i.max(j)].iter().any(|c| *c == '\n' || *c == '\t'));
                if same { pieces.last_mut().unwrap().push(i) } else { pieces.push(vec![i]) }
            }
            let dist = |p: &Vec<usize>| {
                let d: Vec<usize> = p.iter().copied().filter(|&i| chars[i].is_ascii_digit()).collect();
                if d.is_empty() { return f32::MAX; }
                let (x, y) = d.iter().map(|&i| centre(i)).fold((0.0, 0.0), |a, c| (a.0 + c.0, a.1 + c.1));
                ((x / d.len() as f32 - cx).powi(2) + (y / d.len() as f32 - cy).powi(2)).sqrt()
            };
            let piece = pieces.iter().min_by(|a, b| dist(a).total_cmp(&dist(b)))?;
            // from the first digit to the last: the padding can take in a space or a letter on either side
            let digit = |i: &&usize| chars[**i].is_ascii_digit();
            let range = *piece.iter().find(digit)?..*piece.iter().rev().find(digit)? + 1;
            // the free read already fits a field raised for this region: keep it (a re-read crop can take in a
            // neighbouring char, and a confident read of the wrong field can still win on margin)
            let free: String = chars[range.clone()].iter().collect();
            let fits: Vec<&str> = fields.iter().filter(|(o, _)| o.region == c.region && o.spec.passes(&free)).map(|(o, _)| o.spec.name).collect();
            // a re-read of a field the free read already fits, with the same digits, only fixes the shape (a lost
            // dash the page's patterns need); a re-read of another field would change what kind of number it is
            let new = r.text.as_deref().unwrap_or_default();
            let seps = |s: &str| s.chars().filter(|c| !c.is_ascii_digit()).count();
            let shape_fix = digit_string(&free) == digit_string(new) && seps(new) >= seps(&free) && fits.contains(&c.spec.name);
            // a card's re-read always passes Luhn, so it may only put back what the free read merged
            let honest = !matches!(c.spec.check, Check::Luhn) || restores_repeats(&free, new);
            // a re-read whose digits are only part of the free read's ("+82 10-…" read as "10-…") fixes nothing and
            // would drop the rest
            let (fd, nd) = (digit_string(&free), digit_string(new));
            let drops_only = nd.len() < fd.len() && fd.contains(&nd);
            ((fits.is_empty() || shape_fix) && honest && !drops_only).then_some((range, r))
        })
        .collect();
    // last first, so earlier ranges stay valid; of two overlapping ranges the one starting later is kept
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut chars = chars;
    let mut boxes = text.boxes.clone();
    let mut done_from = usize::MAX;
    for (range, read) in edits {
        if range.end > done_from {
            continue;
        }
        let new: Vec<char> = read.text.as_deref().unwrap_or_default().chars().collect();
        let quads: Vec<Option<CharQuad>> = if read.chars.len() == new.len() {
            read.chars.iter().map(|c| Some(CharQuad { quad: c.quad, estimated: c.estimated })).collect()
        } else {
            let old: Vec<Quad> = boxes[range.clone()].iter().flatten().map(|q| q.quad).collect();
            let b = bbox(&old);
            let w = (b[2] - b[0]) / new.len().max(1) as f32;
            (0..new.len())
                .map(|i| {
                    let x = b[0] + i as f32 * w;
                    Some(CharQuad { quad: [[x, b[1]], [x + w, b[1]], [x + w, b[3]], [x, b[3]]], estimated: true })
                })
                .collect()
        };
        done_from = range.start;
        chars.splice(range.clone(), new);
        boxes.splice(range, quads);
    }
    PageText { text: chars.into_iter().collect(), boxes }
}
