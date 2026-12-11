//! Nothing lost in the port: reads the STR table straight out of web/pdf-editor.html and checks that every key is in
//! both string files, that both files hold nothing else, that every template parses, and that each language keeps the
//! placeholders (and, for plain entries, the numbers and **bold** marks) of the original.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sw_i18n::{arg_names, raw, Lang};

struct Entry {
    key: String,
    /// the two array elements as JS source: [한국어, English]
    src: [String; 2],
}

fn html() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../web/pdf-editor.html");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("can't read {}: {e}", p.display()))
}

/// Skip a JS string literal starting at `i` (the quote); returns the index after it.
fn skip_str(b: &[u8], mut i: usize) -> usize {
    let q = b[i];
    i += 1;
    while i < b.len() && b[i] != q {
        if b[i] == b'\\' {
            i += 1;
        }
        i += 1;
    }
    i + 1
}

fn entries(html: &str) -> Vec<Entry> {
    let start = html.find("\nconst STR = {\n").expect("STR table not found") + "\nconst STR = {\n".len();
    let end = start + html[start..].find("\n};\n").expect("end of STR table");
    let body = &html[start..end];
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' => {
                let k_end = skip_str(b, i);
                let key = body[i + 1..k_end - 1].to_string();
                let rest = &body[k_end..];
                assert!(rest.starts_with(": ["), "unexpected text after key {key}");
                // the array: split its two elements at the top-level comma
                let mut j = k_end + 3;
                let mut depth = 0i32;
                let mut parts = Vec::new();
                let mut el_start = j;
                loop {
                    match b[j] {
                        b'"' | b'\'' | b'`' => {
                            j = skip_str(b, j);
                            continue;
                        }
                        b'(' | b'[' | b'{' => depth += 1,
                        b')' | b'}' => depth -= 1,
                        b']' if depth == 0 => {
                            parts.push(body[el_start..j].trim().to_string());
                            break;
                        }
                        b']' => depth -= 1,
                        b',' if depth == 0 => {
                            parts.push(body[el_start..j].trim().to_string());
                            el_start = j + 1;
                        }
                        _ => {}
                    }
                    j += 1;
                }
                assert_eq!(parts.len(), 2, "{key} should have [한국어, English]");
                let [ko, en]: [String; 2] = parts.try_into().unwrap();
                out.push(Entry { key, src: [ko, en] });
                i = j + 1;
            }
            _ => i += 1,
        }
    }
    out
}

/// Placeholder names in JS source, without the reserved ones; junk from JS code (`${p.n === 1 ? ...}`) is skipped.
fn js_names(src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = src;
    while let Some(a) = rest.find('{') {
        rest = &rest[a + 1..];
        if let Some(b) = rest.find(['{', '}']) {
            if rest.as_bytes()[b] == b'}' {
                let name = &rest[..b];
                let reserved = ["fm", "pc", "app", "을", "이", "은", "과", "으로"];
                if !name.is_empty() && !name.contains([' ', '"', '.', '?', ':']) && !reserved.contains(&name) {
                    out.insert(name.to_string());
                }
            }
        }
    }
    out
}

fn is_plain(src: &str) -> bool {
    src.starts_with('"') && skip_str(src.as_bytes(), 0) == src.len()
}

fn digits(s: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            v.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        v.push(cur);
    }
    v.sort();
    v
}

#[test]
fn every_html_key_is_ported_in_both_languages() {
    let es = entries(&html());
    assert!(es.len() > 900, "only {} entries found; is the extractor broken?", es.len());
    let html_keys: BTreeSet<&str> = es.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(html_keys.len(), es.len(), "duplicate keys in the HTML table");
    let mut problems = Vec::new();
    for lang in Lang::ALL {
        for k in &html_keys {
            if raw(lang, k).is_none() {
                problems.push(format!("{k}: missing in {}", lang.code()));
            }
        }
        for k in sw_i18n::keys(lang) {
            if !html_keys.contains(k) {
                problems.push(format!("{k}: in {}.toml but not in the HTML table", lang.code()));
            }
        }
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
    println!("{} keys checked in ko and en", es.len());
}

#[test]
fn templates_parse_and_keep_placeholders_numbers_and_bold() {
    let es = entries(&html());
    let mut problems = Vec::new();
    for e in &es {
        for (i, lang) in Lang::ALL.into_iter().enumerate() {
            let Some(tpl) = raw(lang, &e.key) else { continue };
            let names: BTreeSet<String> = match arg_names(tpl) {
                Ok(v) => v.into_iter().collect(),
                Err(err) => {
                    problems.push(format!("{} ({}): {err}", e.key, lang.code()));
                    continue;
                }
            };
            let mut want = js_names(&e.src[i]);
            // a function entry also reads its plural variables: pl(...) reads n, (p) => ... reads p.<name>
            if e.src[i].starts_with("pl(") {
                want.insert("n".into());
            }
            for (at, _) in e.src[i].match_indices("p.") {
                let id: String = e.src[i][at + 2..].chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
                let before = e.src[i][..at].chars().last();
                if !id.is_empty() && !before.is_some_and(|c| c.is_alphanumeric()) && !is_plain(&e.src[i]) {
                    want.insert(id);
                }
            }
            if names != want {
                problems.push(format!("{} ({}): placeholders {:?}, HTML has {:?}", e.key, lang.code(), names, want));
            }
            // reserved placeholders ({fm}, {pc}, particles) must stay too
            for r in ["{fm}", "{pc}"] {
                if e.src[i].contains(r) != tpl.contains(r) {
                    problems.push(format!("{} ({}): {r} added or dropped", e.key, lang.code()));
                }
            }
            if is_plain(&e.src[i]) {
                if digits(&e.src[i]) != digits(tpl) {
                    problems.push(format!("{} ({}): numbers changed", e.key, lang.code()));
                }
                if e.src[i].matches("**").count() != tpl.matches("**").count() {
                    problems.push(format!("{} ({}): **bold** marks changed", e.key, lang.code()));
                }
            }
        }
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}
