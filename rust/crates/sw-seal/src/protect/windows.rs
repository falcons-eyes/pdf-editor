//! Windows: Electron safeStorage = Chromium OSCrypt with the AES-256-GCM key kept DPAPI-protected in
//! `<userData>/Local State` (`os_crypt.encrypted_key`), see [`super::chromium`]. The Electron app's
//! userData is `<store>/.electron` (desktop/src/main.js `app.setPath("userData", …)`), so an existing
//! user's key opens with `<store>\.electron\Local State` and the user's DPAPI master key (same Windows
//! account; no prompt). Blobs without "v10" are plain DPAPI (Chromium before 80).

use super::chromium;
use super::SafeStorage;
use crate::error::{Reason, Result, SealError};
use std::path::PathBuf;
use std::sync::Mutex;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

fn dpapi(data: &[u8], protect: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    let r = unsafe {
        if protect {
            CryptProtectData(&input, windows::core::w!(""), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        }
    };
    r.map_err(|e| SealError::new(Reason::Key, format!("DPAPI {} failed ({e})", if protect { "protect" } else { "unprotect" })))?;
    let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    unsafe {
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void)));
    }
    Ok(v)
}

pub struct WinDpapi {
    pub local_state: PathBuf,
    key: Mutex<Option<[u8; 32]>>,
}

impl WinDpapi {
    pub fn new(local_state: PathBuf) -> Self {
        WinDpapi { local_state, key: Mutex::new(None) }
    }

    /// the OSCrypt key from Local State; with `create`, makes one and writes it the way Chromium does
    fn key(&self, create: bool) -> Result<Option<[u8; 32]>> {
        let mut g = self.key.lock().unwrap();
        if let Some(k) = *g {
            return Ok(Some(k));
        }
        let existing = std::fs::read_to_string(&self.local_state).ok();
        if let Some(blob) = existing.as_deref().and_then(chromium::local_state_dpapi_blob) {
            let k = dpapi(&blob, false)?;
            let k: [u8; 32] = k.try_into().map_err(|_| SealError::new(Reason::Key, "the Local State key has the wrong length"))?;
            *g = Some(k);
            return Ok(Some(k));
        }
        if !create {
            return Ok(None);
        }
        let mut k = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut k);
        let blob = dpapi(&k, true)?;
        if let Some(dir) = self.local_state.parent() {
            std::fs::create_dir_all(dir).map_err(|e| SealError::new(Reason::Io, e.to_string()))?;
        }
        super::write_atomic(&self.local_state, chromium::local_state_with_key(existing.as_deref(), &blob).as_bytes(), false)?;
        *g = Some(k);
        Ok(Some(k))
    }
}

impl SafeStorage for WinDpapi {
    fn is_available(&self) -> bool {
        true
    }
    fn encrypt_string(&self, s: &str) -> Result<Vec<u8>> {
        let k = self.key(true)?.ok_or_else(|| SealError::new(Reason::Io, "no OSCrypt key"))?;
        Ok(chromium::win_encrypt(&k, s.as_bytes()))
    }
    fn decrypt_string(&self, b: &[u8]) -> Result<String> {
        let plain = if b.starts_with(chromium::PREFIX_V10) {
            let k = self.key(false)?.ok_or_else(|| SealError::new(Reason::Key, format!("{} has no os_crypt key", self.local_state.display())))?;
            chromium::win_decrypt(&k, b).ok_or_else(|| SealError::new(Reason::Key, "the sealer key could not be decrypted"))?
        } else {
            dpapi(b, false)?
        };
        String::from_utf8(plain).map_err(|_| SealError::new(Reason::Key, "the sealer key is damaged"))
    }
}
