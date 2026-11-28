//! Sealing (port of pdfsig.js `signPdf`): a PAdES B-B certification signature (SubFilter
//! ETSI.CAdES.detached, DocMDP P=1 via /Reference and catalog /Perms, ESIC extension), invisible field
//! on page 1, appended as an incremental update by our own small writer (lopdf only reads).
//!
//! Earlier signatures can't survive (and a certification must come first): a PDF that has any is
//! first rewritten without them through lopdf (as the current app rewrites every PDF with pdf-lib),
//! then the seal is appended to that.

use crate::cert::CertInfo;
use crate::der;
use crate::error::{err, Reason, Result, SealError};
use crate::keys::{HashAlg, PrivKey};
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use std::collections::BTreeMap;

pub const MAX_PDF_BYTES: usize = 300 * 1024 * 1024;

pub const OID_DATA: &str = "1.2.840.113549.1.7.1";
pub const OID_SIGNED_DATA: &str = "1.2.840.113549.1.7.2";
pub const OID_CONTENT_TYPE: &str = "1.2.840.113549.1.9.3";
pub const OID_MESSAGE_DIGEST: &str = "1.2.840.113549.1.9.4";
pub const OID_SIGNING_TIME: &str = "1.2.840.113549.1.9.5";
pub const OID_SIGNING_CERT_V2: &str = "1.2.840.113549.1.9.16.2.47";
pub const OID_TST_INFO: &str = "1.2.840.113549.1.9.16.1.4";
pub const OID_SHA256: &str = "2.16.840.1.101.3.4.2.1";

/// CMS SignedData (detached) over `digest` = SHA-256 of the covered PDF bytes (pdfsig.js `buildCms`):
/// CAdES signed attributes contentType, messageDigest, signing-certificate-v2; no signing-time (PAdES).
pub fn build_cms(cert_der: &[u8], chain: &[Vec<u8>], key: &PrivKey, digest: &[u8]) -> Result<Vec<u8>> {
    let ci = CertInfo::parse(cert_der)?;
    let ess_cert_id_v2 = der::seq(&[
        &der::octet(&HashAlg::Sha256.digest(&ci.der)), // hashAlgorithm omitted: DEFAULT sha256
        &der::seq(&[&der::seq(&[&der::tlv(0xa4, &ci.issuer_raw)]), &ci.serial_raw]),
    ]);
    let mut attrs = [
        der::seq(&[&der::oid(OID_CONTENT_TYPE), &der::set(&[&der::oid(OID_DATA)])]),
        der::seq(&[&der::oid(OID_MESSAGE_DIGEST), &der::set(&[&der::octet(digest)])]),
        der::seq(&[&der::oid(OID_SIGNING_CERT_V2), &der::set(&[&der::seq(&[&der::seq(&[&ess_cert_id_v2])])])]),
    ];
    attrs.sort();
    let attrs_cat = attrs.concat();
    let signature = key.sign_sha256(&der::tlv(0x31, &attrs_cat))?;
    let sha256_alg = der::seq(&[&der::oid(OID_SHA256)]);
    let signer_info = der::seq(&[
        &der::int(1),
        &der::seq(&[&ci.issuer_raw, &ci.serial_raw]),
        &sha256_alg,
        &der::tlv(0xa0, &attrs_cat),
        &key.cms_sig_alg(),
        &der::octet(&signature),
    ]);
    let mut certs: Vec<&[u8]> = vec![&ci.der];
    certs.extend(chain.iter().map(|c| c.as_slice()));
    let signed_data = der::seq(&[
        &der::int(1),
        &der::set(&[&sha256_alg]),
        &der::seq(&[&der::oid(OID_DATA)]),
        &der::ctx(0, &certs),
        &der::set(&[&signer_info]),
    ]);
    Ok(der::seq(&[&der::oid(OID_SIGNED_DATA), &der::ctx(0, &[&signed_data])]))
}

/// What goes into the signature dictionary.
#[derive(Debug, Clone, Default)]
pub struct SealOptions {
    /// /Name (the sealer's name)
    pub name: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact_info: Option<String>,
    /// /Prop_Build /App /Name (default "Sealworks")
    pub app_name: Option<String>,
    /// /Prop_Build /App /REx
    pub app_version: Option<String>,
    /// /M, ms since the epoch (default now)
    pub signing_time: Option<i64>,
    /// minimum /Contents size in bytes
    pub contents_bytes: Option<usize>,
}

