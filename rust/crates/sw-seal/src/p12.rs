//! PKCS#12 (.p12/.pfx) export and import over our own DER code (port of pki.js `exportP12`/`importP12`).
//!
//! Export writes what node-forge writes for the current app: the key in a pkcs8ShroudedKeyBag
//! (pbeWithSHAAnd3-KeyTripleDES-CBC, 10000 iterations), certificates in a plain SafeContents and an
//! HMAC-SHA1 MAC: the combination macOS Keychain, Windows and Acrobat all import.
//! Import reads legacy (RC2-40/128, 2/3-key 3DES) and PBES2 (PBKDF2 + AES-CBC/3DES) encryption,
//! SHA-1/SHA-2 MACs and PBMAC1, RSA and EC keys.

use crate::cert::CertInfo;
use crate::der::{self, Node};
use crate::error::{err, Reason, Result, SealError};
use crate::keys::{HashAlg, PrivKey};
use crate::pki::check_key_pair;
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyInit, KeyIvInit};
use hmac::{Hmac, Mac};
use rand::RngCore;
use sha1::Sha1;
use sha2::{Sha224, Sha256, Sha384, Sha512};

const OID_DATA: &str = "1.2.840.113549.1.7.1";
const OID_ENCRYPTED_DATA: &str = "1.2.840.113549.1.7.6";
const OID_KEY_BAG: &str = "1.2.840.113549.1.12.10.1.1";
const OID_SHROUDED_KEY_BAG: &str = "1.2.840.113549.1.12.10.1.2";
const OID_CERT_BAG: &str = "1.2.840.113549.1.12.10.1.3";
const OID_SAFE_CONTENTS_BAG: &str = "1.2.840.113549.1.12.10.1.6";
const OID_X509_CERT: &str = "1.2.840.113549.1.9.22.1";
const OID_LOCAL_KEY_ID: &str = "1.2.840.113549.1.9.21";
const OID_FRIENDLY_NAME: &str = "1.2.840.113549.1.9.20";
const OID_SHA1: &str = "1.3.14.3.2.26";
const OID_PBE_SHA_3DES3: &str = "1.2.840.113549.1.12.1.3";
const OID_PBE_SHA_3DES2: &str = "1.2.840.113549.1.12.1.4";
const OID_PBE_SHA_RC2_128: &str = "1.2.840.113549.1.12.1.5";
const OID_PBE_SHA_RC2_40: &str = "1.2.840.113549.1.12.1.6";
const OID_PBES2: &str = "1.2.840.113549.1.5.13";
const OID_PBKDF2: &str = "1.2.840.113549.1.5.12";
const OID_PBMAC1: &str = "1.2.840.113549.1.5.14";

const ITERATIONS: u64 = 10000;

/* ---------------- primitives ---------------- */

fn hmac(alg: HashAlg, key: &[u8], data: &[u8]) -> Vec<u8> {
    fn go<M: Mac + KeyInit>(key: &[u8], data: &[u8]) -> Vec<u8> {
        let mut m = <M as Mac>::new_from_slice(key).expect("hmac takes any key length");
        m.update(data);
        m.finalize().into_bytes().to_vec()
    }
    match alg {
        HashAlg::Sha1 => go::<Hmac<Sha1>>(key, data),
        HashAlg::Sha224 => go::<Hmac<Sha224>>(key, data),
        HashAlg::Sha256 => go::<Hmac<Sha256>>(key, data),
        HashAlg::Sha384 => go::<Hmac<Sha384>>(key, data),
        HashAlg::Sha512 => go::<Hmac<Sha512>>(key, data),
    }
}

