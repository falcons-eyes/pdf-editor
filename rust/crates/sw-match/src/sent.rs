//! Copies of what was actually sent: every export or seal keeps the final file in `<store>/sent/<sha256>.pdf`
//! and a line in `sent/index.json`, so a returned paper copy always has its original. On by default; the
//! `keepSent` pref (false) turns it off. Copies older than a year, or of documents no longer in the Library,
//! are cleaned up.

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use sw_model::Prefs;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SentEntry {
    pub sha256: String,
    #[serde(rename = "docId")]
    pub doc_id: String,
    /// RFC 3339, UTC.
    pub at: String,
    #[serde(rename = "atUnix")]
    pub at_unix: u64,
    pub sealed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

fn dir(store_dir: &Path) -> PathBuf {
    store_dir.join("sent")
}

fn index_path(store_dir: &Path) -> PathBuf {
    dir(store_dir).join("index.json")
}

/// The pref (`keepSent`, true when absent). Read from the prefs' unknown keys, so prefs.json round-trips.
pub fn keep_sent_enabled(prefs: &Prefs) -> bool {
    prefs.extra.get("keepSent").and_then(|v| v.as_bool()).unwrap_or(true)
}

fn read_index(store_dir: &Path) -> Vec<SentEntry> {
    std::fs::read(index_path(store_dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_index(store_dir: &Path, list: &[SentEntry]) -> Result<()> {
    let p = index_path(store_dir);
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list).map_err(|e| Error::Store(e.to_string()))?)
        .and_then(|_| std::fs::rename(&tmp, &p))
        .map_err(|e| Error::Store(e.to_string()))
}

fn now() -> (String, u64) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    (rfc3339(secs), secs)
}

/// Seconds since 1970 as `YYYY-MM-DDTHH:MM:SSZ` (civil-from-days).
pub fn rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem / 60 % 60, rem % 60)
}

/// Keep a copy of an exported file. `None` when the pref is off. The same bytes are kept once.
pub fn keep_sent(store_dir: &Path, prefs: &Prefs, doc_id: &str, bytes: &[u8], sealed: bool, to: Option<&str>) -> Result<Option<SentEntry>> {
    if !keep_sent_enabled(prefs) {
        return Ok(None);
    }
    std::fs::create_dir_all(dir(store_dir)).map_err(|e| Error::Store(e.to_string()))?;
    let sha: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let file = dir(store_dir).join(format!("{sha}.pdf"));
    if !file.exists() {
        let tmp = file.with_extension("tmp");
        std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, &file)).map_err(|e| Error::Store(e.to_string()))?;
    }
    let mut list = read_index(store_dir);
    if let Some(e) = list.iter().find(|e| e.sha256 == sha && e.doc_id == doc_id) {
        return Ok(Some(e.clone()));
    }
    let (at, at_unix) = now();
    let e = SentEntry { sha256: sha, doc_id: doc_id.into(), at, at_unix, sealed, to: to.map(str::to_string) };
    list.push(e.clone());
    write_index(store_dir, &list)?;
    Ok(Some(e))
}

/// The kept copies of one document, oldest first.
pub fn sent_for(store_dir: &Path, doc_id: &str) -> Vec<SentEntry> {
    read_index(store_dir).into_iter().filter(|e| e.doc_id == doc_id).collect()
}

pub fn all_sent(store_dir: &Path) -> Vec<SentEntry> {
    read_index(store_dir)
}

/// The bytes of a kept copy.
pub fn sent_bytes(store_dir: &Path, e: &SentEntry) -> Option<Vec<u8>> {
    std::fs::read(dir(store_dir).join(format!("{}.pdf", e.sha256))).ok()
}

/// Remove copies older than `max_age_days` or whose document is not in `live_doc_ids`; returns how many.
pub fn cleanup(store_dir: &Path, max_age_days: u32, live_doc_ids: &HashSet<String>) -> Result<usize> {
    let (_, now) = now();
    let cutoff = now.saturating_sub(max_age_days as u64 * 86_400);
    let (keep, drop): (Vec<SentEntry>, Vec<SentEntry>) = read_index(store_dir).into_iter().partition(|e| e.at_unix >= cutoff && live_doc_ids.contains(&e.doc_id));
    for e in &drop {
        if !keep.iter().any(|k| k.sha256 == e.sha256) {
            let _ = std::fs::remove_file(dir(store_dir).join(format!("{}.pdf", e.sha256)));
        }
    }
    write_index(store_dir, &keep)?;
    Ok(drop.len())
}

/// What an export does: keep the copy, fingerprint it, and save the fingerprint record.
pub fn on_export(
    store_dir: &Path,
    prefs: &Prefs,
    doc_id: &str,
    bytes: &[u8],
    sealed: bool,
    to: Option<&str>,
    engine: &dyn sw_ocr::OcrEngine,
) -> Result<Option<SentEntry>> {
    let e = keep_sent(store_dir, prefs, doc_id, bytes, sealed, to)?;
    let print = crate::print::build_print(bytes, engine)?;
    let k = sw_index::index_key(store_dir).map_err(|e| Error::Store(e.to_string()))?;
    crate::records::save_record(store_dir, &k, &print)?;
    Ok(e)
}