/* ---------------- serializing lopdf objects ---------------- */

fn write_name(out: &mut Vec<u8>, n: &[u8]) {
    out.push(b'/');
    for &c in n {
        if c <= 0x20 || c >= 0x7f || c == b'#' || crate::pdfobj::is_delim(c) {
            out.extend(format!("#{c:02X}").as_bytes());
        } else {
            out.push(c);
        }
    }
}

fn write_real(out: &mut Vec<u8>, r: f32) {
    if !r.is_finite() {
        out.push(b'0');
    } else if r.fract() == 0.0 && r.abs() < 1e15 {
        out.extend(format!("{}", r as i64).as_bytes());
    } else {
        out.extend(format!("{r}").as_bytes());
    }
}

pub(crate) fn write_obj(out: &mut Vec<u8>, o: &Object) {
    match o {
        Object::Null => out.extend(b"null"),
        Object::Boolean(b) => out.extend(if *b { &b"true"[..] } else { &b"false"[..] }),
        Object::Integer(i) => out.extend(i.to_string().as_bytes()),
        Object::Real(r) => write_real(out, *r),
        Object::Name(n) => write_name(out, n),
        Object::String(s, StringFormat::Hexadecimal) => {
            out.push(b'<');
            for b in s {
                out.extend(format!("{b:02X}").as_bytes());
            }
            out.push(b'>');
        }
        Object::String(s, _) => {
            out.push(b'(');
            for &b in s {
                match b {
                    b'\\' | b'(' | b')' => {
                        out.push(b'\\');
                        out.push(b);
                    }
                    b'\r' => out.extend(b"\\r"),
                    _ => out.push(b),
                }
            }
            out.push(b')');
        }
        Object::Array(a) => {
            out.push(b'[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                write_obj(out, x);
            }
            out.push(b']');
        }
        Object::Dictionary(d) => write_dict(out, d),
        Object::Stream(s) => {
            let mut d = s.dict.clone();
            d.set("Length", Object::Integer(s.content.len() as i64));
            write_dict(out, &d);
            out.extend(b"\nstream\n");
            out.extend(&s.content);
            out.extend(b"\nendstream");
        }
        Object::Reference((n, g)) => out.extend(format!("{n} {g} R").as_bytes()),
    }
}

fn write_dict(out: &mut Vec<u8>, d: &Dictionary) {
    out.extend(b"<<");
    for (k, v) in d.iter() {
        write_name(out, k);
        out.push(b' ');
        write_obj(out, v);
    }
    out.extend(b">>");
}

/// pdfsig.js `pdfText`: a literal for plain ASCII, else a UTF-16BE hex string with BOM
fn pdf_text(s: &str) -> Vec<u8> {
    if s.chars().all(|c| c.is_ascii_alphanumeric() || " .,:;_@+-".contains(c)) {
        format!("({s})").into_bytes()
    } else {
        let mut out = b"<FEFF".to_vec();
        for u in s.encode_utf16() {
            out.extend(format!("{u:04X}").as_bytes());
        }
        out.push(b'>');
        out
    }
}

/* ---------------- reading the document ---------------- */

/// lopdf's reader, with a panic on hostile input turned into an error
pub(crate) fn lopdf_load(pdf: &[u8]) -> std::result::Result<Document, String> {
    match std::panic::catch_unwind(|| Document::load_mem(pdf)) {
        Ok(r) => r.map_err(|e| e.to_string()),
        Err(_) => Err("the PDF reader failed on this file".into()),
    }
}

fn load(pdf: &[u8]) -> Result<Document> {
    let doc = lopdf_load(pdf).map_err(|m| {
        if m.to_lowercase().contains("encrypt") || m.to_lowercase().contains("password") {
            SealError::new(Reason::Encrypted, "password-protected PDFs can't be sealed")
        } else {
            SealError::new(Reason::NotPdf, format!("not a readable PDF ({})", &m[..m.len().min(200)]))
        }
    })?;
    if doc.trailer.has(b"Encrypt") || doc.encryption_state.is_some() {
        return err(Reason::Encrypted, "password-protected PDFs can't be sealed");
    }
    Ok(doc)
}

