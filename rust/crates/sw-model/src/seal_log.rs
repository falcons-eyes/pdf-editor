//! The seal and stamp log (사용 기록, `seal-log.json`).

use crate::{Extra, Maybe};
use serde::{Deserialize, Serialize};

/// The page keeps the last 1,000 records (`LOG_MAX`), oldest first.
pub const LOG_MAX: usize = 1000;

/// One sealed save, or a save that used an item marked "log every use" (`logSave`):
/// `{ at, file, path, size, sha256, sealed, sealer: { name, org, fingerprint } | null, doc, items: [{ name, kind }] }`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SealLogRecord {
    /// ms since the epoch
    pub at: i64,
    /// the saved file's name
    #[serde(default)]
    pub file: String,
    /// where it was written (page path), `null` for a download
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub path: Maybe<String>,
    /// bytes
    #[serde(default)]
    pub size: u64,
    /// full SHA-256 of the saved bytes, lower-case hex (64 characters); `null` if it couldn't be computed
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub sha256: Maybe<String>,
    #[serde(default)]
    pub sealed: bool,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub sealer: Maybe<Sealer>,
    /// the source document's name
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub doc: Maybe<String>,
    /// the Library items used (each once)
    #[serde(default)]
    pub items: Vec<LogItem>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `sealer: { name, org, fingerprint }`
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Sealer {
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub name: Maybe<String>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub org: Maybe<String>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub fingerprint: Maybe<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `{ name, kind }`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogItem {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: String,
    #[serde(flatten)]
    pub extra: Extra,
}
