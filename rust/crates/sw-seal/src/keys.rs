//! Private and public keys (RSA, ECDSA P-256/P-384/P-521), signing and signature verification.

use crate::der::{self, Node};
use crate::error::{err, Reason, Result};
use ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey};
use rsa::{Pkcs1v15Sign, Pss, RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sha2::{Digest, Sha224, Sha256, Sha384, Sha512};

pub const OID_RSA: &str = "1.2.840.113549.1.1.1";
pub const OID_EC: &str = "1.2.840.10045.2.1";
pub const OID_P256: &str = "1.2.840.10045.3.1.7";
pub const OID_P384: &str = "1.3.132.0.34";
pub const OID_P521: &str = "1.3.132.0.35";
pub const OID_SHA256_RSA: &str = "1.2.840.113549.1.1.11";
pub const OID_ECDSA_SHA256: &str = "1.2.840.10045.4.3.2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlg {
    Sha1,
    Sha224,
    Sha256,
    Sha384,
    Sha512,
}

impl HashAlg {
    pub fn from_oid(oid: &str) -> Option<HashAlg> {
        Some(match oid {
            "1.3.14.3.2.26" => HashAlg::Sha1,
            "2.16.840.1.101.3.4.2.4" => HashAlg::Sha224,
            "2.16.840.1.101.3.4.2.1" => HashAlg::Sha256,
            "2.16.840.1.101.3.4.2.2" => HashAlg::Sha384,
            "2.16.840.1.101.3.4.2.3" => HashAlg::Sha512,
            _ => return None,
        })
    }
    pub fn digest_parts(self, parts: &[&[u8]]) -> Vec<u8> {
        fn go<D: Digest>(parts: &[&[u8]]) -> Vec<u8> {
            let mut h = D::new();
            for p in parts {
                h.update(p);
            }
            h.finalize().to_vec()
        }
        // the SHA-2 family through sha2 0.11 (hardware SHA-2 on aarch64; 0.10 hashes in software there, ~5x
        // slower on a sealed 5 MB file); same digests
        fn hw<D: sha2_hw::Digest>(parts: &[&[u8]]) -> Vec<u8> {
            let mut h = D::new();
            for p in parts {
                h.update(p);
            }
            h.finalize().to_vec()
        }
        match self {
            HashAlg::Sha1 => go::<Sha1>(parts),
            HashAlg::Sha224 => hw::<sha2_hw::Sha224>(parts),
            HashAlg::Sha256 => hw::<sha2_hw::Sha256>(parts),
            HashAlg::Sha384 => hw::<sha2_hw::Sha384>(parts),
            HashAlg::Sha512 => hw::<sha2_hw::Sha512>(parts),
        }
    }
    pub fn digest(self, data: &[u8]) -> Vec<u8> {
        self.digest_parts(&[data])
    }
    fn pkcs1(self) -> Pkcs1v15Sign {
        match self {
            HashAlg::Sha1 => Pkcs1v15Sign::new::<Sha1>(),
            HashAlg::Sha224 => Pkcs1v15Sign::new::<Sha224>(),
            HashAlg::Sha256 => Pkcs1v15Sign::new::<Sha256>(),
            HashAlg::Sha384 => Pkcs1v15Sign::new::<Sha384>(),
            HashAlg::Sha512 => Pkcs1v15Sign::new::<Sha512>(),
        }
    }
    fn pss(self, salt: usize) -> Pss {
        match self {
            HashAlg::Sha1 => Pss::new_with_salt::<Sha1>(salt),
            HashAlg::Sha224 => Pss::new_with_salt::<Sha224>(salt),
            HashAlg::Sha256 => Pss::new_with_salt::<Sha256>(salt),
            HashAlg::Sha384 => Pss::new_with_salt::<Sha384>(salt),
            HashAlg::Sha512 => Pss::new_with_salt::<Sha512>(salt),
        }
    }
}