fn deref<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

fn deref_dict<'a>(doc: &'a Document, o: Option<&'a Object>) -> Option<&'a Dictionary> {
    deref(doc, o?)?.as_dict().ok()
}

fn ref_of(o: Option<&Object>) -> Option<ObjectId> {
    o.and_then(|o| o.as_reference().ok())
}

fn catalog_id(doc: &Document) -> Result<ObjectId> {
    ref_of(doc.trailer.get(b"Root").ok()).ok_or_else(|| SealError::new(Reason::NotPdf, "not a readable PDF (no /Root)"))
}

/// Signature fields and signature dictionaries to drop (pdfsig.js `stripSignatures`); true when any
fn strip_signatures(doc: &mut Document) -> Result<bool> {
    let cat_id = catalog_id(doc)?;
    let mut changed = false;
    if doc.get_dictionary_mut(cat_id).map(|c| c.remove(b"Perms").is_some()).unwrap_or(false) {
        changed = true;
    }
    let mut drop: Vec<ObjectId> = Vec::new();
    // walk the AcroForm fields
    fn mark(doc: &Document, o: &Object, drop: &mut Vec<ObjectId>, k: usize) {
        if let Ok(r) = o.as_reference() {
            drop.push(r);
        }
        let Some(d) = deref_dict(doc, Some(o)) else { return };
        if let Ok(v) = d.get(b"V").and_then(|v| v.as_reference()) {
            drop.push(v);
        }
        if k < 20 {
            if let Some(Object::Array(kids)) = d.get(b"Kids").ok().and_then(|x| deref(doc, x)) {
                for kid in kids {
                    mark(doc, kid, drop, k + 1);
                }
            }
        }
    }
    // signature fields (FT inherited through /Kids); everything they and their /V point at is dropped
    fn walk(doc: &Document, arr: &[Object], inherited: Option<&[u8]>, depth: usize, drop: &mut Vec<ObjectId>) -> bool {
        if depth > 20 {
            return false;
        }
        let mut any = false;
        for entry in arr {
            let Some(d) = deref_dict(doc, Some(entry)) else { continue };
            let ft = d.get(b"FT").ok().and_then(|x| x.as_name().ok()).or(inherited);
            if ft == Some(b"Sig") {
                any = true;
                mark(doc, entry, drop, 0);
            } else if let Some(Object::Array(kids)) = d.get(b"Kids").ok().and_then(|x| deref(doc, x)) {
                any |= walk(doc, kids, ft, depth + 1, drop);
            }
        }
        any
    }
    let form = doc.catalog().ok().and_then(|c| c.get(b"AcroForm").ok()).cloned();
    let mut sig_fields = false;
    if let Some(fd) = form.as_ref().and_then(|f| deref_dict(doc, Some(f))) {
        if let Some(Object::Array(fields)) = fd.get(b"Fields").ok().and_then(|x| deref(doc, x)) {
            sig_fields = walk(doc, fields, None, 0, &mut drop);
        }
    }
    // remove them from every Fields/Kids/Annots array that refers to them
    if sig_fields {
        changed = true;
        let drop_set: std::collections::HashSet<ObjectId> = drop.iter().copied().collect();
        let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
        for id in ids {
            if let Some(obj) = doc.objects.get_mut(&id) {
                filter_refs(obj, &drop_set, 0);
            }
        }
        if let Ok(c) = doc.get_dictionary_mut(cat_id) {
            if let Ok(f) = c.get_mut(b"AcroForm") {
                filter_refs(f, &drop_set, 0);
            }
        }
    }
    // stray signature dictionaries (unreferenced, document timestamps…) would show up as broken seals
    for (id, o) in &doc.objects {
        if let Ok(d) = o.as_dict() {
            if d.has(b"ByteRange") && d.has(b"Contents") {
                drop.push(*id);
            }
        }
    }
    if !drop.is_empty() {
        changed = true;
        let drop_set: std::collections::HashSet<ObjectId> = drop.iter().copied().collect();
        // page /Annots (and every array that refers to them)
        let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
        for id in &ids {
            if let Some(obj) = doc.objects.get_mut(id) {
                filter_refs(obj, &drop_set, 0);
            }
        }
        for id in drop_set {
            doc.objects.remove(&id);
        }
    }
    Ok(changed)
}

