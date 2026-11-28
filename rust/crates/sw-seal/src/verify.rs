//! Verification (port of pdfsig.js `verifyPdf`) on the raw bytes: every dictionary holding a
//! /ByteRange is parsed where it sits, the /Contents must fill the ByteRange gap exactly, the covered
//! bytes are hashed and the CMS signature is checked with the embedded certificate. lopdf adds the
//! catalog /Perms and AcroForm view (signatures inside object streams). Also reports the 1.3 "No AI
//! notice" (web/pdf-editor.html `aiNoticeIn` / `verifyChecks`).

use crate::cert::{fp_key, CertInfo};
use crate::der::{self, Node as DNode};
use crate::keys::{verify_signature, HashAlg, PubKey};
use crate::pdfobj::{self, is_delim, is_ws, object_starts_before, parse_indirect_at, text_of, Node, Resolver, V};
use crate::sign::{MAX_PDF_BYTES, OID_MESSAGE_DIGEST, OID_SIGNED_DATA, OID_SIGNING_TIME, OID_TST_INFO};
use crate::error::{err, Reason, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// no signature
    None,
    /// every signature checks out and nothing was added after the last one
    Intact,
    /// signatures check out but the file changed after one that should have been the last
    Modified,
    /// a signature doesn't check out
    Invalid,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::None => "none",
            Status::Intact => "intact",
            Status::Modified => "modified",
            Status::Invalid => "invalid",
        }
    }
}

/// What Verify says about the No AI notice (`ai.v.*`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiNotice {
    /// "ai.v.covered": sealed and intact, so removing the notice would break the seal
    Covered,
    /// "ai.v.changed": the file changed after sealing (or a seal is invalid)
    Changed,
    /// "ai.v.unsealed": no seal, nobody could tell if it were removed
    Unsealed,
}