/// Left-pads a digest to the curve's field size (the same integer, as FIPS 186 bits2field takes it):
/// RustCrypto refuses a prehash shorter than half the field (SHA-256 with P-521), Node accepts it.
fn prehash_for(field_len: usize, h: &[u8]) -> Vec<u8> {
    if h.len() >= field_len / 2 {
        return h.to_vec();
    }
    let mut v = vec![0u8; field_len - h.len()];
    v.extend_from_slice(h);
    v
}

/// A sealer's private key.
#[derive(Clone)]
#[allow(clippy::large_enum_variant)]
pub enum PrivKey {
    Rsa(RsaPrivateKey),
    P256(p256::SecretKey),
    P384(p384::SecretKey),
    P521(p521::SecretKey),
}

impl std::fmt::Debug for PrivKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            PrivKey::Rsa(_) => "PrivKey::Rsa(..)",
            PrivKey::P256(_) => "PrivKey::P256(..)",
            PrivKey::P384(_) => "PrivKey::P384(..)",
            PrivKey::P521(_) => "PrivKey::P521(..)",
        })
    }
}

/// (algorithm OID, curve OID) of a PrivateKeyInfo or SubjectPublicKeyInfo
fn alg_of(der_bytes: &[u8], spki: bool) -> Result<(String, Option<String>)> {
    let top = der::read(der_bytes).map_err(|e| crate::error::SealError::new(Reason::Key, e.to_string()))?;
    let f = top.children().map_err(|e| crate::error::SealError::new(Reason::Key, e.to_string()))?;
    let alg = f.get(if spki { 0 } else { 1 }).ok_or_else(|| crate::error::SealError::new(Reason::Key, "no algorithm"))?;
    let a = alg.children().map_err(|e| crate::error::SealError::new(Reason::Key, e.to_string()))?;
    let oid = a.first().and_then(|n| n.oid().ok()).unwrap_or_default();
    let curve = a.get(1).and_then(|n| n.oid().ok());
    Ok((oid, curve))
}

impl PrivKey {
    pub fn generate_rsa2048() -> Result<PrivKey> {
        let k = RsaPrivateKey::new(&mut rand_core::OsRng, 2048).map_err(|e| crate::error::SealError::new(Reason::Io, e.to_string()))?;
        Ok(PrivKey::Rsa(k))
    }

    /// PKCS#8 DER -> key; unsupported types are EINVAL "keyType", damaged keys EIO "key"
    pub fn from_pkcs8(d: &[u8]) -> Result<PrivKey> {
        let (oid, curve) = alg_of(d, false)?;
        let bad = |e: String| crate::error::SealError::new(Reason::Key, format!("the private key is damaged ({e})"));
        match (oid.as_str(), curve.as_deref()) {
            (OID_RSA, _) => Ok(PrivKey::Rsa(RsaPrivateKey::from_pkcs8_der(d).map_err(|e| bad(e.to_string()))?)),
            (OID_EC, Some(OID_P256)) => Ok(PrivKey::P256(p256::SecretKey::from_pkcs8_der(d).map_err(|e| bad(e.to_string()))?)),
            (OID_EC, Some(OID_P384)) => Ok(PrivKey::P384(p384::SecretKey::from_pkcs8_der(d).map_err(|e| bad(e.to_string()))?)),
            (OID_EC, Some(OID_P521)) => Ok(PrivKey::P521(p521::SecretKey::from_pkcs8_der(d).map_err(|e| bad(e.to_string()))?)),
            (OID_EC, c) => err(Reason::KeyType, format!("EC curve {} is not supported", c.unwrap_or("?"))),
            (o, _) => err(Reason::KeyType, format!("{o} keys are not supported (RSA or EC needed)")),
        }
    }

    pub fn to_pkcs8(&self) -> Vec<u8> {
        let doc = match self {
            PrivKey::Rsa(k) => k.to_pkcs8_der(),
            PrivKey::P256(k) => k.to_pkcs8_der(),
            PrivKey::P384(k) => k.to_pkcs8_der(),
            PrivKey::P521(k) => k.to_pkcs8_der(),
        };
        doc.map(|d| d.as_bytes().to_vec()).unwrap_or_default()
    }

