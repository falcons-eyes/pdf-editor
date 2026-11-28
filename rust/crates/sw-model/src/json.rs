//! JSON text the way the page writes it: `JSON.stringify(v)` (compact, no trailing newline).
//!
//! serde_json's compact output already escapes strings like `JSON.stringify` (`\"`, `\\`, `\b`, `\f`,
//! `\n`, `\r`, `\t`, other control characters as `\u00XX`, everything else literal, `/` unescaped).
//! Numbers differ: serde_json writes the f64 `100` as `100.0` and `1e-7` as `1e-7` but `0.000001` as
//! `1e-6`; JavaScript writes `100`, `1e-7` and `0.000001`. [`JsFormatter`] writes every f64 with
//! ECMAScript's `Number.prototype.toString` rules (and non-finite numbers as `null`, as JS does).

use serde::Serialize;
use std::io;

/// serde_json formatter: compact, numbers as JavaScript writes them.
#[derive(Clone, Copy, Debug, Default)]
pub struct JsFormatter;

impl serde_json::ser::Formatter for JsFormatter {
    fn write_f64<W: ?Sized + io::Write>(&mut self, w: &mut W, v: f64) -> io::Result<()> {
        w.write_all(js_number(v).as_bytes())
    }
    fn write_f32<W: ?Sized + io::Write>(&mut self, w: &mut W, v: f32) -> io::Result<()> {
        w.write_all(js_number(v as f64).as_bytes())
    }
}

/// `JSON.stringify(value)` as bytes.
pub fn to_js_vec<T: ?Sized + Serialize>(value: &T) -> serde_json::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(256);
    let mut ser = serde_json::Serializer::with_formatter(&mut out, JsFormatter);
    value.serialize(&mut ser)?;
    Ok(out)
}

/// `JSON.stringify(value)` as a string.
pub fn to_js_string<T: ?Sized + Serialize>(value: &T) -> serde_json::Result<String> {
    // JsFormatter and serde_json only ever write UTF-8
    to_js_vec(value).map(|v| String::from_utf8(v).expect("serde_json writes UTF-8"))
}

/// ECMAScript `Number::toString(x)` (radix 10), with `null` for NaN and infinities (`JSON.stringify`).
pub fn js_number(x: f64) -> String {
    if !x.is_finite() {
        return "null".into();
    }
    if x == 0.0 {
        return "0".into(); // also -0
    }
    // Rust's `{:e}` gives the shortest digits that round-trip, like ECMAScript requires
    let sci = format!("{:e}", x.abs());
    let (mant, exp) = sci.split_once('e').expect("LowerExp has an exponent");
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().expect("integer exponent") + 1;
    let mut s = String::with_capacity(k as usize + 8);
    if x < 0.0 {
        s.push('-');
    }
    if k <= n && n <= 21 {
        s.push_str(&digits);
        s.extend(std::iter::repeat_n('0', (n - k) as usize));
    } else if 0 < n && n <= 21 {
        s.push_str(&digits[..n as usize]);
        s.push('.');
        s.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        s.push_str("0.");
        s.extend(std::iter::repeat_n('0', (-n) as usize));
        s.push_str(&digits);
    } else {
        let e = n - 1;
        s.push_str(&digits[..1]);
        if k > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        s.push('e');
        s.push(if e < 0 { '-' } else { '+' });
        s.push_str(&e.abs().to_string());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_like_javascript() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "0"),
            (100.0, "100"),
            (-3.5, "-3.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.000001, "0.000001"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (5.684341886080802e-14, "5.684341886080802e-14"),
            (1732791234567.123, "1732791234567.123"),
            (595.2755905511812, "595.2755905511812"),
            (f64::NAN, "null"),
            (f64::INFINITY, "null"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (5e-324, "5e-324"),
        ];
        for (v, want) in cases {
            assert_eq!(js_number(*v), *want, "{v:?}");
        }
    }

    #[test]
    fn stringify_matches() {
        let v = serde_json::json!({"a": 1, "b": 2.5, "s": "줄\n\"q\" / \u{1}", "n": null});
        assert_eq!(to_js_string(&v).unwrap(), r#"{"a":1,"b":2.5,"s":"줄\n\"q\" / \u0001","n":null}"#);
        #[derive(serde::Serialize)]
        struct P {
            x: f64,
        }
        assert_eq!(to_js_string(&P { x: 72.0 }).unwrap(), r#"{"x":72}"#);
    }
}