fn pbkdf2(alg: HashAlg, pw: &[u8], salt: &[u8], iters: u32, n: usize) -> Vec<u8> {
    let mut out = vec![0u8; n];
    match alg {
        HashAlg::Sha1 => pbkdf2::pbkdf2_hmac::<Sha1>(pw, salt, iters, &mut out),
        HashAlg::Sha224 => pbkdf2::pbkdf2_hmac::<Sha224>(pw, salt, iters, &mut out),
        HashAlg::Sha256 => pbkdf2::pbkdf2_hmac::<Sha256>(pw, salt, iters, &mut out),
        HashAlg::Sha384 => pbkdf2::pbkdf2_hmac::<Sha384>(pw, salt, iters, &mut out),
        HashAlg::Sha512 => pbkdf2::pbkdf2_hmac::<Sha512>(pw, salt, iters, &mut out),
    }
    out
}

/// PKCS#12 password: BMPString with a two-byte terminator; `None` = no password (empty bytes)
fn bmp_password(pw: Option<&str>) -> Vec<u8> {
    match pw {
        None => Vec::new(),
        Some(p) => {
            let mut v: Vec<u8> = p.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
            v.extend([0, 0]);
            v
        }
    }
}

/// RFC 7292 appendix B.2 key derivation
pub(crate) fn pkcs12_kdf(alg: HashAlg, pw: &[u8], salt: &[u8], id: u8, iters: u64, n: usize) -> Vec<u8> {
    let u = alg.digest(b"").len();
    let v = if matches!(alg, HashAlg::Sha384 | HashAlg::Sha512) { 128 } else { 64 };
    let fill = |s: &[u8]| -> Vec<u8> {
        if s.is_empty() {
            return Vec::new();
        }
        let len = v * s.len().div_ceil(v);
        (0..len).map(|i| s[i % s.len()]).collect()
    };
    let d = vec![id; v];
    let mut i_buf = fill(salt);
    i_buf.extend(fill(pw));
    let c = n.div_ceil(u);
    let mut out = Vec::with_capacity(c * u);
    for _ in 0..c {
        let mut a = alg.digest_parts(&[&d, &i_buf]);
        for _ in 1..iters.max(1) {
            a = alg.digest(&a);
        }
        let b: Vec<u8> = (0..v).map(|k| a[k % u]).collect();
        for chunk in i_buf.chunks_mut(v) {
            let mut carry = 1u16;
            for k in (0..v).rev() {
                let s = chunk[k] as u16 + b[k] as u16 + carry;
                chunk[k] = s as u8;
                carry = s >> 8;
            }
        }
        out.extend_from_slice(&a);
    }
    out.truncate(n);
    out
}

fn cbc_decrypt<C: BlockDecryptMut + cbc::cipher::BlockCipher + Clone>(c: C, iv: &[u8], data: &[u8]) -> Option<Vec<u8>>
where
    cbc::Decryptor<C>: cbc::cipher::InnerIvInit<Inner = C>,
{
    use cbc::cipher::InnerIvInit;
    let d = cbc::Decryptor::<C>::inner_iv_slice_init(c, iv).ok()?;
    d.decrypt_padded_vec_mut::<Pkcs7>(data).ok()
}

#[derive(Debug)]
enum Fail {
    Password,
    Unsupported(String),
    Bad(String),
}

impl From<der::Asn1Error> for Fail {
    fn from(e: der::Asn1Error) -> Self {
        Fail::Bad(e.to_string())
    }
}

fn alg_parts<'a>(n: &Node<'a>) -> std::result::Result<(String, Option<Node<'a>>), Fail> {
    let c = n.children()?;
    let oid = c.first().ok_or(Fail::Bad("empty AlgorithmIdentifier".into()))?.oid()?;
    Ok((oid, c.get(1).copied()))
}

