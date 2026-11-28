//! Protection of the sealer's private key at rest: `<store>/seal/key.bin`.
//!
//! - `PDFEK1F\n` || IV(12) || tag(16) || AES-256-GCM(PKCS#8), key in `key.secret` ([`FileProtector`]);
//! - `PDFEK1O\n` || Electron `safeStorage.encryptString(base64(PKCS#8))` on desktop ([`OsProtector`] with
//!   [`macos::MacKeychain`] or [`windows::WinDpapi`]), or `PDFEK1O\n` `SWKS2\n` … on Android
//!   ([`android::AndroidKeystore`], `mobile/android/.../SealKeys.kt`).

pub mod android;
pub mod chromium;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(windows)]
pub mod windows;

use crate::error::{err, Reason, Result, SealError};
use aes_gcm::aead::{Aead, KeyInit};
use base64::Engine;
use rand::RngCore;
use std::path::{Path, PathBuf};

pub const MAGIC_OS: &[u8] = b"PDFEK1O\n";
pub const MAGIC_FILE: &[u8] = b"PDFEK1F\n";

/// identity.json `protected`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    Os,
    File,
}
impl Protection {
    pub fn as_str(self) -> &'static str {
        match self {
            Protection::Os => "os",
            Protection::File => "file",
        }
    }
}

/// Wraps a PKCS#8 private key into the bytes of key.bin and back.
pub trait KeyProtector: Send + Sync {
    fn kind(&self) -> Protection;
    /// PKCS#8 DER -> key.bin contents (with the magic)
    fn wrap(&self, k: &[u8]) -> Result<Vec<u8>>;
    /// key.bin contents -> PKCS#8 DER
    fn unwrap(&self, b: &[u8]) -> Result<Vec<u8>>;
}

/// Electron's `safeStorage` (encryptString / decryptString) as the OS gives it.
pub trait SafeStorage: Send + Sync {
    fn is_available(&self) -> bool;
    fn encrypt_string(&self, s: &str) -> Result<Vec<u8>>;
    fn decrypt_string(&self, b: &[u8]) -> Result<String>;
}

/// `PDFEK1O\n` || safeStorage.encryptString(base64(PKCS#8)), as seal.js `encryptKey` writes it.
pub struct OsProtector<S: SafeStorage>(pub S);

impl<S: SafeStorage> KeyProtector for OsProtector<S> {
    fn kind(&self) -> Protection {
        Protection::Os
    }
    fn wrap(&self, k: &[u8]) -> Result<Vec<u8>> {
        let blob = self.0.encrypt_string(&base64::engine::general_purpose::STANDARD.encode(k))?;
        Ok([MAGIC_OS, &blob].concat())
    }
    fn unwrap(&self, b: &[u8]) -> Result<Vec<u8>> {
        let Some(blob) = b.strip_prefix(MAGIC_OS) else { return err(Reason::Key, "unknown sealer key format") };
        let s = self.0.decrypt_string(blob)?;
        base64::engine::general_purpose::STANDARD
            .decode(s.trim())
            .map_err(|_| SealError::new(Reason::Key, "the system keychain returned something that isn't a key"))
    }
}

/// AES-256-GCM with a random key in `key.secret` (used when no OS protection is available, and in tests).
pub struct FileProtector {
    pub dir: PathBuf,
}

impl FileProtector {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        FileProtector { dir: dir.into() }
    }
}

impl KeyProtector for FileProtector {
    fn kind(&self) -> Protection {
        Protection::File
    }
    fn wrap(&self, k: &[u8]) -> Result<Vec<u8>> {
        let mut secret = [0u8; 32];
        let mut iv = [0u8; 12];
        rand::rngs::OsRng.fill_bytes(&mut secret);
        rand::rngs::OsRng.fill_bytes(&mut iv);
        let c = aes_gcm::Aes256Gcm::new((&secret).into());
        let ct = c.encrypt((&iv).into(), k).map_err(|_| SealError::new(Reason::Io, "encryption failed"))?;
        // aes-gcm appends the tag; the file has IV | tag | ciphertext
        let (body, tag) = ct.split_at(ct.len() - 16);
        write_atomic(&self.dir.join("key.secret"), &secret, true)?;
        Ok([MAGIC_FILE, &iv, tag, body].concat())
    }
    fn unwrap(&self, b: &[u8]) -> Result<Vec<u8>> {
        let Some(b) = b.strip_prefix(MAGIC_FILE) else { return err(Reason::Key, "unknown sealer key format") };
        let secret = std::fs::read(self.dir.join("key.secret")).map_err(|_| SealError::new(Reason::Key, "the sealer key file key.secret is missing"))?;
        if secret.len() != 32 || b.len() < 28 {
            return err(Reason::Key, "the sealer key could not be decrypted");
        }
        let c = aes_gcm::Aes256Gcm::new(secret.as_slice().into());
        let ct = [&b[28..], &b[12..28]].concat();
        c.decrypt(b[..12].into(), ct.as_slice()).map_err(|_| SealError::new(Reason::Key, "the sealer key could not be decrypted"))
    }
}

/// Writes `file` through a temporary file and a rename (seal.js `writeAtomic`); `private` = mode 0600.
pub fn write_atomic(file: &Path, data: &[u8], private: bool) -> Result<()> {
    let mut r = [0u8; 4];
    rand::rngs::OsRng.fill_bytes(&mut r);
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("f");
    let tmp = file.with_file_name(format!("{name}.{:02x}{:02x}{:02x}{:02x}.tmp", r[0], r[1], r[2], r[3]));
    let io = |e: std::io::Error| SealError::new(Reason::Io, format!("{}: {e}", file.display()));
    {
        use std::io::Write;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(if private { 0o600 } else { 0o644 });
        }
        #[cfg(not(unix))]
        let _ = private;
        let mut f = o.open(&tmp).map_err(io)?;
        f.write_all(data).map_err(io)?;
        f.sync_all().map_err(io)?;
    }
    std::fs::rename(&tmp, file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io(e)
    })
}

/// The key protector the current app would use for this store, by platform:
/// macOS Keychain ("Sealworks Safe Storage"), Windows DPAPI via `<store>/.electron/Local State`,
/// Android Keystore (stub in M1), otherwise `None` (file protection).
pub fn os_protector(store_dir: &Path) -> Option<Box<dyn KeyProtector>> {
    let _ = store_dir;
    #[cfg(target_os = "macos")]
    {
        return Some(Box::new(OsProtector(macos::MacKeychain::for_app(macos::APP_NAME))));
    }
    #[cfg(windows)]
    {
        return Some(Box::new(OsProtector(windows::WinDpapi::new(store_dir.join(".electron").join("Local State")))));
    }
    #[cfg(target_os = "android")]
    {
        return Some(Box::new(android::AndroidKeystore::new(Box::new(android::UnavailableKeystore))));
    }
    #[allow(unreachable_code)]
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_round_trip() {
        let d = std::env::temp_dir().join(format!("sw-seal-fp-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = FileProtector::new(&d);
        let b = p.wrap(b"pkcs8 bytes").unwrap();
        assert!(b.starts_with(MAGIC_FILE));
        assert_eq!(p.unwrap(&b).unwrap(), b"pkcs8 bytes");
        std::fs::remove_dir_all(&d).unwrap();
    }
}
