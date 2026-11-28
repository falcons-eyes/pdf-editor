//! The PDF side of sealing, ported from `stripSignatures` and `addSealPlaceholder` in `desktop/src/pdfsig.js` and
//! the byte-range step of @signpdf. sw-seal makes the CMS (CAdES, PAdES B-B); this module makes the file it goes
//! into:
//!
//! 1. [`prepare_for_signature`] loads the PDF, drops earlier signatures (a rewrite breaks them, and a
//!    certification must come first), adds the signature dictionary with a zero-filled `/Contents` of
//!    `contents_len` bytes and a `/ByteRange` placeholder, an invisible widget on page 1 (`/F 132`, empty
//!    appearance), `/AcroForm /SigFlags 3`, catalog `/Perms /DocMDP` and the ESIC developer extension (header at
//!    least 1.7), and writes the whole file with a classic cross-reference table and no object streams. It fills
//!    `/ByteRange` in place and returns where `/Contents` is.
//! 2. sw-seal hashes [`Prepared::covered`] and builds the CMS.
//! 3. [`Prepared::fill`] writes the CMS (hex, zero-padded) into the placeholder.
use crate::util::{self, name};
use crate::{Error, Result};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::collections::HashSet;

/// What goes in the signature dictionary.
#[derive(Debug, Clone)]
pub struct SealPlaceholder {
    /// bytes reserved for the CMS (the hex string is twice as long); pdfsig.js uses a probe CMS's length + 512
    pub contents_len: usize,
    /// `/M`, a PDF date such as `D:20261128093000Z` (pdf-lib `PDFString.fromDate`)
    pub signing_time: String,
    pub name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact_info: Option<String>,
    pub app_name: String,
    pub app_version: Option<String>,
}

impl Default for SealPlaceholder {
    fn default() -> Self {
        SealPlaceholder {
            contents_len: 16384,
            signing_time: "D:19700101000000Z".into(),
            name: None,
            reason: None,
            location: None,
            contact_info: None,
            app_name: "Sealworks".into(),
            app_version: None,
        }
    }
}

/// A file ready for its CMS.
#[derive(Debug, Clone)]
pub struct Prepared {
    pub bytes: Vec<u8>,
    /// `[0, a, b, c]`: the file minus the `/Contents` hex string (its `<` … `>` included)
    pub byte_range: [usize; 4],
    /// offset of the `<` that opens `/Contents`
    pub contents_offset: usize,
    /// hex digits between `<` and `>` (= 2 × `contents_len`)
    pub contents_hex_len: usize,
    /// the signature dictionary's object number
    pub sig_obj: ObjectId,
}

impl Prepared {
    /// The bytes the signature covers (the two byte ranges, concatenated).
    pub fn covered(&self) -> Vec<u8> {
        let [a, b, c, d] = self.byte_range;
        let mut v = Vec::with_capacity(b + d);
        v.extend_from_slice(&self.bytes[a..a + b]);
        v.extend_from_slice(&self.bytes[c..c + d]);
        v
    }

    /// Writes the CMS (DER) into `/Contents`, hex, padded with zeros.
    pub fn fill(mut self, cms: &[u8]) -> Result<Vec<u8>> {
        let hex: String = cms.iter().map(|b| format!("{b:02x}")).collect();
        if hex.len() > self.contents_hex_len {
            return Err(Error::Pdf(format!("the CMS ({} bytes) doesn't fit the placeholder ({} bytes)", cms.len(), self.contents_hex_len / 2)));
        }
        let start = self.contents_offset + 1;
        self.bytes[start..start + hex.len()].copy_from_slice(hex.as_bytes());
        Ok(self.bytes)
    }
}

/// pdfsig.js `pdfText`: a literal string for plain ASCII, else UTF-16BE hex.
fn pdf_text(s: &str) -> Object {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || " .,:;_@+-".contains(c)) {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut b = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            b.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(b, StringFormat::Hexadecimal)
    }
}

fn is_sig_ft(doc: &Document, d: &Dictionary, inherited: Option<bool>) -> bool {
    match d.get(b"FT") {
        Ok(o) => util::deref(doc, o).as_name().map(|n| n == b"Sig").unwrap_or(false),
        Err(_) => inherited.unwrap_or(false),
    }
}

