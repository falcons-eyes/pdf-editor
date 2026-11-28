//! The sealer identity kept in `<store>/seal/` (port of desktop/src/seal.js):
//!
//! ```text
//! identity.json   { version, name, org?, email?, createdAt, imported, protected }
//! cert.pem        signer certificate; chain.pem: further certificates from an imported .p12
//! key.bin         PKCS#8 private key, encrypted ("os": Electron safeStorage; "file": AES-256-GCM + key.secret)
//! ```

use crate::cert::{describe_cert, ders_of, pem_of, CertInfo};
use crate::error::{err, Reason, Result, SealError};
use crate::keys::PrivKey;
use crate::p12;
use crate::pki;
use crate::protect::{write_atomic, FileProtector, KeyProtector, Protection, MAGIC_FILE, MAGIC_OS};
use crate::sign::{seal_pdf, SealOptions};
use crate::verify::{verify_pdf, VerifyOptions, VerifyReport};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use unicode_normalization::UnicodeNormalization;

pub const DEFAULT_REASON_KO: &str = "Sealworks로 봉인함";
pub const DEFAULT_REASON_EN: &str = "Sealed with Sealworks";

/// identity.json (unknown keys kept)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IdentityMeta {
    #[serde(default)]
    pub version: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "createdAt", default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<serde_json::Value>,
    #[serde(default)]
    pub imported: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub org: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<String>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// What the page sees of the identity (seal.js `publicIdentity`)
#[derive(Debug, Clone, PartialEq)]
pub struct PublicIdentity {
    pub name: String,
    pub org: Option<String>,
    pub email: Option<String>,
    /// "XXXX XXXX ..." (SHA-256 of the certificate)
    pub fingerprint: String,
    pub created_at: Option<i64>,
    pub not_after: Option<i64>,
    pub imported: bool,
    /// "os" or "file"
    pub protected: Option<String>,
}

/// An unlocked identity: what sealing needs.
#[derive(Clone)]
pub struct Identity {
    pub public: PublicIdentity,
    pub cert_der: Vec<u8>,
    pub chain_ders: Vec<Vec<u8>>,
    key: PrivKey,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Identity").field("public", &self.public).finish_non_exhaustive()
    }
}

impl Identity {
    /// An identity from its parts (the key must match the certificate)
    pub fn from_parts(key_pkcs8: &[u8], cert_der: &[u8], chain_ders: Vec<Vec<u8>>) -> Result<Identity> {
        let key = PrivKey::from_pkcs8(key_pkcs8)?;
        if !pki::check_key_pair(&key, cert_der)? {
            return err(Reason::P12Mismatch, "the private key does not match the certificate");
        }
        let ci = CertInfo::parse(cert_der)?;
        Ok(Identity {
            public: PublicIdentity {
                name: ci.name.clone(),
                org: ci.org.clone(),
                email: ci.email.clone(),
                fingerprint: ci.fingerprint.clone(),
                created_at: ci.not_before,
                not_after: ci.not_after,
                imported: false,
                protected: None,
            },
            cert_der: cert_der.to_vec(),
            chain_ders,
            key,
        })
    }

    /// A new self-signed identity in memory (not stored)
    pub fn create(name: &str, org: Option<&str>, email: Option<&str>) -> Result<Identity> {
        let n = pki::create_self_signed(name, org, email)?;
        Identity::from_parts(&n.key_der, &n.cert_der, Vec::new())
    }

    pub fn key(&self) -> &PrivKey {
        &self.key
    }
    pub fn key_pkcs8(&self) -> Vec<u8> {
        self.key.to_pkcs8()
    }
    pub fn fingerprint(&self) -> &str {
        &self.public.fingerprint
    }
}

