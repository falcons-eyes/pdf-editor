//! X.509 certificate parsing (port of pdfsig.js `certInfo`, `fingerprintOf`, `isSelfSigned` and
//! pki.js `describeCert`), keeping the raw DER where it matters.

use crate::der;
use crate::error::{err, Reason, Result};
use crate::keys::{verify_signature, PubKey};
use sha2::{Digest, Sha256};

pub const OID_CN: &str = "2.5.4.3";
pub const OID_O: &str = "2.5.4.10";
pub const OID_EMAIL: &str = "1.2.840.113549.1.9.1";
pub const OID_SAN: &str = "2.5.29.17";
pub const OID_SKI: &str = "2.5.29.14";
/// Netscape comment: marks certificates this app made
pub const MARKER_OID: &str = "2.16.840.1.113730.1.13";
pub const MARKER: &str = "Sealworks seal";
/// also certificates made before the rename
pub const MARKERS: [&str; 3] = [MARKER, "Sealmark seal", "PDF Editor seal"];

/// "XXXX XXXX ..." = SHA-256 of the certificate DER, upper-case hex in groups of four
pub fn fingerprint_of(cert_der: &[u8]) -> String {
    let h = Sha256::digest(cert_der);
    let hex: String = h.iter().map(|b| format!("{b:02X}")).collect();
    hex.as_bytes().chunks(4).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join(" ")
}

/// The page's `fpKey`: hex digits only, upper case (to compare fingerprints however they're spaced)
pub fn fp_key(fp: &str) -> String {
    fp.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_uppercase()
}

#[derive(Debug, Clone)]
pub struct CertInfo {
    pub der: Vec<u8>,
    pub serial_raw: Vec<u8>,
    pub issuer_raw: Vec<u8>,
    pub subject_raw: Vec<u8>,
    pub spki_raw: Vec<u8>,
    pub name: String,
    pub org: Option<String>,
    pub email: Option<String>,
    pub not_before: Option<i64>,
    pub not_after: Option<i64>,
    /// (OID, extnValue contents) in certificate order
    pub extensions: Vec<(String, Vec<u8>)>,
    pub fingerprint: String,
    tbs_raw: Vec<u8>,
    sig_alg_raw: Vec<u8>,
    signature: Vec<u8>,
}

fn name_attrs(n: &der::Node) -> der::R<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    for rdn in n.children()? {
        for atv in rdn.children()? {
            let p = atv.children()?;
            if p.len() < 2 {
                continue;
            }
            let k = p[0].oid()?;
            if !out.iter().any(|(kk, _)| *kk == k) {
                out.push((k, p[1].text()));
            }
        }
    }
    Ok(out)
}

impl CertInfo {
    pub fn parse(cert_der: &[u8]) -> Result<CertInfo> {
        Self::parse_inner(cert_der).map_err(|e| crate::error::SealError::new(Reason::BadCert, e.to_string()))
    }

