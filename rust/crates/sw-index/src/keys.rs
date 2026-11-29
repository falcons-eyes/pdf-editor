//! The index key: 32 random bytes in `<store>/index/key.bin`, protected the way the seal key is (the OS
//! protector, or the key.secret file protection in test homes and where the OS has none).

use crate::{Error, Result};
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::path::Path;
use sw_seal::KeyProtector;

#[derive(Clone)]
pub struct IndexKey(pub [u8; 32]);

impl std::fmt::Debug for IndexKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("IndexKey(…)")
    }
}

fn protector(store_dir: &Path) -> Box<dyn KeyProtector> {
    let test_home = std::env::var_os("PDFE_HOME_OVERRIDE").is_some();
    let use_os = !test_home || std::env::var("PDFE_SEAL_SAFESTORAGE").as_deref() == Ok("1");
    let os = if use_os { sw_seal::protect::os_protector(store_dir) } else { None };
    os.unwrap_or_else(|| Box::new(sw_seal::FileProtector::new(store_dir.join("index"))))
}

/// Load the index key, creating it on first use.
pub fn index_key(store_dir: &Path) -> Result<IndexKey> {
    let dir = store_dir.join("index");
    let file = dir.join("key.bin");
    let p = protector(store_dir);
    if let Ok(b) = std::fs::read(&file) {
        let k = p.unwrap(&b).map_err(|e| Error::Key(e.to_string()))?;
        return <[u8; 32]>::try_from(k.as_slice()).map(IndexKey).map_err(|_| Error::Key("index key has the wrong length".into()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| Error::Store(e.to_string()))?;
    let mut k = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut k);
    let wrapped = p.wrap(&k).map_err(|e| Error::Key(e.to_string()))?;
    let tmp = dir.join("key.bin.tmp");
    std::fs::write(&tmp, wrapped).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| Error::Store(e.to_string()))?;
    Ok(IndexKey(k))
}

/// HMAC-SHA256 of the digits of `s` (everything else dropped).
/// A 32-byte key for one purpose, derived from the index key (HMAC-SHA256 of the label), so the key that
/// hashes personal numbers never also encrypts.
pub fn derive_key(k: &IndexKey, label: &str) -> [u8; 32] {
    let mut m = Hmac::<Sha256>::new_from_slice(&k.0).expect("any key length");
    m.update(label.as_bytes());
    m.finalize().into_bytes().into()
}

pub fn hmac_digits(k: &IndexKey, s: &str) -> [u8; 32] {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut m = Hmac::<Sha256>::new_from_slice(&k.0).expect("any key length");
    m.update(digits.as_bytes());
    m.finalize().into_bytes().into()
}
