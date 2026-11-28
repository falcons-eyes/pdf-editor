//! Tolerant reader for single PDF objects at byte offsets, for signature verification (port of
//! `desktop/src/pdfobj.js`). It works on the raw file (no xref, no streams), so it sees exactly the
//! bytes a signature covers, and records the offsets of every value (a signature's /Contents must sit
//! exactly in its ByteRange gap).

use std::cell::RefCell;
use std::collections::HashMap;

pub fn is_ws(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
pub fn is_delim(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone)]
pub struct PdfSyntaxError(pub String);
type R<T> = std::result::Result<T, PdfSyntaxError>;
fn fail<T>(m: impl Into<String>) -> R<T> {
    Err(PdfSyntaxError(m.into()))
}

#[derive(Debug, Clone)]
pub enum V {
    Dict(Vec<(String, Node, usize)>), // (key, value, offset of the key)
    Arr(Vec<Node>),
    Name(String),
    Str { bytes: Vec<u8>, hex: bool },
    Num(f64),
    Ref(u32, u32),
    Bool(bool),
    Null,
    Kw(String),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub v: V,
    pub start: usize,
    pub end: usize,
}

impl Node {
    /// dictionary entry (the last one when a key repeats)
    pub fn get(&self, k: &str) -> Option<&Node> {
        match &self.v {
            V::Dict(e) => e.iter().rev().find(|(kk, ..)| kk == k).map(|(_, v, _)| v),
            _ => None,
        }
    }
    pub fn key_at(&self, k: &str) -> Option<usize> {
        match &self.v {
            V::Dict(e) => e.iter().rev().find(|(kk, ..)| kk == k).map(|(.., o)| *o),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&str> {
        match &self.v {
            V::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match &self.v {
            V::Num(n) => Some(*n),
            _ => None,
        }
    }
    pub fn str_bytes(&self) -> Option<&[u8]> {
        match &self.v {
            V::Str { bytes, .. } => Some(bytes),
            _ => None,
        }
    }
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from >= hay.len() {
        return None;
    }
    memchr::memmem::find(&hay[from..], needle).map(|p| p + from)
}

/// last occurrence of `needle` starting before `before`
pub fn rfind(hay: &[u8], needle: &[u8], before: usize) -> Option<usize> {
    let n = needle.len();
    if n == 0 || hay.len() < n || before == 0 {
        return None;
    }
    // a match may start at before - 1 and run n bytes past it
    memchr::memmem::rfind(&hay[..hay.len().min(before - 1 + n)], needle)
}

pub fn find_all<'a>(hay: &'a [u8], needle: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let mut pos = 0;
    std::iter::from_fn(move || {
        let p = find(hay, needle, pos)?;
        pos = p + 1;
        Some(p)
    })
}

pub struct Parser<'a> {
    pub buf: &'a [u8],
    pub pos: usize,
    pub end: usize,
}

impl<'a> Parser<'a> {
    pub fn new(buf: &'a [u8], pos: usize) -> Self {
        Parser { buf, pos, end: buf.len() }
    }