/// Decrypts with a PKCS#12 PBE or PBES2 algorithm identifier.
fn pbe_decrypt(alg: &Node, pw: Option<&str>, data: &[u8]) -> std::result::Result<Vec<u8>, Fail> {
    let (oid, params) = alg_parts(alg)?;
    let params = params.ok_or(Fail::Bad("PBE parameters missing".into()))?;
    let p = params.children()?;
    if oid == OID_PBES2 {
        let kdf = p.first().ok_or(Fail::Bad("PBES2 kdf".into()))?;
        let enc = p.get(1).ok_or(Fail::Bad("PBES2 scheme".into()))?;
        let (kdf_oid, kdf_params) = alg_parts(kdf)?;
        if kdf_oid != OID_PBKDF2 {
            return Err(Fail::Unsupported(format!("key derivation {kdf_oid} is not supported")));
        }
        let kp = kdf_params.ok_or(Fail::Bad("PBKDF2 parameters".into()))?.children()?;
        let salt = kp.first().ok_or(Fail::Bad("PBKDF2 salt".into()))?.octets()?;
        let iters = kp.get(1).and_then(|n| n.uint()).ok_or(Fail::Bad("PBKDF2 iterations".into()))?;
        let mut key_len = None;
        let mut prf = HashAlg::Sha1;
        for n in kp.iter().skip(2) {
            if n.is_univ(2) {
                key_len = n.uint().map(|v| v as usize);
            } else if n.is_univ(16) {
                let (po, _) = alg_parts(n)?;
                prf = match po.as_str() {
                    "1.2.840.113549.2.7" => HashAlg::Sha1,
                    "1.2.840.113549.2.8" => HashAlg::Sha224,
                    "1.2.840.113549.2.9" => HashAlg::Sha256,
                    "1.2.840.113549.2.10" => HashAlg::Sha384,
                    "1.2.840.113549.2.11" => HashAlg::Sha512,
                    o => return Err(Fail::Unsupported(format!("PBKDF2 PRF {o} is not supported"))),
                };
            }
        }
        if iters > 10_000_000 {
            return Err(Fail::Bad("too many iterations".into()));
        }
        let (enc_oid, enc_params) = alg_parts(enc)?;
        let iv = enc_params.ok_or(Fail::Bad("cipher IV".into()))?.octets()?;
        // PBES2 takes the password as UTF-8, like OpenSSL
        let pwb = pw.unwrap_or("").as_bytes();
        let out = match enc_oid.as_str() {
            "2.16.840.1.101.3.4.1.2" => {
                let k = pbkdf2(prf, pwb, &salt, iters as u32, key_len.unwrap_or(16));
                aes::Aes128::new_from_slice(&k).ok().and_then(|c| cbc_decrypt(c, &iv, data))
            }
            "2.16.840.1.101.3.4.1.22" => {
                let k = pbkdf2(prf, pwb, &salt, iters as u32, key_len.unwrap_or(24));
                aes::Aes192::new_from_slice(&k).ok().and_then(|c| cbc_decrypt(c, &iv, data))
            }
            "2.16.840.1.101.3.4.1.42" => {
                let k = pbkdf2(prf, pwb, &salt, iters as u32, key_len.unwrap_or(32));
                aes::Aes256::new_from_slice(&k).ok().and_then(|c| cbc_decrypt(c, &iv, data))
            }
            "1.2.840.113549.3.7" => {
                let k = pbkdf2(prf, pwb, &salt, iters as u32, 24);
                des::TdesEde3::new_from_slice(&k).ok().and_then(|c| cbc_decrypt(c, &iv, data))
            }
            o => return Err(Fail::Unsupported(format!("cipher {o} is not supported"))),
        };
        return out.ok_or(Fail::Password);
    }
    // PKCS#12 PBE: params = SEQ { salt, iterations }
    let salt = p.first().ok_or(Fail::Bad("PBE salt".into()))?.octets()?;
    let iters = p.get(1).and_then(|n| n.uint()).unwrap_or(1);
    if iters > 10_000_000 {
        return Err(Fail::Bad("too many iterations".into()));
    }
    let pwb = bmp_password(pw);
    let kdf = |id: u8, n: usize| pkcs12_kdf(HashAlg::Sha1, &pwb, &salt, id, iters, n);
    let out = match oid.as_str() {
        OID_PBE_SHA_3DES3 => des::TdesEde3::new_from_slice(&kdf(1, 24)).ok().and_then(|c| cbc_decrypt(c, &kdf(2, 8), data)),
        OID_PBE_SHA_3DES2 => des::TdesEde2::new_from_slice(&kdf(1, 16)).ok().and_then(|c| cbc_decrypt(c, &kdf(2, 8), data)),
        OID_PBE_SHA_RC2_128 => cbc_decrypt(rc2::Rc2::new_with_eff_key_len(&kdf(1, 16), 128), &kdf(2, 8), data),
        OID_PBE_SHA_RC2_40 => cbc_decrypt(rc2::Rc2::new_with_eff_key_len(&kdf(1, 5), 40), &kdf(2, 8), data),
        o => return Err(Fail::Unsupported(format!("encryption {o} is not supported"))),
    };
    out.ok_or(Fail::Password)
}

