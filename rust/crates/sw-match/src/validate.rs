//! Does a read make sense for its kind: real dates, amount formats, account digit counts, names.

use crate::diff::Kind;
use regex::Regex;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, s: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(s).unwrap())
}

pub(crate) fn amount_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"\d{1,3}(?:,\d{3})+|\d+\s*(?:원|₩)|₩\s*\d|\$\s*\d")
}
pub(crate) fn date_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(\d{4})\s*[.\-/년]\s*(\d{1,2})\s*[.\-/월]\s*(\d{1,2})")
}
pub(crate) fn account_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"\d{2,6}(?:-\d{2,7}){1,4}")
}
pub(crate) fn name_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?:성명|이름|임대인|임차인|대표자?)\s*[가-힣]{2,4}")
}

/// A real calendar date (Gregorian, years 1900–2199).
pub fn date_ok(y: i32, m: u32, d: u32) -> bool {
    if !(1900..=2199).contains(&y) || !(1..=12).contains(&m) || d == 0 {
        return false;
    }
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize];
    d <= days
}

fn digits(s: &str) -> usize {
    s.chars().filter(|c| c.is_ascii_digit()).count()
}

fn number_tokens_clean(s: &str) -> bool {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"[0-9][0-9,OoIl]*[0-9OoIl]|[OoIl][0-9,]*[0-9]").find_iter(s).all(|m| m.as_str().chars().all(|c| c.is_ascii_digit() || c == ','))
}

/// Whether `s` is a well-formed value of `kind` (a read failing this is never called "changed").
pub fn passes(kind: Kind, s: &str) -> bool {
    match kind {
        // every number-like token must be only digits and commas (a letter O or l inside is a misread)
        Kind::Amount => amount_re().is_match(s) && number_tokens_clean(s),
        Kind::Date => date_re().captures_iter(s).any(|c| date_ok(c[1].parse().unwrap_or(0), c[2].parse().unwrap_or(0), c[3].parse().unwrap_or(0))),
        Kind::Account => account_re().find_iter(s).any(|m| (10..=14).contains(&digits(m.as_str()))),
        Kind::Name => name_re().is_match(s),
        Kind::Other => true,
    }
}

/// The birth date in a registration number is a real date (century from the 7th digit: 1/2/5/6 → 1900s,
/// 3/4/7/8 → 2000s, 9/0 → 1800s).
pub fn rrn_date_ok(s: &str) -> bool {
    let d: Vec<u32> = s.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 13 {
        return false;
    }
    let century = match d[6] {
        1 | 2 | 5 | 6 => 1900,
        3 | 4 | 7 | 8 => 2000,
        _ => 1800,
    };
    date_ok(century + (d[0] * 10 + d[1]) as i32, d[2] * 10 + d[3], d[4] * 10 + d[5])
}

/// Account digit counts by bank. The made-up demo banks only; a bank not in the table is not checked (real
/// banks are added only where the count is publicly documented).
pub fn account_len_ok(bank: &str, digits: &str) -> bool {
    let n = digits.chars().filter(|c| c.is_ascii_digit()).count();
    let want = match bank.trim_end_matches("은행") {
        "한빛" | "새벽" => 12,
        "누리" => 13,
        "다온" => 11,
        "가람" => 14,
        _ => return true,
    };
    n == want
}

/// Line items add up to the total.
pub fn invoice_sum_ok(items: &[i64], total: i64) -> bool {
    items.iter().sum::<i64>() == total
}
