//! macOS: Electron safeStorage = Chromium OSCrypt with a Keychain generic password
//! ("<app name> Safe Storage" / "<app name>"), see [`super::chromium`].
//!
//! An existing user's key.bin (`PDFEK1O\n` v10…) opens with the password of the "Sealworks Safe
//! Storage" item the Electron app created. macOS asks the user once whether the Rust app may read
//! that item (its access list names the Electron app); "Always Allow" adds the Rust app.

use super::chromium;
use super::SafeStorage;
use crate::error::{Reason, Result, SealError};
use std::sync::Mutex;

/// `productName` of the Electron app (desktop/package.json), which Electron uses as `app.name`
pub const APP_NAME: &str = "Sealworks";
/// earlier product names, tried only when decrypting (never created)
pub const OLD_APP_NAMES: [&str; 2] = ["Sealmark", "PDF Editor"];

const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

pub struct MacKeychain {
    pub service: String,
    pub account: String,
    /// further (service, account) pairs to try when decrypting
    pub fallbacks: Vec<(String, String)>,
    key: Mutex<Option<[u8; 16]>>,
}

impl MacKeychain {
    /// The item Electron uses for an app name (with the old product names as decrypt fallbacks)
    pub fn for_app(app_name: &str) -> Self {
        let (service, account) = chromium::mac_keychain_names(app_name);
        let fallbacks = if app_name == APP_NAME { OLD_APP_NAMES.iter().map(|n| chromium::mac_keychain_names(n)).collect() } else { Vec::new() };
        MacKeychain { service, account, fallbacks, key: Mutex::new(None) }
    }

    /// A specific item (tests use a throwaway one), no fallbacks
    pub fn with_item(service: &str, account: &str) -> Self {
        MacKeychain { service: service.into(), account: account.into(), fallbacks: Vec::new(), key: Mutex::new(None) }
    }

    fn find(service: &str, account: &str) -> Result<Option<Vec<u8>>> {
        match security_framework::passwords::get_generic_password(service, account) {
            Ok(p) => Ok(Some(p)),
            Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(SealError::new(Reason::Key, format!("the system keychain did not unlock the sealer key ({e})"))),
        }
    }

    /// the key for the main item, creating the item (as Chromium does) when `create`
    fn key(&self, create: bool) -> Result<Option<[u8; 16]>> {
        let mut g = self.key.lock().unwrap();
        if let Some(k) = *g {
            return Ok(Some(k));
        }
        let pw = match Self::find(&self.service, &self.account)? {
            Some(p) => p,
            None if create => {
                let p = chromium::new_mac_password();
                security_framework::passwords::set_generic_password(&self.service, &self.account, p.as_bytes())
                    .map_err(|e| SealError::new(Reason::Io, format!("can't add the keychain item ({e})")))?;
                p.into_bytes()
            }
            None => return Ok(None),
        };
        if pw.is_empty() {
            return Err(SealError::new(Reason::Key, "the keychain password is empty"));
        }
        let k = chromium::mac_key(&pw);
        *g = Some(k);
        Ok(Some(k))
    }

    /// Removes the item (tests only; never called on the real item)
    pub fn delete_item(&self) -> Result<()> {
        security_framework::passwords::delete_generic_password(&self.service, &self.account).map_err(|e| SealError::new(Reason::Io, e.to_string()))
    }
}

impl SafeStorage for MacKeychain {
    fn is_available(&self) -> bool {
        true
    }
    fn encrypt_string(&self, s: &str) -> Result<Vec<u8>> {
        let k = self.key(true)?.ok_or_else(|| SealError::new(Reason::Io, "no keychain key"))?;
        Ok(chromium::mac_encrypt(&k, s.as_bytes()))
    }
    fn decrypt_string(&self, b: &[u8]) -> Result<String> {
        if !b.starts_with(chromium::PREFIX_V10) {
            return Err(SealError::new(Reason::Key, "Ciphertext does not appear to be encrypted."));
        }
        if let Some(k) = self.key(false)? {
            if let Some(p) = chromium::mac_decrypt(&k, b).and_then(|p| String::from_utf8(p).ok()) {
                return Ok(p);
            }
        }
        for (s, a) in &self.fallbacks {
            if let Some(pw) = Self::find(s, a)? {
                if let Some(p) = chromium::mac_decrypt(&chromium::mac_key(&pw), b).and_then(|p| String::from_utf8(p).ok()) {
                    return Ok(p);
                }
            }
        }
        Err(SealError::new(Reason::Key, format!("the system keychain did not unlock the sealer key (item \"{}\")", self.service)))
    }
}