/* ---------------- import ---------------- */

/// What a .p12 holds: the key that matches a certificate, that certificate and up to 10 others.
#[derive(Debug, Clone)]
pub struct P12Contents {
    pub key: PrivKey,
    pub key_der: Vec<u8>,
    pub cert_der: Vec<u8>,
    pub chain_ders: Vec<Vec<u8>>,
}

/// Content of a ContentInfo of type data
fn data_content(ci: &Node) -> std::result::Result<Vec<u8>, Fail> {
    let c = ci.children()?;
    if c.first().map(|n| n.oid()).transpose()?.as_deref() != Some(OID_DATA) {
        return Err(Fail::Bad("not a data ContentInfo".into()));
    }
    let wrap = c.get(1).ok_or(Fail::Bad("empty data".into()))?;
    Ok(wrap.children()?.first().ok_or(Fail::Bad("empty data".into()))?.octets()?)
}

fn verify_mac(mac_data: &Node, auth_safe: &[u8], pw: Option<&str>) -> std::result::Result<bool, Fail> {
    let m = mac_data.children()?;
    let di = m.first().ok_or(Fail::Bad("MAC".into()))?.children()?;
    let (alg_oid, alg_params) = alg_parts(di.first().ok_or(Fail::Bad("MAC alg".into()))?)?;
    let digest = di.get(1).ok_or(Fail::Bad("MAC value".into()))?.octets()?;
    let salt = m.get(1).ok_or(Fail::Bad("MAC salt".into()))?.octets()?;
    let iters = m.get(2).and_then(|n| n.uint()).unwrap_or(1);
    if iters > 10_000_000 {
        return Err(Fail::Bad("too many iterations".into()));
    }
    if alg_oid == OID_PBMAC1 {
        // RFC 9579: PBKDF2 (UTF-8 password) + HMAC
        let p = alg_params.ok_or(Fail::Bad("PBMAC1 parameters".into()))?.children()?;
        let (kdf_oid, kdf_params) = alg_parts(p.first().ok_or(Fail::Bad("PBMAC1 kdf".into()))?)?;
        if kdf_oid != OID_PBKDF2 {
            return Err(Fail::Unsupported("PBMAC1 key derivation".into()));
        }
        let kp = kdf_params.ok_or(Fail::Bad("PBKDF2".into()))?.children()?;
        let ksalt = kp.first().ok_or(Fail::Bad("PBKDF2 salt".into()))?.octets()?;
        let kit = kp.get(1).and_then(|n| n.uint()).ok_or(Fail::Bad("PBKDF2 iterations".into()))?;
        let mut klen = None;
        let mut prf = HashAlg::Sha1;
        for n in kp.iter().skip(2) {
            if n.is_univ(2) {
                klen = n.uint().map(|v| v as usize);
            } else if n.is_univ(16) {
                prf = hmac_alg(&alg_parts(n)?.0).ok_or(Fail::Unsupported("PBKDF2 PRF".into()))?;
            }
        }
        let (scheme, _) = alg_parts(p.get(1).ok_or(Fail::Bad("PBMAC1 scheme".into()))?)?;
        let mac_hash = hmac_alg(&scheme).ok_or(Fail::Unsupported(format!("MAC {scheme} is not supported")))?;
        if kit > 10_000_000 {
            return Err(Fail::Bad("too many iterations".into()));
        }
        let key = pbkdf2(prf, pw.unwrap_or("").as_bytes(), &ksalt, kit as u32, klen.unwrap_or(mac_hash.digest(b"").len()));
        return Ok(hmac(mac_hash, &key, auth_safe) == digest);
    }
    let h = HashAlg::from_oid(&alg_oid).ok_or(Fail::Unsupported(format!("MAC digest {alg_oid} is not supported")))?;
    let key = pkcs12_kdf(h, &bmp_password(pw), &salt, 3, iters, h.digest(b"").len());
    Ok(hmac(h, &key, auth_safe) == digest)
}