    pub fn public(&self) -> PubKey {
        match self {
            PrivKey::Rsa(k) => PubKey::Rsa(k.to_public_key()),
            PrivKey::P256(k) => PubKey::P256(k.public_key()),
            PrivKey::P384(k) => PubKey::P384(k.public_key()),
            PrivKey::P521(k) => PubKey::P521(k.public_key()),
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            PrivKey::Rsa(_) => "rsa",
            _ => "ec",
        }
    }

    /// CMS signatureAlgorithm as pdfsig.js writes it
    pub fn cms_sig_alg(&self) -> Vec<u8> {
        match self {
            PrivKey::Rsa(_) => der::seq(&[&der::oid(OID_SHA256_RSA), &der::nul()]),
            _ => der::seq(&[&der::oid(OID_ECDSA_SHA256)]),
        }
    }

    /// SHA-256 signature over `msg`: RSA PKCS#1 v1.5 or ECDSA (DER)
    pub fn sign_sha256(&self, msg: &[u8]) -> Result<Vec<u8>> {
        let h = HashAlg::Sha256.digest(msg);
        let io = |e: String| crate::error::SealError::new(Reason::Key, format!("signing failed ({e})"));
        Ok(match self {
            PrivKey::Rsa(k) => rsa_sign_blinded(k, &mut rand_core::OsRng, &h).map_err(|e| io(e.to_string()))?,
            PrivKey::P256(k) => {
                let sk = p256::ecdsa::SigningKey::from(k);
                let s: p256::ecdsa::Signature = sk.sign_prehash(&h).map_err(|e| io(e.to_string()))?;
                s.to_der().as_bytes().to_vec()
            }
            PrivKey::P384(k) => {
                let sk = p384::ecdsa::SigningKey::from(k);
                let s: p384::ecdsa::Signature = sk.sign_prehash(&h).map_err(|e| io(e.to_string()))?;
                s.to_der().as_bytes().to_vec()
            }
            PrivKey::P521(k) => {
                let sk = p521::ecdsa::SigningKey::from_bytes(&k.to_bytes()).map_err(|e| io(e.to_string()))?;
                let s: p521::ecdsa::Signature = sk.sign_prehash(&prehash_for(66, &h)).map_err(|e| io(e.to_string()))?;
                s.to_der().as_bytes().to_vec()
            }
        })
    }
}

/// RSA PKCS#1 v1.5 over a SHA-256 digest, with the private-key operation blinded by `rng`. The signature bytes are
/// the same as without blinding. `RsaPrivateKey::sign` does not blind, and rsa 0.9 is not constant-time
/// (RUSTSEC-2023-0071): blinding makes timing harder to use, only rsa 0.10 is the full fix.
fn rsa_sign_blinded<R: rand_core::CryptoRngCore>(k: &RsaPrivateKey, rng: &mut R, sha256: &[u8]) -> rsa::Result<Vec<u8>> {
    k.sign_with_rng(rng, HashAlg::Sha256.pkcs1(), sha256)
}

/// A public key from a certificate.
#[derive(Clone, Debug, PartialEq)]
pub enum PubKey {
    Rsa(RsaPublicKey),
    P256(p256::PublicKey),
    P384(p384::PublicKey),
    P521(p521::PublicKey),
}

impl PubKey {
    pub fn from_spki(spki: &[u8]) -> std::result::Result<PubKey, String> {
        let (oid, curve) = alg_of(spki, true).map_err(|e| e.detail)?;
        let e = |x: String| format!("bad public key ({x})");
        match (oid.as_str(), curve.as_deref()) {
            (OID_RSA, _) => Ok(PubKey::Rsa(RsaPublicKey::from_public_key_der(spki).map_err(|x| e(x.to_string()))?)),
            (OID_EC, Some(OID_P256)) => Ok(PubKey::P256(p256::PublicKey::from_public_key_der(spki).map_err(|x| e(x.to_string()))?)),
            (OID_EC, Some(OID_P384)) => Ok(PubKey::P384(p384::PublicKey::from_public_key_der(spki).map_err(|x| e(x.to_string()))?)),
            (OID_EC, Some(OID_P521)) => Ok(PubKey::P521(p521::PublicKey::from_public_key_der(spki).map_err(|x| e(x.to_string()))?)),
            (o, c) => Err(format!("unsupported public key {o} {}", c.unwrap_or(""))),
        }
    }