/// `stripSignatures`: removes signature fields (and their widgets and values), stray signature dictionaries and
/// `/Perms`. Returns how many objects were dropped.
pub fn strip_signatures(doc: &mut Document) -> usize {
    if let Ok(cat) = doc.catalog_mut() {
        cat.remove(b"Perms");
    }
    let mut drop: HashSet<ObjectId> = HashSet::new();
    fn mark(doc: &Document, r: &Object, depth: usize, drop: &mut HashSet<ObjectId>) {
        if let Object::Reference(id) = r {
            drop.insert(*id);
        }
        let d = match util::deref(doc, r).as_dict() {
            Ok(d) => d,
            Err(_) => return,
        };
        if let Ok(Object::Reference(v)) = d.get(b"V") {
            drop.insert(*v);
        }
        if depth < 20 {
            if let Ok(k) = d.get(b"Kids") {
                if let Ok(kids) = util::deref(doc, k).as_array() {
                    for kid in kids.clone() {
                        mark(doc, &kid, depth + 1, drop);
                    }
                }
            }
        }
    }
    // walk the field tree; remove signature fields from the arrays that hold them
    fn walk(doc: &mut Document, holder: ArrayAt, inh: Option<bool>, depth: usize, drop: &mut HashSet<ObjectId>) {
        if depth > 20 {
            return;
        }
        let arr = match holder.get(doc) {
            Some(a) => a,
            None => return,
        };
        let mut keep = vec![];
        for entry in arr {
            let d = match util::deref(doc, &entry).as_dict() {
                Ok(d) => d.clone(),
                Err(_) => {
                    keep.push(entry);
                    continue;
                }
            };
            let ft_sig = is_sig_ft(doc, &d, inh);
            if ft_sig {
                mark(doc, &entry, 0, drop);
            } else {
                keep.push(entry.clone());
                let ft = if d.has(b"FT") { Some(ft_sig) } else { inh };
                if let (Object::Reference(id), true) = (&entry, d.has(b"Kids")) {
                    walk(doc, ArrayAt::Kids(*id), ft, depth + 1, drop);
                }
            }
        }
        holder.set(doc, keep);
    }
    walk(doc, ArrayAt::Fields, None, 0, &mut drop);
    for (&id, o) in &doc.objects {
        let d = match o {
            Object::Dictionary(d) => d,
            _ => continue,
        };
        if d.has(b"ByteRange") && d.has(b"Contents") {
            drop.insert(id);
        }
    }
    if !drop.is_empty() {
        let pages: Vec<ObjectId> = doc.get_pages().values().copied().collect();
        for p in pages {
            let annots = doc.get_dictionary(p).ok().and_then(|d| d.get(b"Annots").ok().cloned());
            match annots {
                Some(Object::Array(a)) => {
                    let a: Vec<Object> = a.into_iter().filter(|o| !o.as_reference().map(|r| drop.contains(&r)).unwrap_or(false)).collect();
                    doc.get_dictionary_mut(p).unwrap().set("Annots", Object::Array(a));
                }
                Some(Object::Reference(aid)) => {
                    if let Ok(Object::Array(a)) = doc.get_object_mut(aid) {
                        a.retain(|o| !o.as_reference().map(|r| drop.contains(&r)).unwrap_or(false));
                    }
                }
                _ => {}
            }
        }
        for id in &drop {
            doc.objects.remove(id);
        }
    }
    drop.len()
}

enum ArrayAt {
    Fields,
    Kids(ObjectId),
}

impl ArrayAt {
    fn form_id(doc: &Document) -> Option<Result<ObjectId>> {
        let cat = doc.catalog().ok()?;
        Some(match cat.get(b"AcroForm").ok()? {
            Object::Reference(id) => Ok(*id),
            _ => Err(Error::Pdf("inline".into())),
        })
    }
    fn get(&self, doc: &Document) -> Option<Vec<Object>> {
        match self {
            ArrayAt::Fields => {
                let cat = doc.catalog().ok()?;
                let form = util::deref(doc, cat.get(b"AcroForm").ok()?).as_dict().ok()?;
                Some(util::deref(doc, form.get(b"Fields").ok()?).as_array().ok()?.clone())
            }
            ArrayAt::Kids(id) => {
                let d = doc.get_dictionary(*id).ok()?;
                Some(util::deref(doc, d.get(b"Kids").ok()?).as_array().ok()?.clone())
            }
        }
    }
    fn set(&self, doc: &mut Document, v: Vec<Object>) {
        match self {
            ArrayAt::Fields => match Self::form_id(doc) {
                Some(Ok(id)) => {
                    if let Ok(d) = doc.get_dictionary_mut(id) {
                        d.set("Fields", Object::Array(v));
                    }
                }
                Some(Err(_)) => {
                    if let Ok(cat) = doc.catalog_mut() {
                        if let Ok(Object::Dictionary(f)) = cat.get_mut(b"AcroForm") {
                            f.set("Fields", Object::Array(v));
                        }
                    }
                }
                None => {}
            },
            ArrayAt::Kids(id) => {
                if let Ok(d) = doc.get_dictionary_mut(*id) {
                    d.set("Kids", Object::Array(v));
                }
            }
        }
    }
}

