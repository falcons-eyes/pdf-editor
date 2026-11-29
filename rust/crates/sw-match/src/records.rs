//! Fingerprint records on the device, `<store>/prints/<hex doc digest>.bin`: the full print (text too, so a
//! returned copy can be checked even after the PDF is gone), with personal numbers replaced by their HMAC,
//! encrypted with AES-256-GCM under a key derived from the index key for records only, with the file's
//! name (the document digest) as associated data. The GCM tag is the tamper check: an edited record, or one
//! copied over another document's name, does not decrypt and is ignored.

use crate::print::DocPrint;
use crate::{Error, Result};
use aes_gcm::aead::{Aead, KeyInit};
use std::path::{Path, PathBuf};
use sw_index::pii::mask_pii;
use sw_index::IndexKey;

const MAGIC: &[u8] = b"SWPR2\n";
const KEY_LABEL: &str = "sealworks print record v2";

fn cipher(k: &IndexKey) -> aes_gcm::Aes256Gcm {
    aes_gcm::Aes256Gcm::new((&sw_index::keys::derive_key(k, KEY_LABEL)).into())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn prints_dir(store_dir: &Path) -> PathBuf {
    store_dir.join("prints")
}

/// Save (or replace) the record of `p`; returns its path.
pub fn save_record(store_dir: &Path, k: &IndexKey, p: &DocPrint) -> Result<PathBuf> {
    let mut masked = p.clone();
    for pg in &mut masked.pages {
        for l in &mut pg.lines {
            l.text = mask_pii(&l.text, k);
        }
    }
    let plain = serde_json::to_vec(&masked).map_err(|e| Error::Store(e.to_string()))?;
    let mut nonce = [0u8; 12];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut nonce);
    let name = hex(&p.doc_digest);
    let ct = cipher(k)
        .encrypt((&nonce).into(), aes_gcm::aead::Payload { msg: plain.as_slice(), aad: name.as_bytes() })
        .map_err(|_| Error::Store("encryption failed".into()))?;
    let dir = prints_dir(store_dir);
    std::fs::create_dir_all(&dir).map_err(|e| Error::Store(e.to_string()))?;
    let path = dir.join(format!("{name}.bin"));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, [MAGIC, &nonce, &ct].concat()).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| Error::Store(e.to_string()))?;
    Ok(path)
}

fn open(k: &IndexKey, raw: &[u8], name: &str) -> Result<DocPrint> {
    let bad = || Error::Tampered(format!("{name}: does not verify"));
    let body = raw.strip_prefix(MAGIC).ok_or_else(bad)?;
    if body.len() < 12 + 16 {
        return Err(bad());
    }
    let (nonce, ct) = body.split_at(12);
    let aad = name.strip_suffix(".bin").unwrap_or(name);
    let plain = cipher(k).decrypt(nonce.into(), aes_gcm::aead::Payload { msg: ct, aad: aad.as_bytes() }).map_err(|_| bad())?;
    serde_json::from_slice(&plain).map_err(|_| bad())
}

/// Every record, each decrypted and verified (an edited one is `Err(Tampered)`), newest first by file time.
pub fn load_records(store_dir: &Path, k: &IndexKey) -> Vec<Result<DocPrint>> {
    let Ok(rd) = std::fs::read_dir(prints_dir(store_dir)) else { return vec![] };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "bin"))
        .map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), p))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files
        .into_iter()
        .map(|(_, p)| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            std::fs::read(&p).map_err(|e| Error::Store(e.to_string())).and_then(|raw| open(k, &raw, &name))
        })
        .collect()
}
