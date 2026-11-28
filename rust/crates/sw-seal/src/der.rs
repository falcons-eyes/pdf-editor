//! Minimal ASN.1 plumbing (port of `desktop/src/der.js`): a bounds-checked DER/BER reader that keeps
//! byte offsets (CMS verification needs the exact bytes of signedAttrs, certificates, names) and a
//! DER writer.

use std::fmt;

const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone)]
pub struct Asn1Error(pub String);
impl fmt::Display for Asn1Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "asn1: {}", self.0)
    }
}
impl std::error::Error for Asn1Error {}
pub type R<T> = std::result::Result<T, Asn1Error>;
fn fail<T>(m: &str) -> R<T> {
    Err(Asn1Error(m.to_string()))
}

/// One TLV inside `buf`.
#[derive(Clone, Copy)]
pub struct Node<'a> {
    pub buf: &'a [u8],
    pub cls: u8,
    pub constructed: bool,
    pub tag: u32,
    pub start: usize,
    pub value_start: usize,
    pub value_end: usize,
    pub end: usize,
    pub depth: usize,
}

impl fmt::Debug for Node<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Node(cls {} tag {} {}..{})", self.cls, self.tag, self.start, self.end)
    }
}

/// Reads one TLV at `off`. Supports BER indefinite lengths (end-of-contents scanned).
pub fn read_at(buf: &[u8], off: usize, end: usize, depth: usize) -> R<Node<'_>> {
    if depth > MAX_DEPTH {
        return fail("nested too deeply");
    }
    if off + 2 > end {
        return fail("truncated header");
    }
    let start = off;
    let mut off = off;
    let mut b = buf[off];
    off += 1;
    let cls = b >> 6;
    let constructed = b & 0x20 != 0;
    let mut tag = (b & 0x1f) as u32;
    if tag == 0x1f {
        tag = 0;
        let mut n = 0;
        loop {
            if off >= end || n > 3 {
                return fail("bad tag");
            }
            b = buf[off];
            off += 1;
            tag = tag * 128 + (b & 0x7f) as u32;
            if b & 0x80 == 0 {
                break;
            }
            n += 1;
        }
    }
    if off >= end {
        return fail("truncated length");
    }
    let mut len = buf[off] as usize;
    off += 1;
    let (value_end, tlv_end);
    if len == 0x80 {
        if !constructed {
            return fail("indefinite length on a primitive");
        }
        let mut p = off;
        loop {
            if p + 2 > end {
                return fail("missing end-of-contents");
            }
            if buf[p] == 0 && buf[p + 1] == 0 {
                value_end = p;
                tlv_end = p + 2;
                break;
            }
            p = read_at(buf, p, end, depth + 1)?.end;
        }
    } else {
        if len & 0x80 != 0 {
            let n = len & 0x7f;
            if n > 4 || off + n > end {
                return fail("bad length");
            }
            len = 0;
            for _ in 0..n {
                len = len * 256 + buf[off] as usize;
                off += 1;
            }
        }
        value_end = off + len;
        if value_end > end {
            return fail("value runs past the end");
        }
        tlv_end = value_end;
    }
    Ok(Node { buf, cls, constructed, tag, start, value_start: off, value_end, end: tlv_end, depth })
}

pub fn read(buf: &[u8]) -> R<Node<'_>> {
    read_at(buf, 0, buf.len(), 0)
}

impl<'a> Node<'a> {
    pub fn children(&self) -> R<Vec<Node<'a>>> {
        if !self.constructed {
            return fail("not constructed");
        }
        let mut out = Vec::new();
        let mut p = self.value_start;
        while p < self.value_end {
            let c = read_at(self.buf, p, self.value_end, self.depth + 1)?;
            p = c.end;
            out.push(c);
        }
        Ok(out)
    }
    pub fn raw(&self) -> &'a [u8] {
        &self.buf[self.start..self.end]
    }
    pub fn value(&self) -> &'a [u8] {
        &self.buf[self.value_start..self.value_end]
    }
    pub fn is(&self, tag: u32, cls: u8) -> bool {
        self.tag == tag && self.cls == cls
    }
    pub fn is_univ(&self, tag: u32) -> bool {
        self.is(tag, 0)
    }
    pub fn is_ctx(&self, tag: u32) -> bool {
        self.is(tag, 2)
    }
    pub fn expect(&self, tag: u32, what: &str) -> R<&Self> {
        if self.is_univ(tag) {
            Ok(self)
        } else {
            fail(&format!("expected {what}"))
        }
    }
    /// OCTET STRING contents, joining BER constructed chunks
    pub fn octets(&self) -> R<Vec<u8>> {
        if !self.constructed {
            return Ok(self.value().to_vec());
        }
        let mut out = Vec::new();
        for c in self.children()? {
            out.extend(c.octets()?);
        }
        Ok(out)
    }
    pub fn oid(&self) -> R<String> {
        self.expect(6, "OID")?;
        oid_string(self.value())
    }
    /// UTCTime / GeneralizedTime -> ms since the epoch
    pub fn time(&self) -> Option<i64> {
        crate::time::asn1_time(self.tag, self.value())
    }
    /// Directory string (UTF8, Printable, IA5, T61, BMP, Universal)
    pub fn text(&self) -> String {
        let v = self.value();
        match self.tag {
            12 => String::from_utf8_lossy(v).into_owned(),
            30 => {
                if !v.len().is_multiple_of(2) {
                    return String::new();
                }
                let u: Vec<u16> = v.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                String::from_utf16_lossy(&u)
            }
            28 => v
                .chunks(4)
                .filter(|c| c.len() == 4)
                .filter_map(|c| char::from_u32(u32::from_be_bytes([c[0], c[1], c[2], c[3]])))
                .collect(),
            _ => v.iter().map(|&b| b as char).collect(),
        }
    }
    /// Unsigned value of a small INTEGER
    pub fn uint(&self) -> Option<u64> {
        let v = self.value();
        if v.is_empty() || v.len() > 8 {
            return None;
        }
        Some(v.iter().fold(0u64, |a, &b| (a << 8) | b as u64))
    }
}

