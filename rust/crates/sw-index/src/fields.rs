//! Facts pulled from a document for cross-checks: the business registration number (checksum verified), the
//! company name, and bank accounts as (bank, HMAC, last four digits). Accounts are never kept as text.

use crate::keys::{hmac_digits, IndexKey};
use crate::pii::{pii_spans, PiiKind};
use regex::Regex;
use std::sync::OnceLock;
use sw_model::PageText;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Account {
    pub bank: Option<String>,
    /// hex HMAC of the digits
    pub hmac: String,
    pub last4: String,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DocFields {
    pub bizno: Option<String>,
    pub company: Option<String>,
    pub accounts: Vec<Account>,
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

fn re(cell: &'static OnceLock<Regex>, s: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(s).unwrap())
}

/// A company name with its legal-form words and spaces removed, for matching.
pub fn norm_company(s: &str) -> String {
    s.replace("주식회사", "").replace("(주)", "").replace("㈜", "").chars().filter(|c| !c.is_whitespace()).collect()
}

/// The first bank name: the two Hangul syllables before "은행" (OCR text often has no space before it, so a
/// greedy match would take "입금계좌새벽은행"), or a word ending in "뱅크".
fn bank_in(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    for i in 2..chars.len().saturating_sub(1) {
        if chars[i] == '은' && chars[i + 1] == '행' {
            let name: String = chars[i - 2..i].iter().collect();
            if name.chars().all(|c| ('가'..='힣').contains(&c)) {
                return Some(format!("{name}은행"));
            }
        }
    }
    static BANK: OnceLock<Regex> = OnceLock::new();
    re(&BANK, r"[가-힣]{2,4}뱅크").find(s).map(|m| m.as_str().to_string())
}

pub fn extract_fields(t: &PageText, k: &IndexKey) -> DocFields {
    static BIZ: OnceLock<Regex> = OnceLock::new();
    static CO: OnceLock<Regex> = OnceLock::new();
    let mut f = DocFields::default();
    // a bank book names its bank once, at the top; an account line without a bank name takes that one
    let doc_bank = bank_in(&t.text);
    for line in t.text.split('\n') {
        if f.bizno.is_none() {
            // digit boundaries by hand: OCR text often has no spaces, so \b does not hold next to Hangul
            let ok = |m: &regex::Match| {
                let b = line[..m.start()].chars().next_back();
                let a = line[m.end()..].chars().next();
                !b.is_some_and(|c| c.is_ascii_digit() || c == '-') && !a.is_some_and(|c| c.is_ascii_digit() || c == '-') && biz_ok(m.as_str())
            };
            if let Some(m) = re(&BIZ, r"\d{3}-\d{2}-\d{5}").find_iter(line).find(ok) {
                f.bizno = Some(m.as_str().to_string());
            }
        }
        if f.company.is_none() {
            if let Some(c) = re(&CO, r"(?:상호|회사명|공급자|예금주)\s*[:：]?\s*([^\s]+(?:\s[^\s\d]+)?)").captures(line) {
                let name = c[1].trim_end_matches(|ch: char| ch == ',' || ch == ':');
                if !name.chars().any(|ch| ch.is_ascii_digit()) {
                    f.company = Some(name.to_string());
                }
            }
        }
        for (r, kind) in pii_spans(line) {
            if kind != PiiKind::Account {
                continue;
            }
            let digits: String = line[r.clone()].chars().filter(|c| c.is_ascii_digit()).collect();
            let bank = bank_in(line).or_else(|| doc_bank.clone());
            f.accounts.push(Account { bank, hmac: hmac_digits(k, &digits).iter().map(|b| format!("{b:02x}")).collect(), last4: digits[digits.len().saturating_sub(4)..].to_string() });
        }
    }
    f
}