/// Removes references to dropped objects from the Annots/Fields/Kids arrays inside `o`
fn filter_refs(o: &mut Object, drop: &std::collections::HashSet<ObjectId>, depth: usize) {
    if depth > 8 {
        return;
    }
    match o {
        Object::Dictionary(d) => {
            for k in [&b"Annots"[..], b"Fields", b"Kids"] {
                if let Ok(Object::Array(a)) = d.get_mut(k) {
                    a.retain(|x| !x.as_reference().map(|r| drop.contains(&r)).unwrap_or(false));
                }
            }
            for (_, v) in d.iter_mut() {
                if matches!(v, Object::Dictionary(_)) {
                    filter_refs(v, drop, depth + 1);
                }
            }
        }
        Object::Array(a) => {
            // an indirect Annots/Fields/Kids array
            if a.iter().any(|x| x.as_reference().map(|r| drop.contains(&r)).unwrap_or(false)) && a.iter().all(|x| matches!(x, Object::Reference(_))) {
                a.retain(|x| !x.as_reference().map(|r| drop.contains(&r)).unwrap_or(false));
            }
        }
        _ => {}
    }
}

fn has_raw_signatures(pdf: &[u8]) -> bool {
    !crate::verify::scan_raw(pdf).is_empty()
}

/* ---------------- the incremental update ---------------- */

struct Update {
    /// objects to write: id -> serialized body (between "obj" and "endobj")
    objects: BTreeMap<ObjectId, Vec<u8>>,
}

/// Seals a PDF: certification signature (DocMDP P=1), PAdES B-B, invisible field on page 1.
pub fn seal_pdf(pdf: &[u8], key: &PrivKey, cert_der: &[u8], chain: &[Vec<u8>], o: &SealOptions) -> Result<Vec<u8>> {
    // size the placeholder from a real CMS (lengths don't depend on the digest value)
    let probe = build_cms(cert_der, chain, key, &[0u8; 32])?;
    let contents_bytes = (probe.len() + 512).max(o.contents_bytes.unwrap_or(0));
    seal_pdf_with(pdf, contents_bytes, o, &mut |covered: &[&[u8]]| {
        let digest = HashAlg::Sha256.digest_parts(covered);
        build_cms(cert_der, chain, key, &digest)
    })
}

/// Makes the CMS from the covered byte ranges
pub type CoveredSigner<'a> = dyn FnMut(&[&[u8]]) -> Result<Vec<u8>> + 'a;

