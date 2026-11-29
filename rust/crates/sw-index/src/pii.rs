//! Where personal numbers are in a text, and the text with each replaced by `#` + hex of its HMAC.

use crate::keys::{hmac_digits, IndexKey};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PiiKind {
    Rrn,
    Card,
    Account,
    Passport,
}

fn anchored() -> &'static [(PiiKind, Regex)] {
    static P: OnceLock<Vec<(PiiKind, Regex)>> = OnceLock::new();
    P.get_or_init(|| {
        let re = |s: &str| Regex::new(s).unwrap();
        vec![
            (PiiKind::Card, re(r"^\d{4}[ -]?\d{4}[ -]?\d{4}[ -]?\d{4}$|^3[47]\d{2}[ -]?\d{6}[ -]?\d{5}$")),
            (PiiKind::Rrn, re(r"^\d{6} ?-? ?[1-8]\d{6}$")),
            (PiiKind::Account, re(r"^\d{2,6}(?:[- ]\d{2,7}){1,4}$|^\d{10,14}$")),
        ]
    })
}

fn runs() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[0-9](?:[0-9 \-]*[0-9])?").unwrap())
}

fn passport() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[MSRODG](?:[0-9]{8}|[0-9]{3}[A-Z][0-9]{4})").unwrap())
}

fn kind_of(s: &str) -> Option<PiiKind> {
    let n = s.chars().filter(|c| c.is_ascii_digit()).count();
    anchored()
        .iter()
        .find(|(k, re)| re.is_match(s) && !(*k == PiiKind::Account && (!(10..=14).contains(&n) || is_bizno(s))))
        .map(|(k, _)| *k)
        // backstop: any other run of 9 or more digits (not a business number) is treated as personal
        .or_else(|| (n >= 9 && !is_bizno(s)).then_some(PiiKind::Account))
}

/// The text with OCR look-alikes next to digits folded (O/o→0, l/I/|→1, S→5, B→8), every Unicode dash
/// (U+2010–2015, − ﹘ ﹣ －) made '-', and '.', '/', '_', '·' between two digits made '-', each replacement one
/// ASCII byte; returns it with, per byte of the folded text, the byte offset in the original.
fn fold(text: &str) -> (String, Vec<usize>) {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let digitish = |i: usize| chars.get(i).is_some_and(|(_, c)| c.is_ascii_digit());
    let mut out = String::with_capacity(text.len());
    let mut map = Vec::with_capacity(text.len() + 1);
    for (i, &(b, c)) in chars.iter().enumerate() {
        let near = (i > 0 && digitish(i - 1)) || digitish(i + 1);
        let f = match c {
            'O' | 'o' if near => Some('0'),
            'l' | 'I' | '|' if near => Some('1'),
            'S' if near => Some('5'),
            'B' if near => Some('8'),
            '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{FE58}' | '\u{FE63}' | '\u{FF0D}' => Some('-'),
            '.' | '/' | '_' | '·' if i > 0 && digitish(i - 1) && digitish(i + 1) => Some('-'),
            _ => None,
        };
        match f {
            Some(r) => {
                out.push(r);
                map.push(b);
            }
            None => {
                let mut buf = [0u8; 4];
                for _ in c.encode_utf8(&mut buf).bytes() {
                    map.push(b);
                }
                out.push(c);
            }
        }
    }
    map.push(text.len());
    (out, map)
}

fn is_bizno(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 3 && parts[0].len() == 3 && parts[1].len() == 2 && parts[2].len() == 5 && crate::fields::biz_ok(s)
}

/// Byte ranges of personal numbers. Works on text without spaces (OCR often drops them, so "번호920315-…"
/// has no word boundary): runs of digits, spaces and hyphens are cut out first and each run, or else each
/// space-separated piece of it, is checked whole. Accounts need 10 to 14 digits; a business registration number
/// (3-2-5 with a valid checksum) and dates are not personal data.
pub fn pii_spans(text: &str) -> Vec<(std::ops::Range<usize>, PiiKind)> {
    let (folded, map) = fold(text);
    let back = |r: std::ops::Range<usize>| {
        let end = if r.end >= map.len() { text.len() } else { map[r.end] };
        map[r.start]..end
    };
    let mut out: Vec<_> = spans_folded(&folded).into_iter().map(|(r, k)| (back(r), k)).collect();
    // folding turns a passport's leading S or O into a digit, so passports are also looked for in the text as written
    for r in passport_spans(text) {
        if !out.iter().any(|(o, _)| o.start < r.end && r.start < o.end) {
            out.push((r, PiiKind::Passport));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

fn passport_spans(text: &str) -> Vec<std::ops::Range<usize>> {
    passport()
        .find_iter(text)
        .filter(|m| {
            let before = text[..m.start()].chars().next_back();
            let after = text[m.end()..].chars().next();
            !(before.is_some_and(|c| c.is_ascii_alphanumeric()) || after.is_some_and(|c| c.is_ascii_digit()))
        })
        .map(|m| m.range())
        .collect()
}

fn spans_folded(text: &str) -> Vec<(std::ops::Range<usize>, PiiKind)> {
    let mut out: Vec<(std::ops::Range<usize>, PiiKind)> = Vec::new();
    for m in runs().find_iter(text) {
        if let Some(k) = kind_of(m.as_str()) {
            out.push((m.range(), k));
            continue;
        }
        let mut at = m.start();
        for piece in m.as_str().split(' ') {
            let r = at..at + piece.len();
            at += piece.len() + 1;
            if let Some(k) = kind_of(piece.trim_matches('-')) {
                let lead = piece.len() - piece.trim_start_matches('-').len();
                let trail = piece.len() - piece.trim_end_matches('-').len();
                out.push((r.start + lead..r.end - trail, k));
            }
        }
    }
    for r in passport_spans(text) {
        if !out.iter().any(|(o, _)| o.start < r.end && r.start < o.end) {
            out.push((r, PiiKind::Passport));
        }
    }
    out.sort_by_key(|(r, _)| r.start);
    out
}

/// `text` with each personal number replaced by `#` + hex(HMAC of its digits).
pub fn mask_pii(text: &str, k: &IndexKey) -> String {
    let mut out = String::new();
    let mut at = 0;
    for (r, _) in pii_spans(text) {
        out.push_str(&text[at..r.start]);
        out.push('#');
        out.extend(hmac_digits(k, &text[r.clone()]).iter().map(|b| format!("{b:02x}")));
        at = r.end;
    }
    out.push_str(&text[at..]);
    out
}
