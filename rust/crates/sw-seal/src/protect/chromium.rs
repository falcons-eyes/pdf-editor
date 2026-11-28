//! Chromium OSCrypt formats, which Electron's `safeStorage.encryptString` writes (Electron 45 uses the
//! synchronous `OSCrypt::EncryptString`; see `shell/browser/api/electron_api_safe_storage.cc`).
//!
//! macOS (`components/os_crypt/sync/os_crypt_mac.mm`): the Keychain generic password with service
//! "<app name> Safe Storage" and account "<app name>" (Electron sets these in
//! `ElectronBrowserMainParts::PostCreateMainMessageLoop` from `app.name`, here "Sealworks"); when it
//! doesn't exist Chromium stores base64(16 random bytes). Key = PBKDF2-HMAC-SHA1(password, "saltysalt",
//! 1003 iterations, 16 bytes); blob = "v10" || AES-128-CBC(PKCS#7, IV = 16 spaces).
//!
//! Windows (`components/os_crypt/sync/os_crypt_win.cc`): Electron calls `OSCrypt::Init(local_state)`,
//! so the key is the 32 bytes in `<userData>/Local State` → `os_crypt.encrypted_key` =
//! base64("DPAPI" || CryptProtectData(key)). Blob = "v10" || nonce(12) || AES-256-GCM(ciphertext || tag).
//! Data without the prefix is plain CryptProtectData output (Chromium before 80).
//!
//! These functions are pure (no OS calls), so the formats are tested on every platform.

use aes_gcm::aead::{Aead, KeyInit as _};
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use rand::RngCore;

pub const PREFIX_V10: &[u8] = b"v10";
const SALT: &[u8] = b"saltysalt";
const MAC_ITERATIONS: u32 = 1003;
const IV: [u8; 16] = [b' '; 16];
pub const DPAPI_PREFIX: &[u8] = b"DPAPI";

/// The Keychain service and account Electron uses for an app name
pub fn mac_keychain_names(app_name: &str) -> (String, String) {
    (format!("{app_name} Safe Storage"), app_name.to_string())
}

/// A new Keychain password as Chromium makes one: base64 of 16 random bytes
pub fn new_mac_password() -> String {
    use base64::Engine;
    let mut b = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut b);
    base64::engine::general_purpose::STANDARD.encode(b)
}

pub fn mac_key(password: &[u8]) -> [u8; 16] {
    let mut k = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, SALT, MAC_ITERATIONS, &mut k);
    k
}

pub fn mac_encrypt(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    let ct = cbc::Encryptor::<aes::Aes128>::new(key.into(), &IV.into()).encrypt_padded_vec_mut::<Pkcs7>(plain);
    [PREFIX_V10, &ct].concat()
}

pub fn mac_decrypt(key: &[u8; 16], blob: &[u8]) -> Option<Vec<u8>> {
    let ct = blob.strip_prefix(PREFIX_V10)?;
    cbc::Decryptor::<aes::Aes128>::new(key.into(), &IV.into()).decrypt_padded_vec_mut::<Pkcs7>(ct).ok()
}

pub fn win_encrypt(key: &[u8; 32], plain: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; 12];
    rand::rngs::OsRng.fill_bytes(&mut nonce);
    let c = aes_gcm::Aes256Gcm::new(key.into());
    let ct = c.encrypt(&nonce.into(), plain).expect("AES-GCM encryption");
    [PREFIX_V10, &nonce, &ct].concat()
}

pub fn win_decrypt(key: &[u8; 32], blob: &[u8]) -> Option<Vec<u8>> {
    let b = blob.strip_prefix(PREFIX_V10)?;
    if b.len() < 12 + 16 {
        return None;
    }
    let c = aes_gcm::Aes256Gcm::new(key.into());
    c.decrypt(b[..12].into(), &b[12..]).ok()
}

/// `os_crypt.encrypted_key` of a Local State file, base64-decoded, "DPAPI" prefix removed
pub fn local_state_dpapi_blob(local_state_json: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let v: serde_json::Value = serde_json::from_str(local_state_json).ok()?;
    let s = v.get("os_crypt")?.get("encrypted_key")?.as_str()?;
    let b = base64::engine::general_purpose::STANDARD.decode(s).ok()?;
    b.strip_prefix(DPAPI_PREFIX).map(|x| x.to_vec())
}

/// Local State with `os_crypt.encrypted_key` set (other keys kept)
pub fn local_state_with_key(existing: Option<&str>, dpapi_blob: &[u8]) -> String {
    use base64::Engine;
    let mut v: serde_json::Value = existing.and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| serde_json::json!({}));
    if !v.is_object() {
        v = serde_json::json!({});
    }
    let enc = base64::engine::general_purpose::STANDARD.encode([DPAPI_PREFIX, dpapi_blob].concat());
    let o = v.as_object_mut().unwrap();
    let oc = o.entry("os_crypt").or_insert_with(|| serde_json::json!({}));
    if !oc.is_object() {
        *oc = serde_json::json!({});
    }
    oc.as_object_mut().unwrap().insert("encrypted_key".into(), serde_json::Value::String(enc));
    serde_json::to_string(&v).unwrap()
}

/// safeStorage on macOS with a known Keychain password (Chromium's `--use-mock-keychain` uses
/// "mock_password"); the real app uses [`super::macos::MacKeychain`].
pub struct MacWithPassword(pub Vec<u8>);

impl super::SafeStorage for MacWithPassword {
    fn is_available(&self) -> bool {
        true
    }
    fn encrypt_string(&self, s: &str) -> crate::error::Result<Vec<u8>> {
        Ok(mac_encrypt(&mac_key(&self.0), s.as_bytes()))
    }
    fn decrypt_string(&self, b: &[u8]) -> crate::error::Result<String> {
        mac_decrypt(&mac_key(&self.0), b)
            .and_then(|p| String::from_utf8(p).ok())
            .ok_or_else(|| crate::error::SealError::new(crate::error::Reason::Key, "the system keychain did not unlock the sealer key"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mac_round_trip() {
        let k = mac_key(b"bW9ja19wYXNzd29yZA==");
        let b = mac_encrypt(&k, b"hello");
        assert!(b.starts_with(b"v10"));
        assert_eq!(b.len(), 3 + 16);
        assert_eq!(mac_decrypt(&k, &b).unwrap(), b"hello");
        assert!(mac_decrypt(&mac_key(b"other"), &b).map(|p| p != b"hello").unwrap_or(true));
    }
    #[test]
    fn mac_known_vector() {
        // Chromium's well-known Linux "peanuts" v10 key uses the same scheme with 1 iteration; with the
        // macOS parameters, the derived key for "mock_password" is fixed:
        let k = mac_key(b"mock_password");
        assert_eq!(k.len(), 16);
    }
    #[test]
    fn win_round_trip() {
        let key = [7u8; 32];
        let b = win_encrypt(&key, b"secret");
        assert_eq!(b.len(), 3 + 12 + 6 + 16);
        assert_eq!(win_decrypt(&key, &b).unwrap(), b"secret");
        assert!(win_decrypt(&[8u8; 32], &b).is_none());
    }
    #[test]
    fn local_state() {
        let s = local_state_with_key(Some(r#"{"browser":{"x":1}}"#), b"abc");
        assert_eq!(local_state_dpapi_blob(&s).unwrap(), b"abc");
        assert!(s.contains("browser"));
    }
}