const BR_PLACEHOLDER: &str = "**********";

/// Steps 1 of sealing (see the module docs). Encrypted PDFs are refused.
pub fn prepare_for_signature(pdf: &[u8], o: &SealPlaceholder) -> Result<Prepared> {
    let src = crate::PdfDoc::open(pdf.to_vec())?;
    let mut doc = src.doc;
    let page = *src.page_ids.first().ok_or(Error::NoPages)?;
    strip_signatures(&mut doc);

    let mut sig = Dictionary::new();
    sig.set("Type", name("Sig"));
    sig.set("Filter", name("Adobe.PPKLite"));
    sig.set("SubFilter", name("ETSI.CAdES.detached"));
    let mut br = vec![Object::Integer(0)];
    br.extend((0..3).map(|_| name(BR_PLACEHOLDER)));
    sig.set("ByteRange", Object::Array(br));
    sig.set("Contents", Object::String(vec![0u8; o.contents_len], StringFormat::Hexadecimal));
    sig.set("M", Object::String(o.signing_time.as_bytes().to_vec(), StringFormat::Literal));
    for (k, v) in [("Name", &o.name), ("Reason", &o.reason), ("Location", &o.location), ("ContactInfo", &o.contact_info)] {
        if let Some(v) = v.as_deref().filter(|s| !s.is_empty()) {
            sig.set(k, pdf_text(v));
        }
    }
    let mut tp = Dictionary::new();
    tp.set("Type", name("TransformParams"));
    tp.set("P", 1);
    tp.set("V", name("1.2"));
    let mut sr = Dictionary::new();
    sr.set("Type", name("SigRef"));
    sr.set("TransformMethod", name("DocMDP"));
    sr.set("TransformParams", Object::Dictionary(tp));
    sig.set("Reference", Object::Array(vec![Object::Dictionary(sr)]));
    let mut app = Dictionary::new();
    app.set("Name", name(&o.app_name));
    if let Some(v) = &o.app_version {
        app.set("REx", Object::String(v.as_bytes().to_vec(), StringFormat::Literal));
    }
    let mut filt = Dictionary::new();
    filt.set("Name", name("Adobe.PPKLite"));
    let mut pb = Dictionary::new();
    pb.set("Filter", Object::Dictionary(filt));
    pb.set("App", Object::Dictionary(app));
    sig.set("Prop_Build", Object::Dictionary(pb));
    let sig_id = doc.add_object(Object::Dictionary(sig));

    // the form and its fields
    let form_id = match doc.catalog()?.get(b"AcroForm").ok().cloned() {
        Some(Object::Reference(id)) if doc.get_dictionary(id).is_ok() => id,
        Some(Object::Dictionary(d)) => doc.add_object(Object::Dictionary(d)),
        _ => {
            let mut d = Dictionary::new();
            d.set("Fields", Object::Array(vec![]));
            doc.add_object(Object::Dictionary(d))
        }
    };
    doc.catalog_mut()?.set("AcroForm", Object::Reference(form_id));
    let mut fields = match doc.get_dictionary(form_id)?.get(b"Fields").ok().cloned() {
        Some(o) => util::deref(&doc, &o).as_array().cloned().unwrap_or_default(),
        None => vec![],
    };
    let names: HashSet<String> = fields
        .iter()
        .filter_map(|f| util::deref(&doc, f).as_dict().ok()?.get(b"T").ok().and_then(util::decode_text_string))
        .collect();
    let mut field_name = "Seal".to_string();
    let mut n = 2;
    while names.contains(&field_name) {
        field_name = format!("Seal{n}");
        n += 1;
    }
    let mut apd = Dictionary::new();
    apd.set("Type", name("XObject"));
    apd.set("Subtype", name("Form"));
    apd.set("BBox", Object::Array(vec![0.into(), 0.into(), 0.into(), 0.into()]));
    apd.set("Resources", Object::Dictionary(Dictionary::new()));
    let ap = doc.add_object(Stream::new(apd, vec![]));
    let mut w = Dictionary::new();
    w.set("Type", name("Annot"));
    w.set("Subtype", name("Widget"));
    w.set("FT", name("Sig"));
    w.set("Rect", Object::Array(vec![0.into(), 0.into(), 0.into(), 0.into()]));
    w.set("V", Object::Reference(sig_id));
    w.set("T", Object::String(field_name.into_bytes(), StringFormat::Literal));
    w.set("F", 132);
    w.set("P", Object::Reference(page));
    let mut apn = Dictionary::new();
    apn.set("N", Object::Reference(ap));
    w.set("AP", Object::Dictionary(apn));
    let widget = doc.add_object(Object::Dictionary(w));
    fields.push(Object::Reference(widget));
    {
        let form = doc.get_dictionary_mut(form_id)?;
        form.set("Fields", Object::Array(fields));
        let flags = form.get(b"SigFlags").ok().and_then(|f| f.as_i64().ok()).unwrap_or(0);
        form.set("SigFlags", flags | 3);
    }
    let annots = doc.get_dictionary(page)?.get(b"Annots").ok().cloned();
    match annots {
        Some(Object::Reference(aid)) if matches!(doc.get_object(aid), Ok(Object::Array(_))) => {
            if let Ok(Object::Array(a)) = doc.get_object_mut(aid) {
                a.push(Object::Reference(widget));
            }
        }
        Some(Object::Array(mut a)) => {
            a.push(Object::Reference(widget));
            doc.get_dictionary_mut(page)?.set("Annots", Object::Array(a));
        }
        _ => doc.get_dictionary_mut(page)?.set("Annots", Object::Array(vec![Object::Reference(widget)])),
    }
    let mut perms = Dictionary::new();
    perms.set("DocMDP", Object::Reference(sig_id));
    doc.catalog_mut()?.set("Perms", Object::Dictionary(perms));
    let (maj, min) = {
        let mut it = doc.version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
        (it.next().unwrap_or(1), it.next().unwrap_or(7))
    };
    if maj < 2 {
        if maj == 1 && min < 7 {
            doc.version = "1.7".into();
        }
        let ext_existing = doc.catalog()?.get(b"Extensions").ok().cloned();
        let mut ext = match ext_existing {
            Some(o) => util::deref(&doc, &o).as_dict().cloned().unwrap_or_default(),
            None => Dictionary::new(),
        };
        if !ext.has(b"ESIC") {
            let mut e = Dictionary::new();
            e.set("BaseVersion", name("1.7"));
            e.set("ExtensionLevel", 1);
            ext.set("ESIC", Object::Dictionary(e));
        }
        doc.catalog_mut()?.set("Extensions", Object::Dictionary(ext));
    }

    let mut bytes = util::save_classic(&mut doc)?;
    // find the signature object and its placeholders
    let head = format!("{} {} obj", sig_id.0, sig_id.1);
    let start = find_obj(&bytes, head.as_bytes()).ok_or_else(|| Error::Pdf("signature object not written".into()))?;
    let end = find(&bytes[start..], b"endobj").map(|i| start + i).ok_or_else(|| Error::Pdf("signature object unterminated".into()))?;
    let br_at = find(&bytes[start..end], b"/ByteRange").map(|i| start + i).ok_or_else(|| Error::Pdf("no /ByteRange".into()))?;
    let br_open = find(&bytes[br_at..end], b"[").map(|i| br_at + i).ok_or_else(|| Error::Pdf("no /ByteRange array".into()))?;
    let br_close = find(&bytes[br_open..end], b"]").map(|i| br_open + i).ok_or_else(|| Error::Pdf("no /ByteRange end".into()))?;
    let c_at = find(&bytes[start..end], b"/Contents").map(|i| start + i).ok_or_else(|| Error::Pdf("no /Contents".into()))?;
    let lt = find(&bytes[c_at..end], b"<").map(|i| c_at + i).ok_or_else(|| Error::Pdf("no /Contents string".into()))?;
    let gt = find(&bytes[lt..end], b">").map(|i| lt + i).ok_or_else(|| Error::Pdf("no /Contents end".into()))?;
    let byte_range = [0, lt, gt + 1, bytes.len() - (gt + 1)];
    let text = format!("[0 {} {} {}", byte_range[1], byte_range[2], byte_range[3]);
    let room = br_close - br_open; // without the closing bracket
    if text.len() > room {
        return Err(Error::Pdf("the /ByteRange placeholder is too short".into()));
    }
    let mut fill = text.into_bytes();
    fill.resize(room, b' ');
    bytes[br_open..br_close].copy_from_slice(&fill);
    Ok(Prepared { bytes, byte_range, contents_offset: lt, contents_hex_len: gt - lt - 1, sig_obj: sig_id })
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

/// An object header at the start of a line (so "12 0 obj" doesn't match inside "112 0 obj").
fn find_obj(h: &[u8], head: &[u8]) -> Option<usize> {
    let mut from = 0;
    while let Some(i) = find(&h[from..], head) {
        let at = from + i;
        if at == 0 || matches!(h[at - 1], b'\n' | b'\r' | b' ') {
            return Some(at);
        }
        from = at + 1;
    }
    None
}
