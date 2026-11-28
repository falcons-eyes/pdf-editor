//! Android: the current app's key.bin (`mobile/android/.../plugins/SealKeys.kt`):
//!
//! `PDFEK1O\n` `SWKS2\n` | u16 (big-endian) SPKI length | SPKI | IV (12) | AES-256-GCM(PKCS#8) (tag appended)
//!
//! encrypted with a non-exportable AES-256-GCM key in the Android Keystore, alias
//! `sealworks.seal.kek.v1`. The file lives in `noBackupFilesDir/seal/key.bin` (not the store's seal/).
//!
//! The format is implemented here; the Keystore cipher itself is behind [`KeystoreCipher`].
//! TODO(M1, Android): implement `KeystoreCipher` over JNI (`jni` crate): `KeyStore.getInstance("AndroidKeyStore")`,
//! `getKey(ALIAS)`, `Cipher.getInstance("AES/GCM/NoPadding")` with `GCMParameterSpec(128, iv)`; create the
//! key with `KeyGenParameterSpec` (GCM, no padding, 256 bits, randomized encryption) as SealKeys.kt does.
//! Until then [`UnavailableKeystore`] fails with EIO "the sealer key can't be unlocked".

use super::{KeyProtector, Protection, MAGIC_OS};
use crate::error::{err, Reason, Result};
use crate::keys::PrivKey;

pub const ALIAS: &str = "sealworks.seal.kek.v1";
pub const STORED: &[u8] = b"SWKS2\n";

/// AES-256-GCM with the Keystore key: encrypt returns (IV, ciphertext || tag)
pub trait KeystoreCipher: Send + Sync {
    fn encrypt(&self, plain: &[u8]) -> Result<([u8; 12], Vec<u8>)>;
    fn decrypt(&self, iv: &[u8; 12], ct: &[u8]) -> Result<Vec<u8>>;
}

/// M1 stub: no Keystore access yet
pub struct UnavailableKeystore;
impl KeystoreCipher for UnavailableKeystore {
    fn encrypt(&self, _: &[u8]) -> Result<([u8; 12], Vec<u8>)> {
        err(Reason::Io, "Android Keystore access is not implemented yet (M1 stub)")
    }
    fn decrypt(&self, _: &[u8; 12], _: &[u8]) -> Result<Vec<u8>> {
        err(Reason::Key, "Android Keystore access is not implemented yet (M1 stub)")
    }
}

pub struct AndroidKeystore {
    cipher: Box<dyn KeystoreCipher>,
}

impl AndroidKeystore {
    pub fn new(cipher: Box<dyn KeystoreCipher>) -> Self {
        AndroidKeystore { cipher }
    }
}

/// (SPKI, IV, ciphertext) of an Android key.bin
pub fn parse(b: &[u8]) -> Option<(&[u8], [u8; 12], &[u8])> {
    let b = b.strip_prefix(MAGIC_OS)?.strip_prefix(STORED)?;
    if b.len() < 2 {
        return None;
    }
    let n = u16::from_be_bytes([b[0], b[1]]) as usize;
    let rest = &b[2..];
    if rest.len() < n + 12 + 16 {
        return None;
    }
    let iv: [u8; 12] = rest[n..n + 12].try_into().ok()?;
    Some((&rest[..n], iv, &rest[n + 12..]))
}

impl KeyProtector for AndroidKeystore {
    fn kind(&self) -> Protection {
        Protection::Os
    }
    fn wrap(&self, k: &[u8]) -> Result<Vec<u8>> {
        let spki = PrivKey::from_pkcs8(k)?.public().to_spki();
        let (iv, ct) = self.cipher.encrypt(k)?;
        Ok([MAGIC_OS, STORED, &(spki.len() as u16).to_be_bytes(), &spki, &iv, &ct].concat())
    }
    fn unwrap(&self, b: &[u8]) -> Result<Vec<u8>> {
        let Some((spki, iv, ct)) = parse(b) else { return err(Reason::Key, "unknown key file format") };
        let k = self.cipher.decrypt(&iv, ct)?;
        if PrivKey::from_pkcs8(&k)?.public().to_spki() != spki {
            return err(Reason::Key, "the sealer's private key does not match its stored public key");
        }
        Ok(k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::aead::{Aead, KeyInit};
    struct SoftKek([u8; 32]);
    impl KeystoreCipher for SoftKek {
        fn encrypt(&self, p: &[u8]) -> Result<([u8; 12], Vec<u8>)> {
            let iv = [3u8; 12];
            Ok((iv, aes_gcm::Aes256Gcm::new((&self.0).into()).encrypt((&iv).into(), p).unwrap()))
        }
        fn decrypt(&self, iv: &[u8; 12], ct: &[u8]) -> Result<Vec<u8>> {
            aes_gcm::Aes256Gcm::new((&self.0).into()).decrypt(iv.into(), ct).map_err(|_| crate::error::SealError::new(Reason::Key, "x"))
        }
    }
    #[test]
    fn format_round_trip() {
        let k = PrivKey::P256(p256::SecretKey::random(&mut rand_core::OsRng)).to_pkcs8();
        let a = AndroidKeystore::new(Box::new(SoftKek([9; 32])));
        let b = a.wrap(&k).unwrap();
        assert!(b.starts_with(b"PDFEK1O\nSWKS2\n"));
        assert_eq!(a.unwrap(&b).unwrap(), k);
        let stub = AndroidKeystore::new(Box::new(UnavailableKeystore));
        assert_eq!(stub.unwrap(&b).unwrap_err().code(), crate::error::Code::EIO);
    }
}