    fn parse_inner(cert_der: &[u8]) -> der::R<CertInfo> {
        let top = der::read(cert_der)?;
        if top.end != cert_der.len() {
            return Err(der::Asn1Error("trailing bytes after the certificate".into()));
        }
        let parts = top.children()?;
        if parts.len() < 3 {
            return Err(der::Asn1Error("not a certificate".into()));
        }
        let tbs = &parts[0];
        let f = tbs.children()?;
        let i = if f.first().map(|n| n.is_ctx(0)).unwrap_or(false) { 1 } else { 0 };
        if f.len() < i + 6 {
            return Err(der::Asn1Error("certificate too short".into()));
        }
        let (serial, issuer, validity, subject, spki) = (&f[i], &f[i + 2], &f[i + 3], &f[i + 4], &f[i + 5]);
        let v = validity.children()?;
        if v.len() < 2 {
            return Err(der::Asn1Error("bad validity".into()));
        }
        let mut exts = Vec::new();
        for x in &f[i + 6..] {
            if !x.is_ctx(3) {
                continue;
            }
            for e in x.children()?.first().ok_or(der::Asn1Error("bad extensions".into()))?.children()? {
                let p = e.children()?;
                if p.len() < 2 {
                    continue;
                }
                exts.push((p[0].oid()?, p[p.len() - 1].octets()?));
            }
        }
        let subj = name_attrs(subject)?;
        let get = |k: &str| subj.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.clone());
        let mut email = get(OID_EMAIL);
        if email.is_none() {
            if let Some((_, san)) = exts.iter().find(|(o, _)| o == OID_SAN) {
                if let Ok(n) = der::read(san) {
                    if let Ok(c) = n.children() {
                        if let Some(g) = c.iter().find(|g| g.is_ctx(1)) {
                            email = Some(g.value().iter().map(|&b| b as char).collect());
                        }
                    }
                }
            }
        }
        let name = get(OID_CN).filter(|s| !s.is_empty()).or_else(|| get(OID_O)).unwrap_or_default();
        Ok(CertInfo {
            der: cert_der.to_vec(),
            serial_raw: serial.raw().to_vec(),
            issuer_raw: issuer.raw().to_vec(),
            subject_raw: subject.raw().to_vec(),
            spki_raw: spki.raw().to_vec(),
            name,
            org: get(OID_O),
            email,
            not_before: v[0].time(),
            not_after: v[1].time(),
            extensions: exts,
            fingerprint: fingerprint_of(cert_der),
            tbs_raw: tbs.raw().to_vec(),
            sig_alg_raw: parts[1].raw().to_vec(),
            signature: {
                let s = parts[2].value();
                if s.is_empty() { Vec::new() } else { s[1..].to_vec() }
            },
        })
    }

    pub fn extension(&self, oid: &str) -> Option<&[u8]> {
        self.extensions.iter().find(|(o, _)| o == oid).map(|(_, v)| v.as_slice())
    }

    /// serial number contents (no tag/length)
    pub fn serial_value(&self) -> Vec<u8> {
        der::read(&self.serial_raw).map(|n| n.value().to_vec()).unwrap_or_default()
    }

    pub fn public_key(&self) -> std::result::Result<PubKey, String> {
        PubKey::from_spki(&self.spki_raw)
    }

    /// signed by its own key (and issuer == subject)
    pub fn is_self_signed(&self) -> bool {
        if self.subject_raw != self.issuer_raw {
            return false;
        }
        self.signed_by(&self.spki_raw)
    }

    /// the certificate's signature verifies with the public key in `spki`
    pub fn signed_by(&self, spki: &[u8]) -> bool {
        let Ok(key) = PubKey::from_spki(spki) else { return false };
        let Ok(alg) = der::read(&self.sig_alg_raw) else { return false };
        let Ok(a) = alg.children() else { return false };
        let Some(oid) = a.first().and_then(|n| n.oid().ok()) else { return false };
        verify_signature(&oid, a.get(1), None, &key, &[&self.tbs_raw], &self.signature).unwrap_or(false)
    }
}

/// Public description of a certificate (pki.js `describeCert`)
#[derive(Debug, Clone)]
pub struct CertDescription {
    pub info: CertInfo,
    /// carries this app's marker and is self-signed
    pub ours: bool,
    pub self_signed: bool,
}

pub fn describe_cert(cert_der: &[u8]) -> Result<CertDescription> {
    let info = CertInfo::parse(cert_der)?;
    let mut marker = false;
    if let Some(m) = info.extension(MARKER_OID) {
        if let Ok(n) = der::read(m) {
            let s: String = n.value().iter().map(|&b| b as char).collect();
            marker = MARKERS.contains(&s.as_str());
        }
    }
    let self_signed = info.is_self_signed();
    Ok(CertDescription { ours: marker && self_signed, self_signed, info })
}

/// PEM "CERTIFICATE" blocks -> DER (seal.js `dersOf`)
pub fn ders_of(pem: &str) -> Vec<Vec<u8>> {
    use base64::Engine;
    let mut out = Vec::new();
    let mut rest = pem;
    const B: &str = "-----BEGIN CERTIFICATE-----";
    const E: &str = "-----END CERTIFICATE-----";
    while let Some(s) = rest.find(B) {
        let after = &rest[s + B.len()..];
        let Some(e) = after.find(E) else { break };
        let body: String = after[..e].chars().filter(|c| !c.is_whitespace()).collect();
        if let Ok(d) = base64::engine::general_purpose::STANDARD.decode(body) {
            out.push(d);
        }
        rest = &after[e + E.len()..];
    }
    out
}

/// DER -> PEM with 64-character lines (seal.js `pemOf`)
pub fn pem_of(d: &[u8]) -> String {
    use base64::Engine;
    let b = base64::engine::general_purpose::STANDARD.encode(d);
    let lines: Vec<&str> = b.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap()).collect();
    format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n", lines.join("\n"))
}

pub(crate) fn check_not_expired(info: &CertInfo) -> Result<()> {
    if let Some(na) = info.not_after {
        if na < crate::time::now_ms() {
            return err(Reason::CertExpired, format!("the certificate expired on {}", crate::time::iso_date(na)));
        }
    }
    Ok(())
}