/// seal.js `cleanText`: NFC, control characters to spaces, trimmed, at most `max` characters
pub fn clean_text(v: Option<&str>, what: &str, max: usize, required: bool) -> Result<Option<String>> {
    let missing = || {
        if required {
            err(if what == "name" { Reason::NeedName } else { Reason::BadText }, format!("{what} is required"))
        } else {
            Ok(None)
        }
    };
    let Some(v) = v.filter(|s| !s.is_empty()) else { return missing() };
    let s: String = v.nfc().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7f { ' ' } else { c }).collect();
    let s = s.trim();
    if s.is_empty() {
        return missing();
    }
    if s.chars().count() > max {
        return err(Reason::TooLong, format!("{what} is longer than {max} characters"));
    }
    Ok(Some(s.to_string()))
}

/// The identity folder `<store>/seal/` with the key protection the platform offers.
pub struct IdentityStore {
    dir: PathBuf,
    os: Option<Box<dyn KeyProtector>>,
    /// /Prop_Build /App /REx
    pub app_version: String,
    cached: Mutex<Option<(String, PrivKey)>>,
}

struct Record {
    meta: IdentityMeta,
    cert_der: Vec<u8>,
    chain_ders: Vec<Vec<u8>>,
    ci: CertInfo,
}

fn meta_ms(v: &Option<serde_json::Value>) -> Option<i64> {
    v.as_ref().and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
}

impl IdentityStore {
    /// `dir` is `<store>/seal`; `os` the OS key protector, `None` = key.secret file protection
    pub fn new(dir: impl Into<PathBuf>, os: Option<Box<dyn KeyProtector>>) -> Self {
        IdentityStore { dir: dir.into(), os, app_version: String::new(), cached: Mutex::new(None) }
    }

    /// The store's seal folder as the current app sets it up: the OS protector unless the store is a
    /// test home (`PDFE_HOME_OVERRIDE`) without `PDFE_SEAL_SAFESTORAGE=1`.
    pub fn for_store(store_dir: &Path) -> Self {
        let test_home = std::env::var_os("PDFE_HOME_OVERRIDE").is_some();
        let use_os = !test_home || std::env::var("PDFE_SEAL_SAFESTORAGE").as_deref() == Ok("1");
        let os = if use_os { crate::protect::os_protector(store_dir) } else { None };
        IdentityStore::new(store_dir.join("seal"), os)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn file(&self, n: &str) -> PathBuf {
        self.dir.join(n)
    }

    fn load(&self) -> Option<Record> {
        let meta: IdentityMeta = serde_json::from_str(&std::fs::read_to_string(self.file("identity.json")).ok()?).ok()?;
        let pem = std::fs::read_to_string(self.file("cert.pem")).ok()?;
        let cert_der = ders_of(&pem).into_iter().next()?;
        let ci = CertInfo::parse(&cert_der).ok()?;
        let chain_ders = ders_of(&std::fs::read_to_string(self.file("chain.pem")).unwrap_or_default());
        Some(Record { meta, cert_der, chain_ders, ci })
    }

    fn public_of(r: &Record) -> PublicIdentity {
        PublicIdentity {
            name: r.meta.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| r.ci.name.clone()),
            org: r.meta.org.clone().or_else(|| r.ci.org.clone()).filter(|s| !s.is_empty()),
            email: r.meta.email.clone().or_else(|| r.ci.email.clone()).filter(|s| !s.is_empty()),
            fingerprint: r.ci.fingerprint.clone(),
            created_at: meta_ms(&r.meta.created_at),
            not_after: r.ci.not_after,
            imported: r.meta.imported,
            protected: r.meta.protected.clone(),
        }
    }

    /// The current identity, or None
    pub fn identity(&self) -> Option<PublicIdentity> {
        self.load().as_ref().map(Self::public_of)
    }

    fn encrypt_key(&self, key_der: &[u8]) -> Result<(Protection, Vec<u8>)> {
        if let Some(os) = &self.os {
            if let Ok(b) = os.wrap(key_der) {
                return Ok((Protection::Os, b));
            } // else fall back to a key file
        }
        let fp = FileProtector::new(&self.dir);
        Ok((Protection::File, fp.wrap(key_der)?))
    }