pub fn oid_string(v: &[u8]) -> R<String> {
    if v.is_empty() {
        return fail("empty OID");
    }
    let mut parts: Vec<u64> = Vec::new();
    let mut acc: u64 = 0;
    for &b in v {
        acc = acc.checked_mul(128).ok_or_else(|| Asn1Error("OID arc too big".into()))? + (b & 0x7f) as u64;
        if b & 0x80 == 0 {
            if parts.is_empty() {
                let first = if acc < 80 { acc / 40 } else { 2 };
                parts.push(first);
                parts.push(acc - first * 40);
            } else {
                parts.push(acc);
            }
            acc = 0;
        }
    }
    Ok(parts.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("."))
}

/* ---------------- writer ---------------- */
pub fn enc_len(n: usize) -> Vec<u8> {
    if n < 0x80 {
        return vec![n as u8];
    }
    let mut bytes = Vec::new();
    let mut n = n;
    while n > 0 {
        bytes.insert(0, (n & 0xff) as u8);
        n >>= 8;
    }
    let mut out = vec![0x80 | bytes.len() as u8];
    out.extend(bytes);
    out
}
pub fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(enc_len(body.len()));
    out.extend_from_slice(body);
    out
}
fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}
pub fn seq(parts: &[&[u8]]) -> Vec<u8> {
    tlv(0x30, &cat(parts))
}
/// DER SET OF: elements sorted by their encodings
pub fn set(parts: &[&[u8]]) -> Vec<u8> {
    let mut v: Vec<&[u8]> = parts.to_vec();
    v.sort();
    tlv(0x31, &cat(&v))
}
pub fn oid(s: &str) -> Vec<u8> {
    let p: Vec<u64> = s.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let mut out = Vec::new();
    let mut push = |v: u64| {
        let mut b = vec![(v & 0x7f) as u8];
        let mut v = v >> 7;
        while v > 0 {
            b.insert(0, 0x80 | (v & 0x7f) as u8);
            v >>= 7;
        }
        out.extend(b);
    };
    push(p[0] * 40 + p[1]);
    for &v in &p[2..] {
        push(v);
    }
    tlv(0x06, &out)
}
pub fn int(v: u64) -> Vec<u8> {
    let mut b = Vec::new();
    let mut v = v;
    loop {
        b.insert(0, (v & 0xff) as u8);
        v >>= 8;
        if v == 0 {
            break;
        }
    }
    if b[0] & 0x80 != 0 {
        b.insert(0, 0);
    }
    tlv(0x02, &b)
}
/// INTEGER from unsigned big-endian bytes
pub fn int_bytes(v: &[u8]) -> Vec<u8> {
    let mut i = 0;
    while i + 1 < v.len() && v[i] == 0 {
        i += 1;
    }
    let mut b = v[i..].to_vec();
    if b.is_empty() {
        b.push(0);
    }
    if b[0] & 0x80 != 0 {
        b.insert(0, 0);
    }
    tlv(0x02, &b)
}
pub fn octet(b: &[u8]) -> Vec<u8> {
    tlv(0x04, b)
}
pub fn nul() -> Vec<u8> {
    vec![0x05, 0x00]
}
/// context-specific [n]; constructed (EXPLICIT, or IMPLICIT of a constructed type)
pub fn ctx(n: u8, parts: &[&[u8]]) -> Vec<u8> {
    tlv(0xa0 | n, &cat(parts))
}
pub fn bool_true() -> Vec<u8> {
    vec![0x01, 0x01, 0xff]
}
pub fn utf8(s: &str) -> Vec<u8> {
    tlv(0x0c, s.as_bytes())
}
pub fn ia5(s: &str) -> Vec<u8> {
    tlv(0x16, s.as_bytes())
}
pub fn bmp(s: &str) -> Vec<u8> {
    let b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
    tlv(0x1e, &b)
}
pub fn bit_string(b: &[u8]) -> Vec<u8> {
    let mut v = vec![0u8];
    v.extend_from_slice(b);
    tlv(0x03, &v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oid_round_trip() {
        let o = oid("1.2.840.113549.1.9.16.2.47");
        let n = read(&o).unwrap();
        assert_eq!(n.oid().unwrap(), "1.2.840.113549.1.9.16.2.47");
    }
    #[test]
    fn ber_indefinite() {
        // SEQUENCE (indefinite) { OCTET STRING (constructed, indefinite) { 04 01 aa, 04 01 bb } }
        let b = [0x30, 0x80, 0x24, 0x80, 0x04, 0x01, 0xaa, 0x04, 0x01, 0xbb, 0, 0, 0, 0];
        let n = read(&b).unwrap();
        assert_eq!(n.end, b.len());
        let c = n.children().unwrap();
        assert_eq!(c[0].octets().unwrap(), vec![0xaa, 0xbb]);
    }
    #[test]
    fn int_enc() {
        assert_eq!(int(0), vec![2, 1, 0]);
        assert_eq!(int(128), vec![2, 2, 0, 128]);
        assert_eq!(int(10000), vec![2, 2, 0x27, 0x10]);
    }
}
