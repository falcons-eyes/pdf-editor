//! Small helpers over lopdf.
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::io::Write;

pub(crate) fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    let mut cur = o;
    for _ in 0..32 {
        match cur {
            Object::Reference(id) => match doc.get_object(*id) {
                Ok(next) => cur = next,
                Err(_) => return &Object::Null,
            },
            _ => return cur,
        }
    }
    &Object::Null
}

pub(crate) fn num(o: &Object) -> Option<f64> {
    match o {
        Object::Integer(i) => Some(*i as f64),
        Object::Real(r) => Some(*r as f64),
        _ => None,
    }
}

/// A page attribute, looked up through `/Parent` like pdf.js `_getInheritableProperty` and pdf-lib
/// `getInheritableAttribute`.
pub(crate) fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut id = page;
    for _ in 0..64 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(v) = d.get(key) {
            return Some(deref(doc, v).clone());
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

pub(crate) fn rect(o: &Object) -> Option<[f64; 4]> {
    let a = o.as_array().ok()?;
    if a.len() != 4 {
        return None;
    }
    let mut r = [0.0; 4];
    for (k, v) in a.iter().enumerate() {
        r[k] = num(v)?;
    }
    Some(r)
}

pub(crate) fn info_dict(doc: &Document) -> Option<&Dictionary> {
    let o = doc.trailer.get(b"Info").ok()?;
    deref(doc, o).as_dict().ok()
}

/// A PDF text string (PDFDocEncoding, UTF-16BE with BOM, or UTF-8 with BOM) as Rust text.
pub(crate) fn decode_text_string(o: &Object) -> Option<String> {
    let b = match o {
        Object::String(b, _) => b,
        _ => return None,
    };
    if b.len() >= 2 && b[0] == 0xFE && b[1] == 0xFF {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return Some(String::from_utf16_lossy(&u));
    }
    if b.len() >= 3 && b[..3] == [0xEF, 0xBB, 0xBF] {
        return Some(String::from_utf8_lossy(&b[3..]).into_owned());
    }
    Some(b.iter().map(|&c| c as char).collect())
}

/// A number for a content stream: up to 6 decimals, trailing zeros dropped.
pub(crate) fn fmt(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = (v * 1e6).round() / 1e6;
    if r == r.trunc() && r.abs() < 1e15 {
        return format!("{}", r as i64);
    }
    let s = format!("{:.6}", r);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.to_string() }
}

pub(crate) fn flate(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
    e.write_all(data).expect("in-memory write");
    e.finish().expect("in-memory write")
}

/// A Flate-compressed stream (pdf-lib encodes content streams and image data with FlateDecode).
pub(crate) fn flate_stream(mut dict: Dictionary, data: &[u8]) -> Stream {
    dict.set("Filter", Object::Name(b"FlateDecode".to_vec()));
    let mut s = Stream::new(dict, flate(data));
    s.allows_compression = false;
    s
}

pub(crate) fn name(s: &str) -> Object {
    Object::Name(s.as_bytes().to_vec())
}

/// Resolves `/Resources` (inherited) of a page into a direct dictionary on the page, and a sub-dictionary of it
/// (`/XObject`, `/ExtGState`, `/Font`) into a direct dictionary, so additions never touch a shared dictionary.
pub(crate) fn page_resources_mut<'a>(doc: &'a mut Document, page: ObjectId) -> &'a mut Dictionary {
    let res = inherited(doc, page, b"Resources").and_then(|o| o.as_dict().ok().cloned()).unwrap_or_default();
    let mut res = res;
    for key in [&b"XObject"[..], b"ExtGState", b"Font"] {
        if let Ok(v) = res.get(key) {
            let d = deref(doc, v).as_dict().ok().cloned().unwrap_or_default();
            res.set(key.to_vec(), Object::Dictionary(d));
        }
    }
    let pd = doc.get_dictionary_mut(page).expect("page dictionary");
    pd.set("Resources", Object::Dictionary(res));
    pd.get_mut(b"Resources").unwrap().as_dict_mut().unwrap()
}