fn hmac_alg(oid: &str) -> Option<HashAlg> {
    Some(match oid {
        "1.2.840.113549.2.7" => HashAlg::Sha1,
        "1.2.840.113549.2.8" => HashAlg::Sha224,
        "1.2.840.113549.2.9" => HashAlg::Sha256,
        "1.2.840.113549.2.10" => HashAlg::Sha384,
        "1.2.840.113549.2.11" => HashAlg::Sha512,
        _ => return None,
    })
}

fn collect_bags(safe_contents: &[u8], pw: Option<&str>, keys: &mut Vec<Vec<u8>>, certs: &mut Vec<Vec<u8>>, depth: usize) -> std::result::Result<(), Fail> {
    if depth > 4 {
        return Err(Fail::Bad("nested too deeply".into()));
    }
    let sc = der::read(safe_contents)?;
    for bag in sc.children()? {
        let b = bag.children()?;
        let Some(id) = b.first().and_then(|n| n.oid().ok()) else { continue };
        let Some(val) = b.get(1).and_then(|n| n.children().ok()).and_then(|c| c.first().copied()) else { continue };
        match id.as_str() {
            OID_KEY_BAG => keys.push(val.raw().to_vec()),
            OID_SHROUDED_KEY_BAG => {
                let e = val.children()?;
                let ct = e.get(1).ok_or(Fail::Bad("encrypted key".into()))?.octets()?;
                keys.push(pbe_decrypt(e.first().ok_or(Fail::Bad("key algorithm".into()))?, pw, &ct)?);
            }
            OID_CERT_BAG => {
                let c = val.children()?;
                if c.first().and_then(|n| n.oid().ok()).as_deref() != Some(OID_X509_CERT) {
                    continue;
                }
                if let Some(d) = c.get(1).and_then(|n| n.children().ok()).and_then(|v| v.first().and_then(|n| n.octets().ok())) {
                    if !certs.contains(&d) {
                        certs.push(d);
                    }
                }
            }
            OID_SAFE_CONTENTS_BAG => collect_bags(val.raw(), pw, keys, certs, depth + 1)?,
            _ => {}
        }
    }
    Ok(())
}

/// (PKCS#8 keys, certificates)
type Bags = (Vec<Vec<u8>>, Vec<Vec<u8>>);

