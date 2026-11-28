//! Dates without a date crate: ms since the Unix epoch (UTC), as the JS code uses them.

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// days since 1970-01-01 for a proleptic Gregorian date (H. Hinnant's algorithm)
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// JS Date.UTC with month 1-based; out-of-range fields roll over like JS
pub fn utc_ms(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    // normalise the month like Date.UTC
    let y2 = y + (mo - 1).div_euclid(12);
    let m2 = (mo - 1).rem_euclid(12) + 1;
    ((days_from_civil(y2, m2, 1) + d - 1) * 86400 + h * 3600 + mi * 60 + s) * 1000
}

/// (year, month, day, hour, minute, second) of a ms timestamp, UTC
pub fn parts(ms: i64) -> (i64, i64, i64, i64, i64, i64) {
    let secs = ms.div_euclid(1000);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (y, m, d) = civil_from_days(days);
    (y, m, d, rem / 3600, (rem / 60) % 60, rem % 60)
}

/// pdf-lib's PDFString.fromDate: "D:YYYYMMDDHHmmSSZ" (UTC)
pub fn pdf_date_string(ms: i64) -> String {
    let (y, m, d, h, mi, s) = parts(ms);
    format!("D:{y:04}{m:02}{d:02}{h:02}{mi:02}{s:02}Z")
}

/// ISO date "YYYY-MM-DD"
pub fn iso_date(ms: i64) -> String {
    let (y, m, d, ..) = parts(ms);
    format!("{y:04}-{m:02}-{d:02}")
}

/// X.509 validity time as forge writes it: UTCTime before 2050, GeneralizedTime from 2050
pub fn asn1_validity(ms: i64) -> Vec<u8> {
    let (y, m, d, h, mi, s) = parts(ms);
    if (1950..2050).contains(&y) {
        crate::der::tlv(0x17, format!("{:02}{m:02}{d:02}{h:02}{mi:02}{s:02}Z", y % 100).as_bytes())
    } else {
        crate::der::tlv(0x18, format!("{y:04}{m:02}{d:02}{h:02}{mi:02}{s:02}Z").as_bytes())
    }
}

fn digits(s: &[u8], i: &mut usize, n: usize) -> Option<i64> {
    if *i + n > s.len() || !s[*i..*i + n].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let v = std::str::from_utf8(&s[*i..*i + n]).ok()?.parse().ok()?;
    *i += n;
    Some(v)
}

/// UTCTime (23) / GeneralizedTime (24) -> ms (port of der.js `time`)
pub fn asn1_time(tag: u32, v: &[u8]) -> Option<i64> {
    let mut i = 0;
    let (y, mo, d, h, mi, s);
    let mut frac_ms = 0i64;
    if tag == 23 {
        let yy = digits(v, &mut i, 2)?;
        mo = digits(v, &mut i, 2)?;
        d = digits(v, &mut i, 2)?;
        h = digits(v, &mut i, 2)?;
        mi = digits(v, &mut i, 2)?;
        s = digits(v, &mut i, 2).unwrap_or(0);
        if i < v.len() && v[i] == b'.' {
            i += 1;
            let st = i;
            while i < v.len() && v[i].is_ascii_digit() {
                i += 1;
            }
            if i == st {
                return None;
            }
        }
        y = yy + if yy < 50 { 2000 } else { 1900 };
    } else if tag == 24 {
        y = digits(v, &mut i, 4)?;
        mo = digits(v, &mut i, 2)?;
        d = digits(v, &mut i, 2)?;
        h = digits(v, &mut i, 2)?;
        mi = digits(v, &mut i, 2).unwrap_or(0);
        s = digits(v, &mut i, 2).unwrap_or(0);
        if i < v.len() && (v[i] == b'.' || v[i] == b',') {
            i += 1;
            let st = i;
            while i < v.len() && v[i].is_ascii_digit() {
                i += 1;
            }
            if i == st {
                return None;
            }
            let f: f64 = format!("0.{}", std::str::from_utf8(&v[st..i]).ok()?).parse().ok()?;
            frac_ms = (f * 1000.0).round() as i64;
        }
    } else {
        return None;
    }
    let mut ms = utc_ms(y, mo, d, h, mi, s) + frac_ms;
    if i < v.len() {
        match v[i] {
            b'Z' => i += 1,
            b'+' | b'-' => {
                let sign = if v[i] == b'-' { -1 } else { 1 };
                i += 1;
                let th = digits(v, &mut i, 2)?;
                let tm = digits(v, &mut i, 2)?;
                ms -= sign * (th * 60 + tm) * 60000;
            }
            _ => return None,
        }
    }
    if i != v.len() {
        return None;
    }
    Some(ms)
}

/// "D:YYYYMMDDHHmmSS+HH'mm'" -> ms (port of pdfobj.js `pdfDate`)
pub fn pdf_date(s: &str) -> Option<i64> {
    let b = s.trim().as_bytes();
    let mut i = 0;
    if b.starts_with(b"D:") {
        i = 2;
    }
    let y = digits(b, &mut i, 4)?;
    let mo = digits(b, &mut i, 2).unwrap_or(1);
    let d = digits(b, &mut i, 2).unwrap_or(1);
    let h = digits(b, &mut i, 2).unwrap_or(0);
    let mi = digits(b, &mut i, 2).unwrap_or(0);
    let sec = digits(b, &mut i, 2).unwrap_or(0);
    let mut ms = utc_ms(y, mo, d, h, mi, sec);
    let skip_ws = |i: &mut usize| {
        while *i < b.len() && b[*i].is_ascii_whitespace() {
            *i += 1;
        }
    };
    skip_ws(&mut i);
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        let sign = if b[i] == b'-' { -1 } else { 1 };
        i += 1;
        skip_ws(&mut i);
        let th = digits(b, &mut i, 2).unwrap_or(0);
        if i < b.len() && b[i] == b'\'' {
            i += 1;
        }
        let tm = digits(b, &mut i, 2).unwrap_or(0);
        ms -= sign * (th * 60 + tm) * 60000;
    }
    Some(ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!(utc_ms(1970, 1, 1, 0, 0, 0), 0);
        assert_eq!(utc_ms(2026, 11, 28, 12, 0, 0), 1795867200000);
        assert_eq!(pdf_date_string(1795867200000), "D:20261128120000Z");
        assert_eq!(pdf_date("D:20261128210000+09'00'"), Some(1795867200000));
        assert_eq!(asn1_time(23, b"261128120000Z"), Some(1795867200000));
        assert_eq!(asn1_time(24, b"20261128120000.5Z"), Some(1795867200500));
        let (y, m, d, ..) = parts(1795867200000);
        assert_eq!((y, m, d), (2026, 11, 28));
    }
}