/// Adds `value` under a fresh name starting with `prefix` in the page's resource category `cat`; returns the name.
pub(crate) fn add_resource(doc: &mut Document, page: ObjectId, cat: &str, prefix: &str, value: Object) -> String {
    let res = page_resources_mut(doc, page);
    if !res.has(cat.as_bytes()) {
        res.set(cat, Object::Dictionary(Dictionary::new()));
    }
    let sub = res.get_mut(cat.as_bytes()).unwrap().as_dict_mut().unwrap();
    let mut n = 1usize;
    loop {
        let k = format!("{prefix}{n}");
        if !sub.has(k.as_bytes()) {
            sub.set(k.clone(), value);
            return k;
        }
        n += 1;
    }
}

/// pdf-lib `normalize()` + `wrapContentStreams(q, Q)`: the page's own drawing goes inside q … Q so a transform it
/// leaves behind can't move what is added after it. `q_id`/`qq_id` are shared one-operator streams.
pub(crate) fn wrap_contents(doc: &mut Document, page: ObjectId, q_id: ObjectId, qq_id: ObjectId) {
    let mut list: Vec<Object> = match doc.get_dictionary(page).ok().and_then(|d| d.get(b"Contents").ok()).cloned() {
        Some(Object::Reference(id)) => match doc.get_object(id) {
            Ok(Object::Array(a)) => a.clone(),
            _ => vec![Object::Reference(id)],
        },
        Some(Object::Array(a)) => a,
        _ => vec![],
    };
    list.insert(0, Object::Reference(q_id));
    list.push(Object::Reference(qq_id));
    doc.get_dictionary_mut(page).unwrap().set("Contents", Object::Array(list));
}

/// Appends a content stream (an object of its own) to the page's `/Contents` array.
pub(crate) fn append_content(doc: &mut Document, page: ObjectId, ops: &[u8]) {
    let sid = doc.add_object(flate_stream(Dictionary::new(), ops));
    let pd = doc.get_dictionary_mut(page).unwrap();
    let mut list = match pd.get(b"Contents").ok().cloned() {
        Some(Object::Array(a)) => a,
        Some(o @ Object::Reference(_)) => vec![o],
        _ => vec![],
    };
    list.push(Object::Reference(sid));
    pd.set("Contents", Object::Array(list));
}

/// The two shared one-operator streams `q` and `Q` (pdf-lib `getPushGraphicsStateContentStream`).
pub(crate) fn q_streams(doc: &mut Document) -> (ObjectId, ObjectId) {
    let q = doc.add_object(flate_stream(Dictionary::new(), b"q\n"));
    let qq = doc.add_object(flate_stream(Dictionary::new(), b"Q\n"));
    (q, qq)
}

/// Replaces every reference to one of `ids` with null, everywhere (trailer included).
pub(crate) fn null_refs(doc: &mut Document, ids: &std::collections::HashSet<ObjectId>) {
    fn walk(o: &mut Object, ids: &std::collections::HashSet<ObjectId>) {
        match o {
            Object::Reference(id) if ids.contains(id) => *o = Object::Null,
            Object::Array(a) => a.iter_mut().for_each(|x| walk(x, ids)),
            Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| walk(v, ids)),
            Object::Stream(s) => s.dict.iter_mut().for_each(|(_, v)| walk(v, ids)),
            _ => {}
        }
    }
    for o in doc.objects.values_mut() {
        walk(o, ids);
    }
    let mut t = std::mem::take(&mut doc.trailer);
    t.iter_mut().for_each(|(_, v)| walk(v, ids));
    doc.trailer = t;
}

/// Saves like pdf-lib `save({ useObjectStreams: true })`: object streams and a cross-reference stream.
pub(crate) fn save_modern(doc: &mut Document) -> crate::Result<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_modern(&mut out)?;
    Ok(out)
}

/// Saves with a classic cross-reference table and no object streams (what the sealing step needs).
pub(crate) fn save_classic(doc: &mut Document) -> crate::Result<Vec<u8>> {
    let mut out = Vec::new();
    doc.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceTable;
    doc.save_to(&mut out)?;
    Ok(out)
}
