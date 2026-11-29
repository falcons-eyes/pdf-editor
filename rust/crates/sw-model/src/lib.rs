//! sw-model: the shared data model of Sealworks (see rust/ARCHITECTURE.md).
//!
//! These types mirror what the current app (`web/pdf-editor.html` inside Electron or Capacitor) keeps
//! in its data store, so the store files load unchanged:
//!
//! | file              | Rust type            | JS source                                   |
//! |-------------------|----------------------|---------------------------------------------|
//! | `documents.json`  | `Vec<Doc>`           | `S.docs` (`openPdfBytes`, `performSave`)    |
//! | `library.json`    | `Vec<Asset>`         | `userAssets().map(metaOf)` (no `src`)       |
//! | `prefs.json`      | `Prefs` (or `null`)  | `S.prefs` (`DEFAULT_PREFS` + changes)       |
//! | `forms.json`      | `Vec<Form>`          | `FORMS.list` (`saveFormFromDoc`)            |
//! | `seal-log.json`   | `Vec<SealLogRecord>` | `LOG.list` (`logSave`)                      |
//!
//! Rules every type follows:
//! - field names exactly as in the JSON (camelCase, via `#[serde(rename)]`);
//! - every object keeps the keys this crate does not know in `extra` (`#[serde(flatten)]`, in the
//!   order they were written: serde_json's `preserve_order` is on), so a load and save never drops
//!   what the Electron app (or a newer version of it) wrote;
//! - a key the JS writes as `null` is a [`Maybe`], which tells "absent" from "null" apart, so a round
//!   trip neither adds nor drops keys;
//! - numbers are written the way JavaScript's `JSON.stringify` writes them when serialised with
//!   [`json::to_js_vec`] / [`json::to_js_string`] (`100`, not `100.0`; `1e-7`, `1e+21`).
//!
//! Geometry (see [`Item`]): PDF points (1/72 inch), in the page's displayed space (after the
//! page's `/Rotate`, relative to the crop box), origin at the top-left corner, y growing downwards.

pub mod asset;
pub mod doc;
pub mod error;
pub mod form;
pub mod item;
pub mod json;
pub mod maybe;
pub mod page_text;
pub mod prefs;
pub mod seal_log;

pub use asset::{Asset, Tpl};
pub use doc::{Doc, DocEdit, Export, ExportLogEntry, FileStamp, SealedInfo, MAX_EXPORT_LOG};
pub use error::{Error, Result};
pub use form::{Form, FormPrint, Kiosk, PageSize};
pub use item::{Fx, Gan, Item, Slot};
pub use maybe::Maybe;
pub use page_text::{CharQuad, PageText};
pub use prefs::{fp_key, Prefs, TrustedSealer};
pub use seal_log::{LogItem, SealLogRecord, Sealer, LOG_MAX};

/// Unknown keys of a JSON object, in the order they were read.
pub type Extra = serde_json::Map<String, serde_json::Value>;

/// A new id the way the page makes them (`uid()`: 8 random base-36 characters, then the last 4
/// base-36 digits of the time in ms). Not cryptographic; ids only have to be unique in one store.
pub fn uid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let ms = now.as_millis() as u64;
    // splitmix64 over time, a counter and the address of a stack value: enough spread for ids
    let mut z = (now.as_nanos() as u64)
        ^ COUNTER.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed)
        ^ ((&ms as *const u64 as u64).rotate_left(32))
        ^ (std::process::id() as u64) << 17;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let mut out = String::with_capacity(12);
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    for _ in 0..8 {
        out.push(digits[(z % 36) as usize] as char);
        z /= 36;
    }
    let mut t = String::new();
    let mut m = ms;
    while m > 0 {
        t.insert(0, digits[(m % 36) as usize] as char);
        m /= 36;
    }
    out.push_str(&t[t.len().saturating_sub(4)..]);
    out
}

/// Milliseconds since the Unix epoch (`Date.now()`).
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn uid_shape() {
        let a = super::uid();
        let b = super::uid();
        assert_eq!(a.len(), 12);
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase()));
    }
}