    pub fn skip(&mut self) {
        while self.pos < self.end {
            let c = self.buf[self.pos];
            if is_ws(c) {
                self.pos += 1;
            } else if c == b'%' {
                while self.pos < self.end && self.buf[self.pos] != 10 && self.buf[self.pos] != 13 {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    pub fn regular(&mut self) -> &'a [u8] {
        let s = self.pos;
        while self.pos < self.end && !is_ws(self.buf[self.pos]) && !is_delim(self.buf[self.pos]) {
            self.pos += 1;
        }
        &self.buf[s..self.pos]
    }

    pub fn value(&mut self, depth: usize) -> R<Node> {
        if depth > MAX_DEPTH {
            return fail("nested too deeply");
        }
        self.skip();
        if self.pos >= self.end {
            return fail("unexpected end");
        }
        let start = self.pos;
        let c = self.buf[start];
        let next = self.buf.get(start + 1).copied();
        if c == b'<' && next == Some(b'<') {
            return self.dict(depth);
        }
        if c == b'<' {
            return self.hex();
        }
        if c == b'(' {
            return self.literal();
        }
        if c == b'[' {
            return self.array(depth);
        }
        if c == b'/' {
            return Ok(self.name());
        }
        if c.is_ascii_digit() || c == b'+' || c == b'-' || c == b'.' {
            return self.number_or_ref();
        }
        let kw = self.regular();
        if kw.is_empty() {
            return fail(format!("unexpected byte 0x{c:x} at {start}"));
        }
        let end = self.pos;
        Ok(match kw {
            b"true" => Node { v: V::Bool(true), start, end },
            b"false" => Node { v: V::Bool(false), start, end },
            b"null" => Node { v: V::Null, start, end },
            _ => Node { v: V::Kw(String::from_utf8_lossy(kw).into_owned()), start, end },
        })
    }

    fn dict(&mut self, depth: usize) -> R<Node> {
        let start = self.pos;
        self.pos += 2;
        let mut e = Vec::new();
        loop {
            self.skip();
            if self.pos + 1 >= self.end {
                return fail("unterminated dictionary");
            }
            if self.buf[self.pos] == b'>' && self.buf[self.pos + 1] == b'>' {
                self.pos += 2;
                break;
            }
            let k = self.value(depth + 1)?;
            let V::Name(kn) = k.v else { return fail(format!("dictionary key is not a name at {}", k.start)) };
            let val = self.value(depth + 1)?;
            if let V::Kw(w) = &val.v {
                return fail(format!("unexpected keyword {w} at {}", val.start));
            }
            e.push((kn, val, k.start));
        }
        Ok(Node { v: V::Dict(e), start, end: self.pos })
    }

    fn array(&mut self, depth: usize) -> R<Node> {
        let start = self.pos;
        self.pos += 1;
        let mut v = Vec::new();
        loop {
            self.skip();
            if self.pos >= self.end {
                return fail("unterminated array");
            }
            if self.buf[self.pos] == b']' {
                self.pos += 1;
                break;
            }
            let item = self.value(depth + 1)?;
            if let V::Kw(w) = &item.v {
                return fail(format!("unexpected keyword {w} at {}", item.start));
            }
            v.push(item);
        }
        Ok(Node { v: V::Arr(v), start, end: self.pos })
    }

    fn number_or_ref(&mut self) -> R<Node> {
        let start = self.pos;
        let s = self.regular();
        if !is_number(s) {
            return fail(format!("bad number {} at {start}", String::from_utf8_lossy(&s[..s.len().min(20)])));
        }
        if s.iter().all(u8::is_ascii_digit) {
            let save = self.pos;
            self.skip();
            let g = self.regular();
            if !g.is_empty() && g.iter().all(u8::is_ascii_digit) {
                self.skip();
                let n = self.buf.get(self.pos + 1).copied();
                if self.buf.get(self.pos) == Some(&b'R') && (self.pos + 1 >= self.end || n.map(|n| is_ws(n) || is_delim(n)).unwrap_or(true)) {
                    self.pos += 1;
                    let num = std::str::from_utf8(s).unwrap().parse().unwrap_or(u32::MAX);
                    let gen = std::str::from_utf8(g).unwrap().parse().unwrap_or(u32::MAX);
                    return Ok(Node { v: V::Ref(num, gen), start, end: self.pos });
                }
            }
            self.pos = save;
        }
        let t = std::str::from_utf8(s).unwrap();
        let t = t.strip_suffix('.').unwrap_or(t);
        Ok(Node { v: V::Num(t.parse().unwrap_or(f64::NAN)), start, end: self.pos })
    }

    fn name(&mut self) -> Node {
        let start = self.pos;
        self.pos += 1;
        let s = self.regular();
        let mut out = Vec::with_capacity(s.len());
        let mut i = 0;
        while i < s.len() {
            if s[i] == b'#' && i + 2 < s.len() && s[i + 1].is_ascii_hexdigit() && s[i + 2].is_ascii_hexdigit() {
                out.push(u8::from_str_radix(std::str::from_utf8(&s[i + 1..i + 3]).unwrap(), 16).unwrap());
                i += 3;
            } else {
                out.push(s[i]);
                i += 1;
            }
        }
        Node { v: V::Name(String::from_utf8_lossy(&out).into_owned()), start, end: self.pos }
    }

    fn hex(&mut self) -> R<Node> {
        let start = self.pos;
        self.pos += 1;
        let Some(close) = find(self.buf, b">", self.pos).filter(|&c| c < self.end) else { return fail("unterminated hex string") };
        let mut h: Vec<u8> = self.buf[self.pos..close].iter().copied().filter(|&c| !matches!(c, 0 | 9 | 10 | 12 | 13 | 32)).collect();
        if !h.iter().all(u8::is_ascii_hexdigit) {
            return fail(format!("bad hex string at {start}"));
        }
        if h.len() % 2 == 1 {
            h.push(b'0');
        }
        let bytes = h.chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect();
        self.pos = close + 1;
        Ok(Node { v: V::Str { bytes, hex: true }, start, end: self.pos })
    }

    fn literal(&mut self) -> R<Node> {
        let start = self.pos;
        self.pos += 1;
        let b = self.buf;
        let mut out = Vec::new();
        let mut depth = 1;
        while self.pos < self.end {
            let mut c = b[self.pos];
            self.pos += 1;
            if c == b'\\' {
                if self.pos >= self.end {
                    break;
                }
                c = b[self.pos];
                self.pos += 1;
                let esc = match c {
                    b'n' => Some(10),
                    b'r' => Some(13),
                    b't' => Some(9),
                    b'b' => Some(8),
                    b'f' => Some(12),
                    b'(' | b')' | b'\\' => Some(c),
                    _ => None,
                };
                if let Some(e) = esc {
                    out.push(e);
                } else if (b'0'..=b'7').contains(&c) {
                    let mut v = (c - b'0') as u32;
                    for _ in 0..2 {
                        if self.pos < self.end && (b'0'..=b'7').contains(&b[self.pos]) {
                            v = v * 8 + (b[self.pos] - b'0') as u32;
                            self.pos += 1;
                        }
                    }
                    out.push((v & 0xff) as u8);
                } else if c == 13 {
                    if self.pos < self.end && b[self.pos] == 10 {
                        self.pos += 1;
                    }
                } else if c != 10 {
                    out.push(c);
                }
                continue;
            }
            if c == b'(' {
                depth += 1;
            } else if c == b')' {
                depth -= 1;
                if depth == 0 {
                    return Ok(Node { v: V::Str { bytes: out, hex: false }, start, end: self.pos });
                }
            }
            out.push(c);
        }
        fail("unterminated string")
    }
}

fn is_number(s: &[u8]) -> bool {
    let s = s.strip_prefix(b"+").or_else(|| s.strip_prefix(b"-")).unwrap_or(s);
    if s.is_empty() {
        return false;
    }
    if s[0] == b'.' {
        return s.len() > 1 && s[1..].iter().all(u8::is_ascii_digit);
    }
    let i = s.iter().position(|c| !c.is_ascii_digit()).unwrap_or(s.len());
    if i == 0 {
        return false;
    }
    if i == s.len() {
        return true;
    }
    s[i] == b'.' && s[i + 1..].iter().all(u8::is_ascii_digit)
}

pub struct Indirect {
    pub n: u32,
    pub g: u32,
    pub start: usize,
    pub value: Node,
}

/// Parses "N G obj <value>" at pos.
pub fn parse_indirect_at(buf: &[u8], pos: usize) -> R<Indirect> {
    let mut p = Parser::new(buf, pos);
    let n = p.regular();
    p.skip();
    let g = p.regular();
    p.skip();
    let kw = p.regular();
    let digits = |s: &[u8]| !s.is_empty() && s.iter().all(u8::is_ascii_digit);
    if !digits(n) || !digits(g) || kw != b"obj" {
        return fail(format!("no object header at {pos}"));
    }
    let n = std::str::from_utf8(n).unwrap().parse().unwrap_or(u32::MAX);
    let g = std::str::from_utf8(g).unwrap().parse().unwrap_or(u32::MAX);
    Ok(Indirect { n, g, start: pos, value: p.value(0)? })
}

/// Offsets of "N G obj" headers before pos, nearest first.
pub fn object_starts_before(buf: &[u8], pos: usize) -> impl Iterator<Item = usize> + '_ {
    let max_back = 8usize << 20;
    let limit = pos.saturating_sub(max_back);
    let mut i = pos;
    std::iter::from_fn(move || loop {
        if i <= limit {
            return None;
        }
        let at = rfind(buf, b"obj", i)?;
        // JS: lastIndexOf("obj", i - 1) finds a match starting at or before i - 1
        i = at;
        if at < limit {
            return None;
        }
        if at >= 3 && &buf[at - 3..at] == b"end" {
            continue;
        }
        let mut j = at as isize - 1;
        while j >= 0 && is_ws(buf[j as usize]) {
            j -= 1;
        }
        let g_end = j;
        while j >= 0 && buf[j as usize].is_ascii_digit() {
            j -= 1;
        }
        if j == g_end || j < 0 || !is_ws(buf[j as usize]) {
            continue;
        }
        while j >= 0 && is_ws(buf[j as usize]) {
            j -= 1;
        }
        let n_end = j;
        while j >= 0 && buf[j as usize].is_ascii_digit() {
            j -= 1;
        }
        if j == n_end {
            continue;
        }
        if j >= 0 && !is_ws(buf[j as usize]) && !is_delim(buf[j as usize]) {
            continue;
        }
        return Some((j + 1) as usize);
    })
}

/// Resolves indirect objects by searching the raw file (latest definition wins).
pub struct Resolver<'a> {
    buf: &'a [u8],
    cache: RefCell<HashMap<(u32, u32), Option<Node>>>,
}

impl<'a> Resolver<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Resolver { buf, cache: RefCell::new(HashMap::new()) }
    }