/// Like [`seal_pdf`], with the CMS made by `sign_covered` from the covered byte ranges (tests use
/// `openssl cms`, as pdfsig.js tests use `o.signCovered`).
#[doc(hidden)]
pub fn seal_pdf_with(pdf: &[u8], contents_bytes: usize, o: &SealOptions, sign_covered: &mut CoveredSigner) -> Result<Vec<u8>> {
    if pdf.len() > MAX_PDF_BYTES {
        return err(Reason::TooBig, "PDFs over 300 MB can't be sealed");
    }
    let mut doc = load(pdf)?;
    let mut base: Vec<u8>;
    let rewrite = doc.xref_recovery.is_some() || has_raw_signatures(pdf) || strip_signatures(&mut doc)?;
    if rewrite {
        strip_signatures(&mut doc)?;
        let mut v = Vec::new();
        doc.save_to(&mut v).map_err(|e| SealError::new(Reason::NotPdf, format!("not a readable PDF ({e})")))?;
        base = v;
        doc = load(&base)?;
    } else {
        base = pdf.to_vec();
    }

    let signing_time = o.signing_time.unwrap_or_else(crate::time::now_ms);

    let cat_id = catalog_id(&doc)?;
    let mut catalog = doc.get_dictionary(cat_id).map_err(|_| SealError::new(Reason::NotPdf, "not a readable PDF (no catalog)"))?.clone();
    let pages = doc.get_pages();
    let Some((_, &page_id)) = pages.iter().next() else { return err(Reason::NoPages, "the PDF has no pages") };
    let mut page = doc.get_dictionary(page_id).map_err(|_| SealError::new(Reason::NoPages, "the PDF has no pages"))?.clone();

    let size = doc.trailer.get(b"Size").ok().and_then(|s| s.as_i64().ok()).unwrap_or(0).max(doc.max_id as i64 + 1) as u32;
    let sig_id: ObjectId = (size, 0);
    let ap_id: ObjectId = (size + 1, 0);
    let widget_id: ObjectId = (size + 2, 0);
    let mut next = size + 3;
    let mut up = Update { objects: BTreeMap::new() };
    let ser = |o: &Object| {
        let mut v = Vec::new();
        write_obj(&mut v, o);
        v
    };

    // AcroForm (indirect, direct or new) and a unique field name
    let mut form_id: Option<ObjectId> = ref_of(catalog.get(b"AcroForm").ok());
    let mut form: Dictionary = match catalog.get(b"AcroForm").ok().and_then(|f| deref(&doc, f)) {
        Some(Object::Dictionary(d)) => d.clone(),
        _ => {
            form_id = None;
            Dictionary::new()
        }
    };
    let new_form = !catalog.has(b"AcroForm") || deref_dict(&doc, catalog.get(b"AcroForm").ok()).is_none();
    if new_form {
        form_id = Some((next, 0));
        next += 1;
    }
    let fields_ref = ref_of(form.get(b"Fields").ok());
    let mut fields: Vec<Object> = match form.get(b"Fields").ok().and_then(|f| deref(&doc, f)) {
        Some(Object::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let mut names = std::collections::HashSet::new();
    for f in &fields {
        if let Some(t) = deref_dict(&doc, Some(f)).and_then(|d| d.get(b"T").ok()).and_then(|t| t.as_str().ok()) {
            names.insert(crate::pdfobj::text_bytes(t));
        }
    }
    let mut field_name = "Seal".to_string();
    let mut n = 2;
    while names.contains(&field_name) {
        field_name = format!("Seal{n}");
        n += 1;
    }
    fields.push(Object::Reference(widget_id));
    match fields_ref {
        Some(fid) if matches!(doc.get_object(fid), Ok(Object::Array(_))) => {
            up.objects.insert(fid, ser(&Object::Array(fields)));
        }
        _ => form.set("Fields", Object::Array(fields)),
    }
    let flags = form.get(b"SigFlags").ok().and_then(|f| deref(&doc, f)).and_then(|f| f.as_i64().ok()).unwrap_or(0);
    form.set("SigFlags", Object::Integer(flags | 3));
    match form_id {
        Some(fid) => {
            up.objects.insert(fid, ser(&Object::Dictionary(form)));
            catalog.set("AcroForm", Object::Reference(fid));
        }
        None => catalog.set("AcroForm", Object::Dictionary(form)),
    }

    // page 1 /Annots
    let annots_ref = ref_of(page.get(b"Annots").ok());
    let mut annots: Vec<Object> = match page.get(b"Annots").ok().and_then(|a| deref(&doc, a)) {
        Some(Object::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    annots.push(Object::Reference(widget_id));
    match annots_ref {
        Some(aid) if matches!(doc.get_object(aid), Ok(Object::Array(_))) => {
            up.objects.insert(aid, ser(&Object::Array(annots)));
        }
        _ => {
            page.set("Annots", Object::Array(annots));
            up.objects.insert(page_id, ser(&Object::Dictionary(page)));
        }
    }

    // certification: DocMDP P=1 (no changes permitted)
    let mut perms = Dictionary::new();
    perms.set("DocMDP", Object::Reference(sig_id));
    catalog.set("Perms", Object::Dictionary(perms));
    // PAdES (ETSI EN 319 142-1) developer extension, and version 1.7 for ETSI.CAdES.detached
    let ver = |s: &str| -> (u32, u32) {
        let mut it = s.trim().split('.');
        (it.next().and_then(|x| x.parse().ok()).unwrap_or(1), it.next().and_then(|x| x.parse().ok()).unwrap_or(7))
    };
    let header = ver(&doc.version);
    let cat_ver = catalog.get(b"Version").ok().and_then(|v| v.as_name().ok()).map(|n| ver(&String::from_utf8_lossy(n)));
    let eff = cat_ver.map(|c| c.max(header)).unwrap_or(header);
    if eff.0 < 2 {
        if eff < (1, 7) {
            catalog.set("Version", Object::Name(b"1.7".to_vec()));
        }
        let mut ext = deref_dict(&doc, catalog.get(b"Extensions").ok()).cloned().unwrap_or_default();
        if !ext.has(b"ESIC") {
            let mut esic = Dictionary::new();
            esic.set("BaseVersion", Object::Name(b"1.7".to_vec()));
            esic.set("ExtensionLevel", Object::Integer(1));
            ext.set("ESIC", Object::Dictionary(esic));
        }
        catalog.set("Extensions", Object::Dictionary(ext));
    }
    up.objects.insert(cat_id, ser(&Object::Dictionary(catalog)));

    // the appearance (empty) and the widget
    up.objects.insert(
        ap_id,
        b"<</Type /XObject /Subtype /Form /BBox [0 0 0 0] /Matrix [1 0 0 1 0 0] /Resources <<>> /Length 0>>\nstream\n\nendstream".to_vec(),
    );
    up.objects.insert(
        widget_id,
        format!(
            "<</Type /Annot /Subtype /Widget /FT /Sig /Rect [0 0 0 0] /V {} 0 R /T ({}) /F 132 /P {} {} R /AP <</N {} 0 R>>>>",
            sig_id.0, field_name, page_id.0, page_id.1, ap_id.0
        )
        .into_bytes(),
    );

    // the signature dictionary, with fixed-width placeholders
    const BR_PLACEHOLDER: &str = "[0 0000000000 0000000000 0000000000]";
    let mut sig = Vec::new();
    sig.extend(b"<</Type /Sig /Filter /Adobe.PPKLite /SubFilter /ETSI.CAdES.detached /ByteRange ");
    let br_off = sig.len();
    sig.extend(BR_PLACEHOLDER.as_bytes());
    sig.extend(b" /Contents ");
    let contents_off = sig.len();
    sig.push(b'<');
    sig.extend(std::iter::repeat_n(b'0', contents_bytes * 2));
    sig.push(b'>');
    sig.extend(format!(" /M ({})", crate::time::pdf_date_string(signing_time)).as_bytes());
    for (k, v) in [("Name", &o.name), ("Reason", &o.reason), ("Location", &o.location), ("ContactInfo", &o.contact_info)] {
        if let Some(v) = v.as_deref().filter(|s| !s.is_empty()) {
            sig.extend(format!(" /{k} ").as_bytes());
            sig.extend(pdf_text(v));
        }
    }
    sig.extend(b" /Reference [<</Type /SigRef /TransformMethod /DocMDP /TransformParams <</Type /TransformParams /P 1 /V /1.2>>>>]");
    let app = o.app_name.as_deref().unwrap_or("Sealworks");
    let mut app_name = Vec::new();
    write_name(&mut app_name, app.as_bytes());
    sig.extend(b" /Prop_Build <</Filter <</Name /Adobe.PPKLite>> /App <</Name ");
    sig.extend(&app_name);
    if let Some(v) = o.app_version.as_deref().filter(|s| !s.is_empty()) {
        let mut s = Vec::new();
        write_obj(&mut s, &Object::String(v.as_bytes().to_vec(), StringFormat::Literal));
        sig.extend(b" /REx ");
        sig.extend(s);
    }
    sig.extend(b">>>>>>");

    // write: original bytes, then the objects, then the cross-reference section
    let mut out = std::mem::take(&mut base);
    if !matches!(out.last(), Some(b'\n') | Some(b'\r')) {
        out.push(b'\n');
    }
    let mut offsets: BTreeMap<u32, (usize, u16)> = BTreeMap::new();
    let sig_start;
    {
        offsets.insert(sig_id.0, (out.len(), 0));
        out.extend(format!("{} 0 obj\n", sig_id.0).as_bytes());
        sig_start = out.len();
        out.extend(&sig);
        out.extend(b"\nendobj\n");
    }
    for (id, body) in &up.objects {
        offsets.insert(id.0, (out.len(), id.1));
        out.extend(format!("{} {} obj\n", id.0, id.1).as_bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let prev = doc.xref_start;
    let prev_is_stream = {
        let mut p = prev;
        while p < out.len() && crate::pdfobj::is_ws(out[p]) {
            p += 1;
        }
        !out[p.min(out.len())..].starts_with(b"xref")
    };
    let mut trailer = Dictionary::new();
    trailer.set("Root", Object::Reference(cat_id));
    if let Ok(i) = doc.trailer.get(b"Info") {
        trailer.set("Info", i.clone());
    }
    if let Ok(i) = doc.trailer.get(b"ID") {
        trailer.set("ID", i.clone());
    }
    trailer.set("Prev", Object::Integer(prev as i64));
    let xref_at;
    if prev_is_stream {
        let x_id = next;
        next += 1;
        xref_at = out.len();
        offsets.insert(x_id, (xref_at, 0));
        let mut index = Vec::new();
        let mut data = Vec::new();
        for run in runs(&offsets) {
            index.push(Object::Integer(run[0].0 as i64));
            index.push(Object::Integer(run.len() as i64));
            for (_, (off, g)) in run {
                data.push(1u8);
                data.extend((off as u32).to_be_bytes());
                data.extend(g.to_be_bytes());
            }
        }
        trailer.set("Type", Object::Name(b"XRef".to_vec()));
        trailer.set("Size", Object::Integer(next as i64));
        trailer.set("W", Object::Array(vec![Object::Integer(1), Object::Integer(4), Object::Integer(2)]));
        trailer.set("Index", Object::Array(index));
        trailer.set("Length", Object::Integer(data.len() as i64));
        out.extend(format!("{x_id} 0 obj\n").as_bytes());
        write_dict(&mut out, &trailer);
        out.extend(b"\nstream\n");
        out.extend(&data);
        out.extend(b"\nendstream\nendobj\n");
    } else {
        xref_at = out.len();
        out.extend(b"xref\n");
        for run in runs(&offsets) {
            out.extend(format!("{} {}\n", run[0].0, run.len()).as_bytes());
            for (_, (off, g)) in run {
                out.extend(format!("{off:010} {g:05} n\r\n").as_bytes());
            }
        }
        trailer.set("Size", Object::Integer(next as i64));
        out.extend(b"trailer\n");
        write_dict(&mut out, &trailer);
        out.push(b'\n');
    }
    out.extend(format!("startxref\n{xref_at}\n%%EOF\n").as_bytes());
    if out.len() > u32::MAX as usize {
        return err(Reason::TooBig, "PDFs over 300 MB can't be sealed");
    }

    // fill /ByteRange, hash, sign, fill /Contents
    let cs = sig_start + contents_off;
    let ce = cs + contents_bytes * 2 + 2;
    let br = format!("[0 {} {} {}]", cs, ce, out.len() - ce);
    if br.len() > BR_PLACEHOLDER.len() {
        return err(Reason::TooBig, "byte range too large");
    }
    let brp = sig_start + br_off;
    out[brp..brp + BR_PLACEHOLDER.len()].copy_from_slice(format!("{br:<width$}", width = BR_PLACEHOLDER.len()).as_bytes());
    let cms = sign_covered(&[&out[..cs], &out[ce..]])?;
    if cms.len() > contents_bytes {
        return err(Reason::Io, "the signature is larger than its placeholder");
    }
    let hex: String = cms.iter().map(|b| format!("{b:02x}")).collect();
    out[cs + 1..cs + 1 + hex.len()].copy_from_slice(hex.as_bytes());
    Ok(out)
}

/// consecutive object-number runs of an xref section
fn runs(offsets: &BTreeMap<u32, (usize, u16)>) -> Vec<Vec<(u32, (usize, u16))>> {
    let mut out: Vec<Vec<(u32, (usize, u16))>> = Vec::new();
    for (&n, &v) in offsets {
        match out.last_mut() {
            Some(r) if r.last().map(|l| l.0 + 1 == n).unwrap_or(false) => r.push((n, v)),
            _ => out.push(vec![(n, v)]),
        }
    }
    out
}
