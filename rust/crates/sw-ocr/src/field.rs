//! Constrained field reads: a crop, the characters it may hold and the pattern it must match.
//!
//! Paddle decodes the recognizer's CTC output with the pattern built in (best path through the product of the
//! CTC lattice and the pattern's DFA), so a weak model still returns a well-formed number. Vision reads the crop
//! with language correction off and takes the first candidate that matches. Check digits (Luhn for cards, the
//! business number checksum) then confirm a read where they apply; registration numbers have no usable check
//! digit (numbers issued from October 2020 do not follow it).

use crate::{CharBox, Quad};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    None,
    Luhn,
    BizNo,
    /// The digit count must be within this range (accounts: 10 to 14).
    Digits(usize, usize),
}

#[derive(Debug)]
pub struct FieldSpec {
    pub name: &'static str,
    /// Every character the field may contain.
    pub charset: &'static str,
    /// The whole field must match this (regex, ASCII classes only).
    pub pattern: &'static str,
    pub check: Check,
}

static SPECS: [FieldSpec; 5] = [
    FieldSpec { name: "rrn", charset: "0123456789-", pattern: "[0-9]{6}-?[0-9]{7}", check: Check::None },
    // one separator all the way (spaces, dashes or none), like the page's card pattern: a read that lost one space
    // doesn't fit yet, so its re-read can put the shape right
    FieldSpec {
        name: "card",
        charset: "0123456789 -",
        pattern: "[0-9]{4}( [0-9]{4}){3}|[0-9]{4}(-[0-9]{4}){3}|[0-9]{16}",
        check: Check::Luhn,
    },
    FieldSpec { name: "bizno", charset: "0123456789-", pattern: "[0-9]{3}-[0-9]{2}-[0-9]{5}", check: Check::BizNo },
    FieldSpec {
        name: "phone",
        charset: "0123456789-",
        pattern: "01[016789]-?[0-9]{3,4}-?[0-9]{4}|0[0-9]{1,2}-?[0-9]{3,4}-?[0-9]{4}",
        check: Check::None,
    },
    FieldSpec { name: "account", charset: "0123456789-", pattern: "[0-9][0-9-]{8,18}[0-9]", check: Check::Digits(10, 14) },
];

pub fn specs() -> &'static [FieldSpec] {
    &SPECS
}

pub fn spec(name: &str) -> Option<&'static FieldSpec> {
    SPECS.iter().find(|s| s.name == name)
}

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

/// The card check digit (as `luhnOk` in web/pdf-editor.html).
pub fn luhn_ok(d: &str) -> bool {
    let mut s = 0;
    for (i, c) in d.chars().rev().enumerate() {
        let mut x = c.to_digit(10).unwrap_or(0);
        if i % 2 == 1 {
            x *= 2;
            if x > 9 {
                x -= 9;
            }
        }
        s += x;
    }
    !d.is_empty() && s % 10 == 0
}

/// The business registration number checksum (as `bizOk` in web/pdf-editor.html).
pub fn biz_ok(d: &str) -> bool {
    let v: Vec<u32> = d.chars().filter_map(|c| c.to_digit(10)).collect();
    if v.len() != 10 {
        return false;
    }
    let w = [1, 3, 7, 1, 3, 7, 1, 3, 5];
    let mut s: u32 = (0..9).map(|i| v[i] * w[i]).sum();
    s += (v[8] * 5) / 10;
    (10 - (s % 10)) % 10 == v[9]
}

impl FieldSpec {
    fn regex(&self) -> regex::Regex {
        regex::Regex::new(&format!("^(?:{})$", self.pattern)).expect("field pattern")
    }

    /// Whole-text pattern match plus the check (digit count, Luhn, checksum).
    pub fn passes(&self, text: &str) -> bool {
        self.regex().is_match(text) && self.check_ok(text)
    }

    fn check_ok(&self, text: &str) -> bool {
        let d = digits(text);
        match self.check {
            Check::None => true,
            Check::Luhn => luhn_ok(&d),
            Check::BizNo => biz_ok(&d),
            Check::Digits(lo, hi) => (lo..=hi).contains(&d.len()),
        }
    }

    /// The first substring of `text` that matches the pattern, as a char range.
    pub fn find_in(&self, text: &str) -> Option<std::ops::Range<usize>> {
        let re = regex::Regex::new(&format!("(?:{})", self.pattern)).expect("field pattern");
        let m = re.find_iter(text).find(|m| self.check_ok(m.as_str()) || matches!(self.check, Check::Luhn | Check::BizNo))?;
        let s = text[..m.start()].chars().count();
        Some(s..s + m.as_str().chars().count())
    }
}

pub struct FieldRequest<'a> {
    pub image: &'a image::RgbaImage,
    /// The crop in the image's pixels.
    pub region: Quad,
    pub spec: &'a FieldSpec,
}

#[derive(Clone, Debug, Default)]
pub struct FieldRead {
    /// The read, if one matching the pattern (and digit count) was found.
    pub text: Option<String>,
    /// 0..1: how plausible the read is next to an unconstrained one (1: the free read already fits).
    pub margin: f32,
    pub chars: Vec<CharBox>,
    /// A check digit confirmed it (Luhn, business number); false where the field has none.
    pub checked: bool,
    /// The engine or the re-render failed: the field is unread, which is not the same as "no match".
    pub failed: bool,
}