    pub fn resolve(&self, node: Option<&Node>) -> Option<Node> {
        self.resolve_depth(node?, 0)
    }

    fn resolve_depth(&self, node: &Node, depth: usize) -> Option<Node> {
        let V::Ref(n, g) = node.v else { return Some(node.clone()) };
        if depth > 8 {
            return None;
        }
        if let Some(c) = self.cache.borrow().get(&(n, g)) {
            return c.clone();
        }
        let needle = format!("{n} {g} obj");
        let mut found = None;
        let mut i = self.buf.len();
        while i > 0 {
            let Some(at) = rfind(self.buf, needle.as_bytes(), i) else { break };
            i = at;
            if at > 0 && !is_ws(self.buf[at - 1]) && !is_delim(self.buf[at - 1]) {
                continue;
            }
            found = parse_indirect_at(self.buf, at).ok().map(|o| o.value);
            break;
        }
        self.cache.borrow_mut().insert((n, g), found.clone());
        match &found {
            Some(f) if matches!(f.v, V::Ref(..)) => self.resolve_depth(f, depth + 1),
            _ => found,
        }
    }
}

/// Text string bytes -> String (UTF-16BE / UTF-8 with BOM, else PDFDocEncoding ~ Latin-1)
pub fn text_of(node: Option<&Node>) -> Option<String> {
    let b = node?.str_bytes()?;
    Some(text_bytes(b))
}