fn read_p12(bytes: &[u8], pw: Option<&str>) -> std::result::Result<Bags, Fail> {
    let pfx = der::read(bytes)?;
    let f = pfx.children()?;
    if f.len() < 2 || !f[0].is_univ(2) {
        return Err(Fail::Bad("not a PFX".into()));
    }
    let auth_safe = data_content(&f[1])?;
    if let Some(mac) = f.get(2) {
        if !verify_mac(mac, &auth_safe, pw)? {
            return Err(Fail::Password);
        }
    }
    let mut keys = Vec::new();
    let mut certs = Vec::new();
    let as_node = der::read(&auth_safe)?;
    for ci in as_node.children()? {
        let c = ci.children()?;
        let ct = c.first().ok_or(Fail::Bad("ContentInfo".into()))?.oid()?;
        if ct == OID_DATA {
            collect_bags(&data_content(&ci)?, pw, &mut keys, &mut certs, 0)?;
        } else if ct == OID_ENCRYPTED_DATA {
            let ed = c.get(1).ok_or(Fail::Bad("EncryptedData".into()))?.children()?;
            let ed = ed.first().ok_or(Fail::Bad("EncryptedData".into()))?.children()?;
            let eci = ed.get(1).ok_or(Fail::Bad("EncryptedContentInfo".into()))?.children()?;
            let alg = eci.get(1).ok_or(Fail::Bad("content encryption".into()))?;
            let Some(enc) = eci.get(2) else { continue };
            let ct = enc.octets()?; // [0] IMPLICIT OCTET STRING, primitive or constructed
            let plain = pbe_decrypt(alg, pw, &ct)?;
            collect_bags(&plain, pw, &mut keys, &mut certs, 0)?;
        } else {
            return Err(Fail::Unsupported(format!("content type {ct} (public-key protected .p12) is not supported")));
        }
    }
    Ok((keys, certs))
}

/// Reads a .p12/.pfx (pki.js `importP12`): errors EPASSWORD (wrong password) or EINVAL.
pub fn import_p12(bytes: &[u8], password: &str) -> Result<P12Contents> {
    let candidates: Vec<Option<&str>> = if password.is_empty() { vec![Some(""), None] } else { vec![Some(password)] };
    let mut last = Fail::Bad("empty".into());
    let mut found = None;
    for pw in candidates {
        match read_p12(bytes, pw) {
            Ok(r) => {
                found = Some(r);
                break;
            }
            Err(e) => last = e,
        }
    }
    let Some((keys, certs)) = found else {
        return match last {
            Fail::Password => err(Reason::Password, "wrong password for this certificate file"),
            Fail::Unsupported(m) => err(Reason::NotP12, m),
            Fail::Bad(m) => err(Reason::NotP12, format!("can't read this .p12/.pfx file ({m})")),
        };
    };
    let keys: Vec<PrivKey> = keys
        .iter()
        .filter_map(|k| match PrivKey::from_pkcs8(k) {
            Ok(k) => Some(Ok(k)),
            Err(e) if e.reason == Reason::KeyType => Some(Err(e)),
            Err(_) => None,
        })
        .collect::<Result<Vec<_>>>()?;
    if keys.is_empty() {
        return err(Reason::P12Incomplete, "the file has no private key");
    }
    if certs.is_empty() {
        return err(Reason::P12Incomplete, "the file has no certificate");
    }
    for key in keys {
        let Some(cert) = certs.iter().find(|c| check_key_pair(&key, c).unwrap_or(false)) else { continue };
        return Ok(P12Contents {
            key_der: key.to_pkcs8(),
            key,
            cert_der: cert.clone(),
            chain_ders: certs.iter().filter(|c| *c != cert).take(10).cloned().collect(),
        });
    }
    err(Reason::P12Mismatch, "no certificate in the file matches its private key")
}

/* ---------------- export ---------------- */

fn data_ci(bytes: &[u8]) -> Vec<u8> {
    der::seq(&[&der::oid(OID_DATA), &der::ctx(0, &[&der::octet(bytes)])])
}

fn random(n: usize) -> Vec<u8> {
    let mut v = vec![0u8; n];
    rand::rngs::OsRng.fill_bytes(&mut v);
    v
}