#[derive(Debug, Clone, Default)]
pub struct SignatureInfo {
    pub name: String,
    pub org: Option<String>,
    pub fingerprint: String,
    /// ms since the epoch
    pub signed_at: Option<i64>,
    pub certify: bool,
    pub doc_mdp: Option<i64>,
    pub covers_whole_file: bool,
    pub digest_ok: bool,
    pub signature_ok: bool,
    /// signed by the store's own identity
    pub mine: bool,
    /// the label the person gave this fingerprint in "People I trust" (only when the signature checks out and it isn't mine)
    pub trusted: Option<String>,
    pub self_signed: bool,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VerifyReport {
    pub status: Status,
    /// in file order (by the end of what each covers)
    pub signatures: Vec<SignatureInfo>,
    /// the file carries a No AI notice in its XMP metadata
    pub ai_notice: Option<AiNotice>,
}

#[derive(Debug, Clone, Default)]
pub struct VerifyOptions {
    /// the store's own identity
    pub my_fingerprint: Option<String>,
    /// prefs.trusted: (fingerprint, label)
    pub trusted: Vec<(String, String)>,
}

/* ---------------- CMS ---------------- */

fn hash_ranges(buf: &[u8], br: &[usize], h: HashAlg) -> Vec<u8> {
    let parts: Vec<&[u8]> = br.chunks(2).map(|c| &buf[c[0]..c[0] + c[1]]).collect();
    h.digest_parts(&parts)
}

struct CmsResult {
    signer: CertInfo,
    digest_ok: bool,
    signature_ok: bool,
    signed_at: Option<i64>,
}

fn e<T: std::fmt::Display>(x: T) -> String {
    x.to_string()
}

fn verify_cms(contents: &[u8], buf: &[u8], br: &[usize], sub_filter: Option<&str>) -> std::result::Result<CmsResult, String> {
    let top = der::read(contents).map_err(e)?;
    let tc = top.children().map_err(e)?;
    if tc.len() < 2 || tc[0].oid().map_err(e)? != OID_SIGNED_DATA {
        return Err("not a CMS SignedData".into());
    }
    let sd = tc[1].children().map_err(e)?;
    let f = sd.first().ok_or("empty SignedData")?.children().map_err(e)?;
    let mut i = 2; // version, digestAlgorithms
    let encap = f.get(i).ok_or("no encapContentInfo")?.children().map_err(e)?;
    i += 1;
    let e_content_type = encap.first().ok_or("no eContentType")?.oid().map_err(e)?;
    let mut e_content = match encap.get(1) {
        Some(w) => Some(w.children().map_err(e)?.first().ok_or("empty eContent")?.octets().map_err(e)?),
        None => None,
    };
    if e_content.as_ref().map(|c| c.is_empty()).unwrap_or(false) {
        e_content = None; // `openssl cms -sign -stream` writes an empty one for detached data
    }
    let mut certs = Vec::new();
    while i < f.len() && f[i].cls == 2 {
        if f[i].tag == 0 {
            for c in f[i].children().map_err(e)? {
                if c.is_univ(16) {
                    certs.push(c.raw().to_vec());
                }
            }
        }
        i += 1;
    }
    let signer_infos = f.get(i).ok_or("no signerInfos")?.children().map_err(e)?;
    let si = signer_infos.first().ok_or("no signer in the CMS")?.children().map_err(e)?;
    let mut j = 1;
    let sid = si.get(j).ok_or("no sid")?;
    j += 1;
    let digest_oid = si.get(j).ok_or("no digest")?.children().map_err(e)?.first().ok_or("no digest")?.oid().map_err(e)?;
    j += 1;
    let digest_hash = HashAlg::from_oid(&digest_oid).ok_or_else(|| format!("unsupported digest algorithm {digest_oid}"))?;
    let mut signed_attrs: Option<&DNode> = None;
    if si.get(j).map(|n| n.is_ctx(0)).unwrap_or(false) {
        signed_attrs = si.get(j);
        j += 1;
    }
    let sig_alg_parts = si.get(j).ok_or("no signature algorithm")?.children().map_err(e)?;
    j += 1;
    let signature = si.get(j).ok_or("no signature")?.octets().map_err(e)?;

    // signer certificate
    let infos: Vec<CertInfo> = certs.iter().filter_map(|c| CertInfo::parse(c).ok()).collect();
    let mut signer = None;
    if sid.is_univ(16) {
        let p = sid.children().map_err(e)?;
        if p.len() >= 2 {
            let (iss, ser) = (p[0].raw(), p[1].value());
            signer = infos.iter().find(|c| c.issuer_raw == iss && c.serial_value() == ser);
        }
    } else if sid.is_ctx(0) {
        let ski = sid.value();
        signer = infos.iter().find(|c| c.extension(crate::cert::OID_SKI).and_then(|x| der::read(x).ok().map(|n| n.value() == ski)).unwrap_or(false));
    }
    if signer.is_none() && infos.len() == 1 {
        signer = infos.first();
    }
    let signer = signer.ok_or("signer certificate not found in the CMS")?.clone();
    let public_key = PubKey::from_spki(&signer.spki_raw)?;

    let mut digest_ok = true;
    let mut signed_at = None;
    let mut content: Option<Vec<u8>> = None; // None = the PDF byte ranges
    if let Some(ec) = e_content {
        if e_content_type == OID_TST_INFO {
            // document timestamp: TSTInfo.messageImprint = hash of the byte ranges
            let tst_node = der::read(&ec).map_err(e)?;
            let tst = tst_node.children().map_err(e)?;
            let mi = tst.get(2).ok_or("bad TSTInfo")?.children().map_err(e)?;
            let h_oid = mi.first().ok_or("bad imprint")?.children().map_err(e)?.first().ok_or("bad imprint")?.oid().map_err(e)?;
            let h = HashAlg::from_oid(&h_oid).ok_or("unsupported timestamp imprint algorithm")?;
            digest_ok = mi.get(1).ok_or("bad imprint")?.octets().map_err(e)? == hash_ranges(buf, br, h);
            signed_at = tst.get(4).and_then(|n| n.time());
        } else if sub_filter == Some("adbe.pkcs7.sha1") {
            digest_ok = ec == hash_ranges(buf, br, HashAlg::Sha1);
        } else if digest_hash.digest(&ec) != hash_ranges(buf, br, digest_hash) {
            // attached content (e.g. `openssl cms -sign -stream`): fine when it is exactly the covered bytes
            return Err("the signature carries content other than the PDF bytes".into());
        }
        content = Some(ec);
    }
    let sig_oid = sig_alg_parts.first().ok_or("no signature algorithm")?.oid().map_err(e)?;
    let signature_ok;
    if let Some(sa) = signed_attrs {
        let mut md = None;
        let mut st = None;
        for a in sa.children().map_err(e)? {
            let p = a.children().map_err(e)?;
            if p.len() < 2 {
                continue;
            }
            let t = p[0].oid().map_err(e)?;
            let vals = p[1].children().map_err(e)?;
            if t == OID_MESSAGE_DIGEST {
                md = vals.first().map(|v| v.octets()).transpose().map_err(e)?;
            } else if t == OID_SIGNING_TIME {
                st = vals.first().and_then(|v| v.time());
            }
        }
        let md = md.ok_or("messageDigest attribute missing")?;
        let expected = match &content {
            Some(c) => digest_hash.digest(c),
            None => hash_ranges(buf, br, digest_hash),
        };
        digest_ok = digest_ok && md == expected;
        if signed_at.is_none() {
            signed_at = st;
        }
        let mut to_verify = sa.raw().to_vec();
        to_verify[0] = 0x31;
        signature_ok = verify_signature(&sig_oid, sig_alg_parts.get(1), Some(digest_hash), &public_key, &[&to_verify], &signature)?;
    } else {
        let parts: Vec<&[u8]> = match &content {
            Some(c) => vec![c.as_slice()],
            None => br.chunks(2).map(|c| &buf[c[0]..c[0] + c[1]]).collect(),
        };
        signature_ok = verify_signature(&sig_oid, sig_alg_parts.get(1), Some(digest_hash), &public_key, &parts, &signature)?;
        digest_ok = digest_ok && signature_ok;
    }
    Ok(CmsResult { signer, digest_ok, signature_ok, signed_at })
}

/// adbe.x509.rsa_sha1: /Contents is a DER OCTET STRING with a PKCS#1 signature, /Cert holds the certificate(s).
fn verify_x509_sha1(contents: &[u8], buf: &[u8], br: &[usize], certs: &[Vec<u8>]) -> std::result::Result<CmsResult, String> {
    let first = certs.first().ok_or("no /Cert in an adbe.x509.rsa_sha1 signature")?;
    let signer = CertInfo::parse(first).map_err(|x| x.detail)?;
    let sig = der::read(contents).map_err(e)?.octets().map_err(e)?;
    let key = PubKey::from_spki(&signer.spki_raw)?;
    let parts: Vec<&[u8]> = br.chunks(2).map(|c| &buf[c[0]..c[0] + c[1]]).collect();
    let ok = verify_signature("1.2.840.113549.1.1.5", None, None, &key, &parts, &sig)?;
    Ok(CmsResult { signer, digest_ok: ok, signature_ok: ok, signed_at: None })
}

/* ---------------- finding signatures ---------------- */

pub(crate) enum RawEntry {
    Found { obj_num: u32, dict: Node },
    Broken,
}

fn key_hit(node: &Node, at: usize) -> Option<&Node> {
    if at < node.start || at >= node.end {
        return None;
    }
    match &node.v {
        V::Dict(entries) => {
            if node.key_at("ByteRange") == Some(at) {
                return Some(node);
            }
            entries.iter().find_map(|(_, v, _)| key_hit(v, at))
        }
        V::Arr(a) => a.iter().find_map(|v| key_hit(v, at)),
        _ => None,
    }
}

/// `/ByteRange [n n n n]` at `at` (the shape of a signature dictionary we couldn't parse)
fn looks_like_byte_range(buf: &[u8], at: usize) -> bool {
    let s = &buf[at..buf.len().min(at + 80)];
    let Some(mut s) = s.strip_prefix(b"/ByteRange") else { return false };
    let ws = |s: &mut &[u8]| {
        while let Some((&c, r)) = s.split_first() {
            if !c.is_ascii_whitespace() && c != 0x0b {
                break;
            }
            *s = r;
        }
    };
    ws(&mut s);
    let Some(r) = s.strip_prefix(b"[") else { return false };
    s = r;
    for k in 0..4 {
        ws(&mut s);
        let n = s.iter().take_while(|c| c.is_ascii_digit()).count();
        if n == 0 {
            return false;
        }
        s = &s[n..];
        if k < 3 && !s.first().map(|c| c.is_ascii_whitespace()).unwrap_or(false) {
            return false;
        }
    }
    ws(&mut s);
    s.first() == Some(&b']')
}

/// All dictionaries with a /ByteRange key, parsed where they sit in the raw file.
pub(crate) fn scan_raw(buf: &[u8]) -> Vec<RawEntry> {
    let mut out = Vec::new();
    for at in pdfobj::find_all(buf, b"/ByteRange") {
        if let Some(&nx) = buf.get(at + 10) {
            if !is_ws(nx) && !is_delim(nx) {
                continue;
            }
        }
        let mut hit = None;
        for (tries, s) in object_starts_before(buf, at).enumerate() {
            if tries >= 16 {
                break;
            }
            let Ok(obj) = parse_indirect_at(buf, s) else { continue };
            if let Some(d) = key_hit(&obj.value, at) {
                hit = Some(RawEntry::Found { obj_num: obj.n, dict: d.clone() });
                break;
            }
            if obj.value.end > at {
                break; // inside an object, but not as a dictionary key (stream data…)
            }
        }
        match hit {
            Some(h) => out.push(h),
            None if looks_like_byte_range(buf, at) => out.push(RawEntry::Broken),
            None => {}
        }
    }
    out
}

#[derive(Debug, Default, Clone)]
struct Rec {
    obj_num: Option<u32>,
    byte_range: Option<Vec<f64>>,
    contents: Option<Vec<u8>>,
    contents_span: Option<(usize, usize)>,
    sub_filter: Option<String>,
    m: Option<String>,
    reason: Option<String>,
    location: Option<String>,
    name: Option<String>,
    doc_mdp: Option<i64>,
    certs: Vec<Vec<u8>>,
    error: Option<String>,
}

fn record_from_raw(entry: &RawEntry, r: &Resolver) -> Rec {
    let (obj_num, d) = match entry {
        RawEntry::Broken => return Rec { error: Some("signature dictionary could not be parsed".into()), ..Default::default() },
        RawEntry::Found { obj_num, dict } => (*obj_num, dict),
    };
    let get = |k: &str| r.resolve(d.get(k));
    let name_of = |n: Option<Node>| n.and_then(|n| n.name().map(|s| s.to_string()));
    let br = get("ByteRange");
    let contents = d.get("Contents");
    let mut rec = Rec {
        obj_num: Some(obj_num),
        byte_range: match br.as_ref().map(|b| &b.v) {
            Some(V::Arr(a)) => Some(a.iter().map(|x| x.num().unwrap_or(f64::NAN)).collect()),
            _ => None,
        },
        contents: contents.and_then(|c| c.str_bytes().map(|b| b.to_vec())),
        contents_span: contents.filter(|c| c.str_bytes().is_some()).map(|c| (c.start, c.end)),
        sub_filter: name_of(get("SubFilter")),
        m: text_of(get("M").as_ref()),
        reason: text_of(get("Reason").as_ref()),
        location: text_of(get("Location").as_ref()),
        name: text_of(get("Name").as_ref()),
        ..Default::default()
    };
    if let Some(V::Arr(refs)) = get("Reference").map(|n| n.v) {
        for x in &refs {
            let Some(rd) = r.resolve(Some(x)) else { continue };
            if !matches!(rd.v, V::Dict(_)) || r.resolve(rd.get("TransformMethod")).and_then(|n| n.name().map(String::from)).as_deref() != Some("DocMDP") {
                continue;
            }
            let tp = r.resolve(rd.get("TransformParams"));
            let p = tp.as_ref().and_then(|t| r.resolve(t.get("P")));
            rec.doc_mdp = Some(p.and_then(|p| p.num()).map(|n| n as i64).unwrap_or(2));
        }
    }
    match get("Cert").map(|n| n.v) {
        Some(V::Str { bytes, .. }) => rec.certs = vec![bytes],
        Some(V::Arr(a)) => rec.certs = a.iter().filter_map(|c| r.resolve(Some(c)).and_then(|c| c.str_bytes().map(|b| b.to_vec()))).collect(),
        _ => {}
    }
    rec
}

/* ---------------- lopdf's view: catalog /Perms /DocMDP, AcroForm signature fields, XMP ---------------- */

#[derive(Debug, PartialEq)]
enum DocMdpRef {
    None,
    Direct,
    Obj(u32),
}

struct View {
    doc_mdp: DocMdpRef,
    fields: Vec<(Option<u32>, lopdf::Dictionary)>,
}

fn form_view(doc: &lopdf::Document) -> View {
    use lopdf::Object;
    let deref = |o: &Object| doc.dereference(o).ok().map(|(_, o)| o.clone());
    let cat = doc.catalog().ok();
    let perms = cat.and_then(|c| c.get(b"Perms").ok()).and_then(deref);
    let doc_mdp = match perms.as_ref().and_then(|p| p.as_dict().ok()).and_then(|p| p.get(b"DocMDP").ok()) {
        Some(Object::Reference((n, _))) => DocMdpRef::Obj(*n),
        Some(_) => DocMdpRef::Direct,
        None => DocMdpRef::None,
    };
    let mut fields = Vec::new();
    fn walk(doc: &lopdf::Document, arr: Option<lopdf::Object>, ft0: Option<Vec<u8>>, depth: usize, out: &mut Vec<(Option<u32>, lopdf::Dictionary)>) {
        let Some(lopdf::Object::Array(a)) = arr else { return };
        if depth > 20 {
            return;
        }
        let deref = |o: &lopdf::Object| doc.dereference(o).ok().map(|(_, o)| o.clone());
        for x in &a {
            let Some(lopdf::Object::Dictionary(d)) = deref(x) else { continue };
            let ft = d.get(b"FT").ok().and_then(|f| f.as_name().ok()).map(|n| n.to_vec()).or_else(|| ft0.clone());
            if ft.as_deref() == Some(b"Sig") {
                if let Ok(v) = d.get(b"V") {
                    if let Some(lopdf::Object::Dictionary(vd)) = deref(v) {
                        out.push((v.as_reference().ok().map(|r| r.0), vd));
                    }
                }
            }
            walk(doc, d.get(b"Kids").ok().and_then(deref), ft, depth + 1, out);
        }
    }
    let form = cat.and_then(|c| c.get(b"AcroForm").ok()).and_then(deref);
    let flds = form.as_ref().and_then(|f| f.as_dict().ok()).and_then(|f| f.get(b"Fields").ok()).and_then(deref);
    walk(doc, flds, None, 0, &mut fields);
    View { doc_mdp, fields }
}

fn record_from_lib(obj_num: Option<u32>, d: &lopdf::Dictionary, doc: &lopdf::Document) -> Rec {
    use lopdf::Object;
    let g = |k: &[u8]| d.get(k).ok().and_then(|o| doc.dereference(o).ok().map(|(_, o)| o.clone()));
    let name = |k: &[u8]| g(k).and_then(|o| o.as_name().ok().map(|n| String::from_utf8_lossy(n).into_owned()));
    let txt = |k: &[u8]| match g(k) {
        Some(Object::String(s, _)) => Some(pdfobj::text_bytes(&s)),
        _ => None,
    };
    let mut rec = Rec {
        obj_num,
        byte_range: match g(b"ByteRange") {
            Some(Object::Array(a)) => Some(
                a.iter()
                    .map(|x| match doc.dereference(x).ok().map(|(_, o)| o) {
                        Some(Object::Integer(i)) => *i as f64,
                        Some(Object::Real(r)) => *r as f64,
                        _ => f64::NAN,
                    })
                    .collect(),
            ),
            _ => None,
        },
        contents: match g(b"Contents") {
            Some(Object::String(s, _)) => Some(s),
            _ => None,
        },
        sub_filter: name(b"SubFilter"),
        m: txt(b"M"),
        reason: txt(b"Reason"),
        location: txt(b"Location"),
        name: txt(b"Name"),
        ..Default::default()
    };
    if let Some(Object::Array(refs)) = g(b"Reference") {
        for r in &refs {
            let Some(Object::Dictionary(rd)) = doc.dereference(r).ok().map(|(_, o)| o.clone()) else { continue };
            if rd.get(b"TransformMethod").ok().and_then(|m| m.as_name().ok()) != Some(b"DocMDP") {
                continue;
            }
            let p = rd.get(b"TransformParams").ok().and_then(|t| doc.dereference(t).ok()).and_then(|(_, t)| t.as_dict().ok()).and_then(|t| t.get(b"P").ok()).and_then(|p| p.as_i64().ok());
            rec.doc_mdp = Some(p.unwrap_or(2));
        }
    }
    rec
}

/* ---------------- checking ---------------- */

fn check_record(buf: &[u8], rec: &Rec, view: Option<&View>, o: &VerifyOptions) -> (SignatureInfo, usize) {
    let mut info = SignatureInfo {
        name: rec.name.clone().unwrap_or_default(),
        signed_at: rec.m.as_deref().and_then(crate::time::pdf_date),
        reason: rec.reason.clone().filter(|s| !s.is_empty()),
        location: rec.location.clone().filter(|s| !s.is_empty()),
        ..Default::default()
    };
    let mut end = 0usize;
    let r: std::result::Result<(), String> = (|| {
        if let Some(e) = &rec.error {
            return Err(e.clone());
        }
        let br = rec.byte_range.as_ref().ok_or("bad /ByteRange")?;
        if br.len() != 4 || !br.iter().all(|x| x.is_finite() && *x >= 0.0 && x.fract() == 0.0 && *x < 9.0e15) {
            return Err("bad /ByteRange".into());
        }
        let br: Vec<usize> = br.iter().map(|x| *x as usize).collect();
        if br[0] != 0 || br[1] < 1 || br[2] < br[1] + 2 || br[2] + br[3] > buf.len() {
            return Err("/ByteRange does not fit the file".into());
        }
        end = br[2] + br[3];
        let contents = rec.contents.as_ref().ok_or("no /Contents")?;
        match rec.contents_span {
            Some((s, e)) => {
                if s != br[1] || e != br[2] {
                    return Err("/Contents is not where /ByteRange leaves its gap".into());
                }
            }
            None => {
                let gap: Vec<u8> = buf[br[1]..br[2]].iter().copied().filter(|&c| !matches!(c, 0 | 9 | 10 | 12 | 13 | 32)).collect();
                let ok = gap.len() >= 2
                    && gap[0] == b'<'
                    && gap[gap.len() - 1] == b'>'
                    && gap[1..gap.len() - 1].iter().all(u8::is_ascii_hexdigit)
                    && gap[1..gap.len() - 1].chunks_exact(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect::<Vec<u8>>() == *contents;
                if !ok {
                    return Err("/Contents is not where /ByteRange leaves its gap".into());
                }
            }
        }
        info.covers_whole_file = end == buf.len() || buf[end..].iter().all(|&c| is_ws(c));
        let v = if rec.sub_filter.as_deref() == Some("adbe.x509.rsa_sha1") {
            verify_x509_sha1(contents, buf, &br, &rec.certs)?
        } else {
            verify_cms(contents, buf, &br, rec.sub_filter.as_deref())?
        };
        info.digest_ok = v.digest_ok;
        info.signature_ok = v.signature_ok;
        if v.signed_at.is_some() {
            info.signed_at = v.signed_at;
        }
        if !v.signer.name.is_empty() {
            info.name = v.signer.name.clone();
        }
        info.org = v.signer.org.clone();
        info.fingerprint = v.signer.fingerprint.clone();
        info.self_signed = v.signer.is_self_signed();
        info.mine = o.my_fingerprint.as_deref().map(|m| !m.is_empty() && m == v.signer.fingerprint).unwrap_or(false);
        if !info.digest_ok {
            info.error = Some("the covered bytes don't match the signed digest".into());
        } else if !info.signature_ok {
            info.error = Some("the signature doesn't verify with the signer's certificate".into());
        }
        Ok(())
    })();
    if let Err(m) = r {
        info.digest_ok = false;
        info.signature_ok = false;
        let m = m.trim_start_matches("asn1: ").trim_start_matches("pdf: ");
        info.error = Some(m.chars().take(200).collect());
    }
    // certification: DocMDP transform on the signature and the catalog's /Perms pointing at it
    if let Some(p) = rec.doc_mdp {
        info.certify = match view {
            None => true,
            Some(v) => v.doc_mdp == DocMdpRef::Direct || (rec.obj_num.is_some() && v.doc_mdp == DocMdpRef::Obj(rec.obj_num.unwrap())),
        };
        info.doc_mdp = Some(p);
    }
    // 1.3: a fingerprint saved as trusted reads with that label (only when the signature checks out)
    if info.digest_ok && info.signature_ok && !info.mine && !info.fingerprint.is_empty() {
        let k = fp_key(&info.fingerprint);
        info.trusted = o.trusted.iter().find(|(fp, _)| fp_key(fp) == k).map(|(_, l)| l.clone());
    }
    (info, end)
}

/// Verifies every signature in a PDF.
pub fn verify_pdf(buf: &[u8], o: &VerifyOptions) -> Result<VerifyReport> {
    if buf.len() > MAX_PDF_BYTES {
        return err(Reason::TooBig, "PDFs over 300 MB can't be checked");
    }
    let resolver = Resolver::new(buf);
    let raw = scan_raw(buf);
    let mut recs: Vec<Rec> = raw.iter().map(|e| record_from_raw(e, &resolver)).collect();
    let mut view = None;
    let mut notice = false;
    let header = pdfobj::find_all(buf, b"%PDF-").next();
    if header.map(|h| h < 1024).unwrap_or(false) {
        if let Ok(doc) = crate::sign::lopdf_load(buf) {
            let v = form_view(&doc);
            let known: std::collections::HashSet<u32> = recs.iter().filter_map(|r| r.obj_num).collect();
            for (n, d) in &v.fields {
                if n.map(|n| known.contains(&n)).unwrap_or(false) {
                    continue;
                }
                // a signature the raw scan didn't see (e.g. its dictionary was rewritten into an object stream)
                recs.push(record_from_lib(*n, d, &doc));
            }
            notice = crate::xmp::metadata_of(&doc).map(|x| crate::xmp::ai_notice_in(&x)).unwrap_or(false);
            view = Some(v);
        }
    }
    let mut checked: Vec<(SignatureInfo, usize)> = recs.iter().map(|r| check_record(buf, r, view.as_ref(), o)).collect();
    checked.sort_by_key(|c| c.1);
    let signatures: Vec<SignatureInfo> = checked.into_iter().map(|c| c.0).collect();
    let status = if signatures.is_empty() {
        Status::None
    } else if signatures.iter().any(|s| !s.digest_ok || !s.signature_ok) {
        Status::Invalid
    } else if !signatures.last().unwrap().covers_whole_file {
        Status::Modified
    } else if signatures.iter().any(|s| s.doc_mdp == Some(1) && !s.covers_whole_file) {
        // a seal that permits no changes (DocMDP P=1 in its own signed /Reference) is broken by anything added
        // later, even another signature. Its own /Reference decides, not the latest catalog: a later update can
        // drop the catalog's /Perms, and that must not turn the seal into one that allows changes.
        Status::Modified
    } else {
        Status::Intact
    };
    let ai_notice = notice.then_some(match status {
        Status::Intact => AiNotice::Covered,
        Status::None => AiNotice::Unsealed,
        _ => AiNotice::Changed,
    });
    Ok(VerifyReport { status, signatures, ai_notice })
}
