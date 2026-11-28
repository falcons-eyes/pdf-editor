//! Settings (`prefs.json`).

use crate::Extra;
use serde::{Deserialize, Serialize};

/// `S.prefs`: `DEFAULT_PREFS` (`{ lastDir: {}, recentDirs: [], railHidden: false, openAfterSave: false,
/// homeSide: false, editorSide: true }`) merged with what was changed. `prefs.json` may also hold
/// `null` (nothing saved yet): load it as `Option<Prefs>` and use `unwrap_or_default()`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    /// the last folder per purpose: `{ save, log, cert, many, kiosk, … }` → page path
    #[serde(rename = "lastDir", default)]
    pub last_dir: Extra,
    /// the file browser's recent folders (page paths, newest first, at most 6)
    #[serde(rename = "recentDirs", default)]
    pub recent_dirs: Vec<String>,
    #[serde(rename = "railHidden", default)]
    pub rail_hidden: bool,
    #[serde(rename = "openAfterSave", default)]
    pub open_after_save: bool,
    #[serde(rename = "homeSide", default)]
    pub home_side: bool,
    #[serde(rename = "editorSide", default = "yes")]
    pub editor_side: bool,
    /// `"ko"` or `"en"`, once chosen in the app (otherwise the system's language)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// 1.3 seal: "seal when saving" was on last time
    #[serde(rename = "sealOnSave", default, skip_serializing_if = "Option::is_none")]
    pub seal_on_save: Option<bool>,
    /// 1.3: add the No AI notice (XMP) when saving
    #[serde(rename = "aiNotice", default, skip_serializing_if = "Option::is_none")]
    pub ai_notice: Option<bool>,
    /// 1.3: and the visible line on every page
    #[serde(rename = "aiLine", default, skip_serializing_if = "Option::is_none")]
    pub ai_line: Option<bool>,
    /// 1.3 cover: `"black"` or `"white"`
    #[serde(rename = "coverFill", default, skip_serializing_if = "Option::is_none")]
    pub cover_fill: Option<String>,
    /// 1.3 pages: images per page
    #[serde(rename = "sheetPer", default, skip_serializing_if = "Option::is_none")]
    pub sheet_per: Option<u32>,
    /// 1.3 seal: people I trust
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trusted: Option<Vec<TrustedSealer>>,
    #[serde(rename = "examplesOpen", default, skip_serializing_if = "Option::is_none")]
    pub examples_open: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn yes() -> bool {
    true
}

impl Default for Prefs {
    /// `DEFAULT_PREFS`
    fn default() -> Self {
        Prefs {
            last_dir: Extra::new(),
            recent_dirs: Vec::new(),
            rail_hidden: false,
            open_after_save: false,
            home_side: false,
            editor_side: true,
            lang: None,
            seal_on_save: None,
            ai_notice: None,
            ai_line: None,
            cover_fill: None,
            sheet_per: None,
            trusted: None,
            examples_open: None,
            extra: Extra::new(),
        }
    }
}

impl Prefs {
    /// `lastDir[kind]` when it is a path
    pub fn last_dir(&self, kind: &str) -> Option<&str> {
        self.last_dir.get(kind).and_then(|v| v.as_str())
    }
    pub fn set_last_dir(&mut self, kind: &str, dir: impl Into<String>) {
        self.last_dir.insert(kind.to_string(), serde_json::Value::String(dir.into()));
    }
    /// puts `dir` first in `recentDirs` (at most 6, as the page does)
    pub fn push_recent_dir(&mut self, dir: impl Into<String>) {
        let dir = dir.into();
        self.recent_dirs.retain(|d| *d != dir);
        self.recent_dirs.insert(0, dir);
        self.recent_dirs.truncate(6);
    }
    /// a trusted sealer by fingerprint (compared on hex digits only, case-insensitive: `fpKey`)
    pub fn trusted_of(&self, fingerprint: &str) -> Option<&TrustedSealer> {
        let k = fp_key(fingerprint);
        if k.is_empty() {
            return None;
        }
        self.trusted.as_ref()?.iter().find(|t| fp_key(&t.fingerprint) == k)
    }
}

/// the page's `fpKey`: hex digits only, upper case
pub fn fp_key(fp: &str) -> String {
    fp.chars().filter(|c| c.is_ascii_hexdigit()).map(|c| c.to_ascii_uppercase()).collect()
}

/// `{ fingerprint, label, addedAt }`: a seal the person said they trust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrustedSealer {
    pub fingerprint: String,
    #[serde(default)]
    pub label: String,
    #[serde(rename = "addedAt", default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<i64>,
    #[serde(flatten)]
    pub extra: Extra,
}
