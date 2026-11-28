//! Sealer identity crypto (port of pki.js `createSelfSigned`, `checkKeyPair`): an RSA-2048 key and a
//! self-signed X.509 certificate laid out the way node-forge writes it for the current app.

use crate::cert::{CertInfo, MARKER, MARKER_OID};
use crate::der;
use crate::error::{Reason, Result, SealError};
use crate::keys::{PrivKey, PubKey, OID_SHA256_RSA};
use rand::RngCore;
use sha1::{Digest, Sha1};

const ADOBE_DOC_SIGNING: &str = "1.2.840.113583.1.1.5";
const EMAIL_PROTECTION: &str = "1.3.6.1.5.5.7.3.4";
const VALID_YEARS: i64 = 10;

fn ext(oid: &str, critical: bool, value: &[u8]) -> Vec<u8> {
    if critical {
        der::seq(&[&der::oid(oid), &der::bool_true(), &der::octet(value)])
    } else {
        der::seq(&[&der::oid(oid), &der::octet(value)])
    }
}

fn name(org: Option<&str>, cn: &str, email: Option<&str>) -> Vec<u8> {
    let atv = |oid: &str, v: Vec<u8>| der::set(&[&der::seq(&[&der::oid(oid), &v])]);
    let mut rdns: Vec<Vec<u8>> = Vec::new();
    if let Some(o) = org {
        rdns.push(atv(crate::cert::OID_O, der::utf8(o)));
    }
    rdns.push(atv(crate::cert::OID_CN, der::utf8(cn)));
    if let Some(e) = email {
        rdns.push(atv(crate::cert::OID_EMAIL, der::ia5(e)));
    }
    let refs: Vec<&[u8]> = rdns.iter().map(|v| v.as_slice()).collect();
    der::seq(&refs)
}

/// A new identity: (PKCS#8 key DER, certificate DER).
pub struct NewIdentity {
    pub key: PrivKey,
    pub key_der: Vec<u8>,
    pub cert_der: Vec<u8>,
}

/// RSA-2048 key + self-signed X.509 (O/CN/emailAddress, digitalSignature+nonRepudiation, 10 years).
pub fn create_self_signed(cn: &str, org: Option<&str>, email: Option<&str>) -> Result<NewIdentity> {
    let key = PrivKey::generate_rsa2048()?;
    let now = crate::time::now_ms();
    create_self_signed_with(key, cn, org, email, now)
}

pub(crate) fn create_self_signed_with(key: PrivKey, cn: &str, org: Option<&str>, email: Option<&str>, now: i64) -> Result<NewIdentity> {
    let io = |m: &str| SealError::new(Reason::Io, m.to_string());
    let spki = key.public().to_spki();
    // the RSAPublicKey inside the SubjectPublicKeyInfo's BIT STRING (forge's subjectKeyIdentifier input)
    let spki_node = der::read(&spki).map_err(|e| io(&e.to_string()))?;
    let bits = spki_node.children().map_err(|e| io(&e.to_string()))?[1].value()[1..].to_vec();
    let ski = Sha1::digest(&bits);

    let mut serial = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut serial);
    serial[0] = (serial[0] & 0x3f) | 0x40; // positive, no leading zero

    let not_before = (now - 5 * 60 * 1000).div_euclid(1000) * 1000;
    let (y, mo, d, h, mi, s) = crate::time::parts(not_before);
    let not_after = crate::time::utc_ms(y + VALID_YEARS, mo, d, h, mi, s);

    let subject = name(org, cn, email);
    let mut exts = vec![
        ext("2.5.29.19", false, &der::seq(&[])),
        ext("2.5.29.15", true, &[0x03, 0x02, 0x06, 0xc0]),
        ext("2.5.29.37", false, &der::seq(&[&der::oid(EMAIL_PROTECTION), &der::oid(ADOBE_DOC_SIGNING)])),
        ext(crate::cert::OID_SKI, false, &der::octet(&ski)),
        ext(MARKER_OID, false, &der::ia5(MARKER)),
    ];
    if let Some(e) = email {
        exts.push(ext(crate::cert::OID_SAN, false, &der::seq(&[&der::tlv(0x81, e.as_bytes())])));
    }
    let ext_refs: Vec<&[u8]> = exts.iter().map(|v| v.as_slice()).collect();
    let alg = der::seq(&[&der::oid(OID_SHA256_RSA), &der::nul()]);
    let tbs = der::seq(&[
        &der::ctx(0, &[&der::int(2)]),
        &der::int_bytes(&serial),
        &alg,
        &subject,
        &der::seq(&[&crate::time::asn1_validity(not_before), &crate::time::asn1_validity(not_after)]),
        &subject,
        &spki,
        &der::ctx(3, &[&der::seq(&ext_refs)]),
    ]);
    if !matches!(key, PrivKey::Rsa(_)) {
        return Err(io("self-signed certificates are made with RSA keys"));
    }
    let sig = key.sign_sha256(&tbs)?;
    let cert_der = der::seq(&[&tbs, &alg, &der::bit_string(&sig)]);
    // sanity: the certificate verifies with its own key
    let ci = CertInfo::parse(&cert_der)?;
    if !ci.is_self_signed() {
        return Err(io("certificate self-check failed"));
    }
    let key_der = key.to_pkcs8();
    Ok(NewIdentity { key, key_der, cert_der })
}

/// Checks that a private key can seal and belongs to the certificate (pki.js `checkKeyPair`).
pub fn check_key_pair(key: &PrivKey, cert_der: &[u8]) -> Result<bool> {
    let ci = CertInfo::parse(cert_der)?;
    let Ok(cert_pub) = PubKey::from_spki(&ci.spki_raw) else { return Ok(false) };
    Ok(cert_pub == key.public())
}