pub fn text_bytes(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xfe && b[1] == 0xff {
        let n = (b.len() - 2) & !1;
        let u: Vec<u16> = b[2..2 + n].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    if b.starts_with(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(&b[3..]).into_owned();
    }
    b.iter().map(|&c| c as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_and_rfind_match_a_plain_scan() {
        let hay = b"obj 1 0 obj endobj /ByteRange obj/ByteRangeX ob objobj";
        for needle in [&b"obj"[..], b"/ByteRange", b"o", b"objobj", b"zz", b"ob"] {
            for at in 0..=hay.len() + 2 {
                let fwd = (at..hay.len()).find(|&i| hay[i..].starts_with(needle));
                assert_eq!(find(hay, needle, at), fwd, "find {needle:?} from {at}");
                let back = (0..at.min(hay.len())).rev().find(|&i| hay[i..].starts_with(needle));
                assert_eq!(rfind(hay, needle, at), back, "rfind {needle:?} before {at}");
            }
        }
        assert_eq!(find_all(hay, b"obj").count(), 6);
    }
    #[test]
    fn parse_dict() {
        let b = b"12 0 obj\n<< /Type /Sig /ByteRange [0 10 20 30] /Contents <00ff> /M (D:2026\\)) /Ref 3 0 R /N#20x 1.5 >>\nendobj";
        let o = parse_indirect_at(b, 0).unwrap();
        assert_eq!(o.n, 12);
        let d = &o.value;
        assert_eq!(d.get("Type").unwrap().name(), Some("Sig"));
        assert_eq!(d.get("Contents").unwrap().str_bytes(), Some(&[0u8, 0xff][..]));
        assert_eq!(d.get("M").unwrap().str_bytes(), Some(&b"D:2026)"[..]));
        assert!(matches!(d.get("Ref").unwrap().v, V::Ref(3, 0)));
        assert_eq!(d.get("N x").unwrap().num(), Some(1.5));
        let br = d.key_at("ByteRange").unwrap();
        assert_eq!(&b[br..br + 10], b"/ByteRange");
        let starts: Vec<usize> = object_starts_before(b, br).collect();
        assert_eq!(starts, vec![0]);
        let r = Resolver::new(b);
        let n = r.resolve(Some(&Node { v: V::Ref(12, 0), start: 0, end: 0 })).unwrap();
        assert!(n.get("Type").is_some());
    }
}