impl FieldRead {
    #[cfg(any(feature = "paddle", all(target_vendor = "apple", feature = "vision")))]
    pub(crate) fn from_text(spec: &FieldSpec, text: String, margin: f32, chars: Vec<CharBox>) -> FieldRead {
        if !spec.check_ok(&text) && matches!(spec.check, Check::Digits(..)) {
            return FieldRead { margin, ..FieldRead::default() };
        }
        let checked = matches!(spec.check, Check::Luhn | Check::BizNo) && spec.check_ok(&text);
        FieldRead { text: Some(text), margin, chars, checked, failed: false }
    }
}

/// Best CTC path whose text matches `spec.pattern` exactly, over characters in `spec.charset` only.
/// Returns the text, the margin `P(path) / P(best unconstrained path)` and each char's first..=last frame.
#[cfg(feature = "paddle")]
pub fn constrained_decode(l: &crate::paddle::rec::Logits, dict: &[String], spec: &FieldSpec) -> Option<(String, f32, Vec<(usize, usize)>)> {
    use regex_automata::dfa::{dense, Automaton};
    use regex_automata::{Anchored, Input};
    use std::collections::HashMap;

    let dfa = dense::DFA::new(&format!("^(?:{})$", spec.pattern)).ok()?;
    let start = dfa.start_state_forward(&Input::new("").anchored(Anchored::Yes)).ok()?;
    // allowed classes: (class index, char)
    let allowed: Vec<(usize, char)> = (1..=dict.len() + 1)
        .filter_map(|k| {
            let t = crate::paddle::rec::class_text(dict, k);
            let mut it = t.chars();
            match (it.next(), it.next()) {
                (Some(c), None) if spec.charset.contains(c) => Some((k, c)),
                _ => None,
            }
        })
        .collect();
    let step = |s, c: char| {
        let mut b = [0u8; 4];
        c.encode_utf8(&mut b).bytes().fold(s, |s, x| dfa.next_state(s, x))
    };
    let ln = |p: f32| if p > 1e-12 { p.ln() } else { -27.6 };
    // a Luhn field (the card: 16 digits, so every digit at an even place from the left is doubled) carries its sum
    // so far: digits read % 2 * 10 + sum % 10, and only paths that end on a sum of 0 are reads
    let luhn = matches!(spec.check, Check::Luhn);
    let add = |l: u8, c: char| -> u8 {
        match c.to_digit(10) {
            Some(d) if luhn => {
                let (odd, sum) = (l / 10, l % 10);
                let d = if odd == 0 { if d * 2 > 9 { d * 2 - 9 } else { d * 2 } } else { d } as u8;
                (1 - odd) * 10 + (sum + d) % 10
            }
            _ => l,
        }
    };
    // a state: (dfa state, last emitted allowed index + 1, or 0 after a blank, Luhn sum)
    type Key = (regex_automata::util::primitives::StateID, usize, u8);
    let mut cur: HashMap<Key, (f32, usize)> = HashMap::from([((start, 0, 0), (0.0, usize::MAX))]);
    // back[t][i] = (key, previous node index, what happened: 0 stay, 1 extend, 2 emit)
    let mut nodes: Vec<(Key, usize, u8, usize)> = Vec::new(); // (key, prev node, kind, frame)
    let mut free = 0.0f32;
    for t in 0..l.frames {
        let row = l.row(t);
        free += ln(row.iter().copied().fold(0.0, f32::max));
        let mut next: HashMap<Key, (f32, usize)> = HashMap::new();
        let put = |next: &mut HashMap<Key, (f32, usize)>, nodes: &mut Vec<(Key, usize, u8, usize)>, key: Key, v: f32, prev: usize, kind: u8| {
            if next.get(&key).is_none_or(|e| v > e.0) {
                nodes.push((key, prev, kind, t));
                next.insert(key, (v, nodes.len() - 1));
            }
        };
        for (&(s, last, lu), &(v, node)) in &cur {
            put(&mut next, &mut nodes, (s, 0, lu), v + ln(row[0]), node, 0);
            if last > 0 {
                let (k, _) = allowed[last - 1];
                put(&mut next, &mut nodes, (s, last, lu), v + ln(row[k]), node, 1);
            }
            for (ai, &(k, c)) in allowed.iter().enumerate() {
                if ai + 1 == last || row[k] < 1e-6 {
                    continue;
                }
                let s2 = step(s, c);
                if dfa.is_dead_state(s2) {
                    continue;
                }
                put(&mut next, &mut nodes, (s2, ai + 1, add(lu, c)), v + ln(row[k]), node, 2);
            }
        }
        cur = next;
    }
    let (_, &(best, end)) = cur
        .iter()
        .filter(|((s, _, lu), _)| dfa.is_match_state(dfa.next_eoi_state(*s)) && (!luhn || lu % 10 == 0))
        .max_by(|a, b| a.1 .0.total_cmp(&b.1 .0))?;
    // walk back
    let mut chars: Vec<(char, usize, usize)> = Vec::new();
    let mut open_end: Option<usize> = None;
    let mut n = end;
    while n != usize::MAX {
        let ((_, last, _), prev, kind, t) = nodes[n];
        match kind {
            1 => {
                open_end.get_or_insert(t);
            }
            2 => {
                let c = allowed[last - 1].1;
                chars.push((c, t, open_end.take().unwrap_or(t)));
            }
            _ => open_end = None,
        }
        n = prev;
    }
    chars.reverse();
    let text: String = chars.iter().map(|c| c.0).collect();
    Some((text, (best - free).exp().min(1.0), chars.iter().map(|c| (c.1, c.2)).collect()))
}