    pub fn to_spki(&self) -> Vec<u8> {
        let d = match self {
            PubKey::Rsa(k) => k.to_public_key_der(),
            PubKey::P256(k) => k.to_public_key_der(),
            PubKey::P384(k) => k.to_public_key_der(),
            PubKey::P521(k) => k.to_public_key_der(),
        };
        d.map(|d| d.as_bytes().to_vec()).unwrap_or_default()
    }

    fn verify_ec(&self, hash: &[u8], sig: &[u8]) -> bool {
        match self {
            PubKey::P256(k) => {
                let vk = p256::ecdsa::VerifyingKey::from(k);
                p256::ecdsa::Signature::from_der(sig).map(|s| vk.verify_prehash(hash, &s).is_ok()).unwrap_or(false)
            }
            PubKey::P384(k) => {
                let vk = p384::ecdsa::VerifyingKey::from(k);
                p384::ecdsa::Signature::from_der(sig).map(|s| vk.verify_prehash(hash, &s).is_ok()).unwrap_or(false)
            }
            PubKey::P521(k) => {
                let Ok(vk) = p521::ecdsa::VerifyingKey::from_affine(*k.as_affine()) else { return false };
                p521::ecdsa::Signature::from_der(sig).map(|s| vk.verify_prehash(&prehash_for(66, hash), &s).is_ok()).unwrap_or(false)
            }
            PubKey::Rsa(_) => false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum SigKind {
    Rsa,
    Pss,
    Ec,
}

fn sig_alg(oid: &str) -> Option<(SigKind, Option<HashAlg>)> {
    use HashAlg::*;
    Some(match oid {
        "1.2.840.113549.1.1.1" => (SigKind::Rsa, None),
        "1.2.840.113549.1.1.5" => (SigKind::Rsa, Some(Sha1)),
        "1.2.840.113549.1.1.14" => (SigKind::Rsa, Some(Sha224)),
        "1.2.840.113549.1.1.11" => (SigKind::Rsa, Some(Sha256)),
        "1.2.840.113549.1.1.12" => (SigKind::Rsa, Some(Sha384)),
        "1.2.840.113549.1.1.13" => (SigKind::Rsa, Some(Sha512)),
        "1.2.840.113549.1.1.10" => (SigKind::Pss, None),
        "1.2.840.10045.2.1" => (SigKind::Ec, None),
        "1.2.840.10045.4.1" => (SigKind::Ec, Some(Sha1)),
        "1.2.840.10045.4.3.1" => (SigKind::Ec, Some(Sha224)),
        "1.2.840.10045.4.3.2" => (SigKind::Ec, Some(Sha256)),
        "1.2.840.10045.4.3.3" => (SigKind::Ec, Some(Sha384)),
        "1.2.840.10045.4.3.4" => (SigKind::Ec, Some(Sha512)),
        _ => return None,
    })
}

/// Port of pdfsig.js `verifySignature`: checks `signature` over the concatenation of `parts`.
/// `digest_hash` is the hash named by the signer (used when the algorithm doesn't fix one).
pub fn verify_signature(
    alg_oid: &str,
    params: Option<&Node>,
    digest_hash: Option<HashAlg>,
    key: &PubKey,
    parts: &[&[u8]],
    signature: &[u8],
) -> std::result::Result<bool, String> {
    let (kind, h) = sig_alg(alg_oid).ok_or_else(|| format!("unsupported signature algorithm {alg_oid}"))?;
    match kind {
        SigKind::Rsa => {
            let hash = h.or(digest_hash).ok_or("unknown digest algorithm")?;
            let PubKey::Rsa(k) = key else { return Ok(false) };
            Ok(k.verify(hash.pkcs1(), &hash.digest_parts(parts), signature).is_ok())
        }
        SigKind::Ec => {
            let hash = h.or(digest_hash).ok_or("unknown digest algorithm")?;
            Ok(key.verify_ec(&hash.digest_parts(parts), signature))
        }
        SigKind::Pss => {
            let mut hash = HashAlg::Sha1;
            let mut salt = 20usize;
            if let Some(p) = params.filter(|p| p.is_univ(16)) {
                for c in p.children().map_err(|e| e.to_string())? {
                    if c.is_ctx(0) {
                        let inner = c.children().map_err(|e| e.to_string())?;
                        if let Some(alg) = inner.first() {
                            if let Some(o) = alg.children().ok().and_then(|a| a.first().and_then(|n| n.oid().ok())) {
                                hash = HashAlg::from_oid(&o).unwrap_or(hash);
                            }
                        }
                    }
                    if c.is_ctx(2) {
                        if let Some(n) = c.children().ok().and_then(|v| v.first().and_then(|n| n.uint())) {
                            salt = n as usize;
                        }
                    }
                }
            }
            let PubKey::Rsa(k) = key else { return Ok(false) };
            Ok(k.verify(hash.pss(salt), &hash.digest_parts(parts), signature).is_ok())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ec_sign_verify() {
        let k = PrivKey::P256(p256::SecretKey::random(&mut rand_core::OsRng));
        let sig = k.sign_sha256(b"hello").unwrap();
        let ok = verify_signature(OID_ECDSA_SHA256, None, None, &k.public(), &[b"hel", b"lo"], &sig).unwrap();
        assert!(ok);
        let back = PrivKey::from_pkcs8(&k.to_pkcs8()).unwrap();
        assert_eq!(back.public(), k.public());
        let k5 = PrivKey::P521(p521::SecretKey::random(&mut rand_core::OsRng));
        let s5 = k5.sign_sha256(b"x").unwrap();
        assert!(verify_signature(OID_ECDSA_SHA256, None, None, &k5.public(), &[b"x"], &s5).unwrap());
        assert_eq!(PubKey::from_spki(&k5.public().to_spki()).unwrap(), k5.public());
    }

    /// OsRng that counts the bytes it hands out
    struct CountingRng(usize);
    impl rand_core::RngCore for CountingRng {
        fn next_u32(&mut self) -> u32 {
            self.0 += 4;
            rand_core::OsRng.next_u32()
        }
        fn next_u64(&mut self) -> u64 {
            self.0 += 8;
            rand_core::OsRng.next_u64()
        }
        fn fill_bytes(&mut self, d: &mut [u8]) {
            self.0 += d.len();
            rand_core::OsRng.fill_bytes(d)
        }
        fn try_fill_bytes(&mut self, d: &mut [u8]) -> std::result::Result<(), rand_core::Error> {
            self.0 += d.len();
            rand_core::OsRng.try_fill_bytes(d)
        }
    }
    impl rand_core::CryptoRng for CountingRng {}

    #[test]
    fn rsa_signing_is_blinded() {
        let k = PrivKey::generate_rsa2048().unwrap();
        let PrivKey::Rsa(raw) = &k else { unreachable!() };
        let h = HashAlg::Sha256.digest(b"hello");
        let mut rng = CountingRng(0);
        let sig = rsa_sign_blinded(raw, &mut rng, &h).unwrap();
        assert!(rng.0 >= 256, "the blinding factor is as long as the modulus, got {} random bytes", rng.0);
        // PKCS#1 v1.5 is deterministic: blinding must not change the signature
        assert_eq!(sig, raw.sign(HashAlg::Sha256.pkcs1(), &h).unwrap());
        assert_eq!(sig, k.sign_sha256(b"hello").unwrap());
        assert!(verify_signature(OID_SHA256_RSA, None, None, &k.public(), &[b"hel", b"lo"], &sig).unwrap());
        assert!(!verify_signature(OID_SHA256_RSA, None, None, &k.public(), &[b"hellO"], &sig).unwrap());
    }
}