/// PKCS#12 with the key in a pkcs8ShroudedKeyBag (pbeWithSHAAnd3-KeyTripleDES-CBC), certificates in a
/// plain SafeContents and an HMAC-SHA1 MAC, laid out as node-forge writes it for the current app.
pub fn export_p12(key_der: &[u8], cert_der: &[u8], chain_ders: &[Vec<u8>], password: &str, friendly_name: &str) -> Result<Vec<u8>> {
    if password.is_empty() {
        return err(Reason::NeedPassword, "a password is required");
    }
    use sha1::Digest;
    let local_key_id = Sha1::digest(cert_der);
    // forge writes the attribute SET in this order (not DER-sorted)
    let bag_attrs = der::tlv(
        0x31,
        &[
            der::seq(&[&der::oid(OID_LOCAL_KEY_ID), &der::tlv(0x31, &der::octet(&local_key_id))]),
            der::seq(&[&der::oid(OID_FRIENDLY_NAME), &der::tlv(0x31, &der::bmp(friendly_name))]),
        ]
        .concat(),
    );
    let cert_bag = |d: &[u8], attrs: Option<&[u8]>| {
        let inner = der::ctx(0, &[&der::seq(&[&der::oid(OID_X509_CERT), &der::ctx(0, &[&der::octet(d)])])]);
        match attrs {
            Some(a) => der::seq(&[&der::oid(OID_CERT_BAG), &inner, a]),
            None => der::seq(&[&der::oid(OID_CERT_BAG), &inner]),
        }
    };
    let mut bags = vec![cert_bag(cert_der, Some(&bag_attrs))];
    for c in chain_ders {
        bags.push(cert_bag(c, None));
    }
    let bag_refs: Vec<&[u8]> = bags.iter().map(|b| b.as_slice()).collect();
    let cert_safe = der::seq(&bag_refs);

    let pw = bmp_password(Some(password));
    let salt = random(8);
    let k = pkcs12_kdf(HashAlg::Sha1, &pw, &salt, 1, ITERATIONS, 24);
    let iv = pkcs12_kdf(HashAlg::Sha1, &pw, &salt, 2, ITERATIONS, 24);
    let enc = cbc::Encryptor::<des::TdesEde3>::new_from_slices(&k, &iv[..8])
        .map_err(|e| SealError::new(Reason::Io, e.to_string()))?
        .encrypt_padded_vec_mut::<Pkcs7>(key_der);
    let epki = der::seq(&[
        &der::seq(&[&der::oid(OID_PBE_SHA_3DES3), &der::seq(&[&der::octet(&salt), &der::int(ITERATIONS)])]),
        &der::octet(&enc),
    ]);
    let key_safe = der::seq(&[&der::seq(&[&der::oid(OID_SHROUDED_KEY_BAG), &der::ctx(0, &[&epki]), &bag_attrs])]);
    let auth_safe = der::seq(&[&data_ci(&cert_safe), &data_ci(&key_safe)]);
    let mac_salt = random(20);
    let mac_key = pkcs12_kdf(HashAlg::Sha1, &pw, &mac_salt, 3, ITERATIONS, 20);
    let mac = hmac(HashAlg::Sha1, &mac_key, &auth_safe);
    Ok(der::seq(&[
        &der::int(3),
        &data_ci(&auth_safe),
        &der::seq(&[
            &der::seq(&[&der::seq(&[&der::oid(OID_SHA1), &der::nul()]), &der::octet(&mac)]),
            &der::octet(&mac_salt),
            &der::int(ITERATIONS),
        ]),
    ]))
}

/// friendly name the app gives a backup: "<name> (Sealworks)"
pub fn friendly_name_for(info: &CertInfo, meta_name: Option<&str>) -> String {
    format!("{} (Sealworks)", meta_name.filter(|s| !s.is_empty()).unwrap_or(&info.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kdf_vector() {
        // RFC 7292-style vector (from OpenSSL's test suite): password "smeg", salt 0A58CF64530D823F, ID 1, 1 iteration, 24 bytes
        let pw = bmp_password(Some("smeg"));
        let salt = [0x0a, 0x58, 0xcf, 0x64, 0x53, 0x0d, 0x82, 0x3f];
        let k = pkcs12_kdf(HashAlg::Sha1, &pw, &salt, 1, 1, 24);
        let hex: String = k.iter().map(|b| format!("{b:02X}")).collect();
        assert_eq!(hex, "8AAAE6297B6CB04642AB5B077851284EB7128F1A2A7FBCA3");
    }
}