    fn decrypt_key(&self, blob: &[u8]) -> Result<Vec<u8>> {
        if blob.starts_with(MAGIC_OS) {
            let Some(os) = &self.os else {
                return err(Reason::Key, "the sealer key is protected by the system keychain, which is not available");
            };
            return os.unwrap(blob);
        }
        if blob.starts_with(MAGIC_FILE) {
            return FileProtector::new(&self.dir).unwrap(blob);
        }
        err(Reason::Key, "unknown sealer key format")
    }

    fn save(&self, key_der: &[u8], cert_der: &[u8], chain_ders: &[Vec<u8>], mut meta: IdentityMeta) -> Result<PublicIdentity> {
        let io = |e: std::io::Error| SealError::new(Reason::Io, e.to_string());
        std::fs::create_dir_all(&self.dir).map_err(io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700));
        }
        let (prot, blob) = self.encrypt_key(key_der)?;
        *self.cached.lock().unwrap() = None;
        write_atomic(&self.file("key.bin"), &blob, true)?;
        if prot == Protection::Os {
            let _ = std::fs::remove_file(self.file("key.secret"));
        }
        write_atomic(&self.file("cert.pem"), pem_of(cert_der).as_bytes(), false)?;
        if chain_ders.is_empty() {
            let _ = std::fs::remove_file(self.file("chain.pem"));
        } else {
            write_atomic(&self.file("chain.pem"), chain_ders.iter().map(|d| pem_of(d)).collect::<String>().as_bytes(), false)?;
        }
        meta.version = Some(serde_json::json!(1));
        meta.protected = Some(prot.as_str().into());
        let json = serde_json::to_string_pretty(&meta).map_err(|e| SealError::new(Reason::Io, e.to_string()))? + "\n";
        write_atomic(&self.file("identity.json"), json.as_bytes(), false)?;
        self.identity().ok_or_else(|| SealError::new(Reason::Io, "the identity can't be read back"))
    }

    fn unlock_record(&self, r: &Record) -> Result<PrivKey> {
        if let Some((fp, k)) = self.cached.lock().unwrap().as_ref() {
            if *fp == r.ci.fingerprint {
                return Ok(k.clone());
            }
        }
        let blob = std::fs::read(self.file("key.bin")).map_err(|_| SealError::new(Reason::Key, "the sealer's private key is missing"))?;
        let mut key_der = self.decrypt_key(&blob)?;
        let key = PrivKey::from_pkcs8(&key_der).map_err(|_| SealError::new(Reason::Key, "the sealer's private key is damaged"));
        zeroize::Zeroize::zeroize(&mut key_der);
        let key = key?;
        if !pki::check_key_pair(&key, &r.cert_der)? {
            return err(Reason::Key, "the sealer's private key does not match its certificate");
        }
        *self.cached.lock().unwrap() = Some((r.ci.fingerprint.clone(), key.clone()));
        Ok(key)
    }

    /// The identity with its private key (for sealing)
    pub fn unlock(&self) -> Result<Identity> {
        let r = self.load().ok_or_else(|| SealError::new(Reason::NoIdentity, "create a sealer identity first"))?;
        let key = self.unlock_record(&r)?;
        Ok(Identity { public: Self::public_of(&r), cert_der: r.cert_der, chain_ders: r.chain_ders, key })
    }

    pub fn create_identity(&self, name: &str, org: Option<&str>, email: Option<&str>, replace: bool) -> Result<PublicIdentity> {
        let name = clean_text(Some(name), "name", 64, true)?.unwrap();
        let org = clean_text(org, "org", 64, false)?;
        let email = clean_text(email, "email", 128, false)?;
        if let Some(e) = &email {
            let parts: Vec<&str> = e.split('@').collect();
            if parts.len() != 2 || parts.iter().any(|p| p.is_empty() || p.chars().any(char::is_whitespace)) {
                return err(Reason::BadEmail, "email is not an e-mail address");
            }
            if e.bytes().any(|b| !(0x20..=0x7e).contains(&b)) {
                return err(Reason::BadEmail, "email must be plain ASCII");
            }
        }
        if !replace && self.load().is_some() {
            return err(Reason::Exists, "a sealer identity already exists (pass replace to make a new one)");
        }
        let n = pki::create_self_signed(&name, org.as_deref(), email.as_deref())?;
        let meta = IdentityMeta { name: Some(name), created_at: Some(serde_json::json!(crate::time::now_ms())), imported: false, org, email, ..Default::default() };
        self.save(&n.key_der, &n.cert_der, &[], meta)
    }

    /// Backup as a password-protected .p12
    pub fn export_identity(&self, password: &str) -> Result<Vec<u8>> {
        if password.is_empty() {
            return err(Reason::NeedPassword, "a password is required");
        }
        let r = self.load().ok_or_else(|| SealError::new(Reason::NoIdentity, "there is no sealer identity to back up"))?;
        let key = self.unlock_record(&r)?;
        p12::export_p12(&key.to_pkcs8(), &r.cert_der, &r.chain_ders, password, &p12::friendly_name_for(&r.ci, r.meta.name.as_deref()))
    }

    /// Replaces the current identity with the one in a .p12/.pfx (a backup, or the user's own certificate)
    pub fn import_identity(&self, bytes: &[u8], password: &str) -> Result<PublicIdentity> {
        if bytes.is_empty() {
            return err(Reason::NotBytes, "the .p12/.pfx file must be bytes");
        }
        if bytes.len() > 1024 * 1024 {
            return err(Reason::NotP12, "a .p12/.pfx over 1 MB is not a certificate file");
        }
        let c = p12::import_p12(bytes, password)?;
        let d = describe_cert(&c.cert_der)?;
        crate::cert::check_not_expired(&d.info)?;
        let now = crate::time::now_ms();
        let meta = IdentityMeta {
            name: Some(if d.info.name.is_empty() { "?".into() } else { d.info.name.clone() }),
            created_at: Some(serde_json::json!(if d.ours { d.info.not_before.unwrap_or(now) } else { now })),
            imported: !d.ours,
            org: d.info.org.clone(),
            email: d.info.email.clone(),
            ..Default::default()
        };
        self.save(&c.key_der, &c.cert_der, &c.chain_ders, meta)
    }

    pub fn remove_identity(&self) -> Result<()> {
        *self.cached.lock().unwrap() = None;
        for n in ["identity.json", "key.bin", "key.secret", "cert.pem", "chain.pem"] {
            match std::fs::remove_file(self.file(n)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return err(Reason::Io, e.to_string()),
            }
        }
        Ok(())
    }

    /// Seals with the stored identity (seal.js `sign`); `lang` picks the default reason ("en" or Korean)
    pub fn sign(&self, pdf: &[u8], reason: Option<&str>, location: Option<&str>, lang: &str) -> Result<Vec<u8>> {
        let r = self.load().ok_or_else(|| SealError::new(Reason::NoIdentity, "create a sealer identity first"))?;
        if r.ci.not_after.map(|na| na < crate::time::now_ms()).unwrap_or(false) {
            return err(Reason::IdentityExpired, "the sealer certificate has expired; make a new one");
        }
        let key = self.unlock_record(&r)?;
        let reason = clean_text(reason, "reason", 200, false)?.unwrap_or_else(|| if lang == "en" { DEFAULT_REASON_EN } else { DEFAULT_REASON_KO }.into());
        let location = clean_text(location, "location", 200, false)?;
        let o = SealOptions {
            name: Some(r.meta.name.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| r.ci.name.clone())),
            reason: Some(reason),
            location,
            app_name: Some("Sealworks".into()),
            app_version: Some(self.app_version.clone()).filter(|s| !s.is_empty()),
            ..Default::default()
        };
        seal_pdf(pdf, &key, &r.cert_der, &r.chain_ders, &o)
    }

    /// Verifies a PDF; `mine` compares with this store's identity
    pub fn verify(&self, pdf: &[u8], trusted: Vec<(String, String)>) -> Result<VerifyReport> {
        let my = self.load().map(|r| r.ci.fingerprint);
        verify_pdf(pdf, &VerifyOptions { my_fingerprint: my, trusted })
    }
}
