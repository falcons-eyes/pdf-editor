//! A Library (보관함) document record (`documents.json`).

use crate::{Extra, Item, Maybe};
use serde::{Deserialize, Serialize};

/// The page keeps the last 20 saved files per document (`exportLog.slice(-20)`).
pub const MAX_EXPORT_LOG: usize = 20;

/// A document the app opened. The app works on its own copy (`docs/<id>.pdf`, `copy: true`) and
/// keeps the items placed last time; for the original (`source`) and the last saved file (`export`)
/// it remembers a fingerprint to notice moves and edits made outside the app.
///
/// JSON (`openPdfBytes`): `{ id, name, pages, size, addedAt, openedAt, editedAt, overlays, source,
/// copy, copyHash, export, exportedOverlays, exportLog, fields?, edit? }`. Thumbnail:
/// `thumbs/<id>.jpg`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub id: String,
    /// file name as shown (with `.pdf`)
    #[serde(default)]
    pub name: String,
    /// page count
    #[serde(default)]
    pub pages: u32,
    /// bytes
    #[serde(default)]
    pub size: u64,
    #[serde(rename = "addedAt", default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<i64>,
    #[serde(rename = "openedAt", default, skip_serializing_if = "Option::is_none")]
    pub opened_at: Option<i64>,
    /// last change to the items (`null` until then)
    #[serde(rename = "editedAt", default, skip_serializing_if = "Maybe::is_absent")]
    pub edited_at: Maybe<i64>,
    /// the items as placed (autosaved)
    #[serde(default)]
    pub overlays: Vec<Item>,
    /// the original file, where it was opened from (`null` when unknown)
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub source: Maybe<FileStamp>,
    /// `docs/<id>.pdf` holds the app's copy
    #[serde(default)]
    pub copy: bool,
    /// [`FileStamp::hash`] of the copy
    #[serde(rename = "copyHash", default, skip_serializing_if = "Maybe::is_absent")]
    pub copy_hash: Maybe<String>,
    /// the file written last by "save as file" (`null` until then)
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub export: Maybe<Export>,
    /// the items as they were when `export` was written (to tell whether there is unsaved work)
    #[serde(rename = "exportedOverlays", default, skip_serializing_if = "Maybe::is_absent")]
    pub exported_overlays: Maybe<Vec<Item>>,
    /// the last [`MAX_EXPORT_LOG`] files saved from this document
    #[serde(rename = "exportLog", default, skip_serializing_if = "Option::is_none")]
    pub export_log: Option<Vec<ExportLogEntry>>,
    /// 1.3 stamps: this document's field values `{ name: value }`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fields: Option<Extra>,
    /// 1.3 pages: the pages were changed in the app (the copy differs from the original)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit: Option<DocEdit>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Doc {
    /// A new record as `openPdfBytes` makes it (`copyHash` is the content hash, see
    /// `FileStamp::hash`).
    pub fn new(name: impl Into<String>, pages: u32, size: u64, copy_hash: Option<String>, now_ms: i64) -> Self {
        Doc {
            id: crate::uid(),
            name: name.into(),
            pages,
            size,
            added_at: Some(now_ms),
            opened_at: Some(now_ms),
            edited_at: Maybe::Null,
            overlays: Vec::new(),
            source: Maybe::Null,
            copy: false,
            copy_hash: copy_hash.into(),
            export: Maybe::Null,
            exported_overlays: Maybe::Null,
            export_log: Some(Vec::new()),
            fields: None,
            edit: None,
            extra: Extra::new(),
        }
    }

    /// Brings a record written by the first versions up to date (the page's `migrateRecord`):
    /// `{ path, savedPath, savedName, savedAt, savedOverlays }` become `source`, `export`,
    /// `exportedOverlays` and `exportLog`. Returns whether anything changed.
    pub fn migrate(&mut self) -> bool {
        let mut changed = false;
        let take = |extra: &mut Extra, k: &str| extra.shift_remove(k);
        let path = take(&mut self.extra, "path");
        let saved_path = take(&mut self.extra, "savedPath");
        let saved_name = take(&mut self.extra, "savedName");
        let saved_at = take(&mut self.extra, "savedAt");
        let saved_overlays = take(&mut self.extra, "savedOverlays");
        let truthy = |v: &Option<serde_json::Value>| match v {
            None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => false,
            Some(serde_json::Value::String(s)) => !s.is_empty(),
            Some(serde_json::Value::Number(n)) => n.as_f64() != Some(0.0),
            Some(_) => true,
        };
        let any = path.is_some() || saved_path.is_some() || saved_name.is_some() || saved_at.is_some() || saved_overlays.is_some();
        if truthy(&path) && self.source.is_none() {
            if let Some(serde_json::Value::String(p)) = &path {
                self.source = Maybe::Some(FileStamp { path: Maybe::Some(p.clone()), ..FileStamp::default() });
                changed = true;
            }
        }
        if truthy(&saved_at) && self.export.is_none() {
            let s = |v: &Option<serde_json::Value>| match v {
                Some(serde_json::Value::String(s)) if !s.is_empty() => Maybe::Some(s.clone()),
                _ => Maybe::Null,
            };
            self.export = Maybe::Some(Export {
                path: s(&saved_path),
                name: s(&saved_name),
                at: saved_at.as_ref().and_then(|v| v.as_f64()).map(|v| v as i64),
                ..Export::default()
            });
            changed = true;
        }
        if truthy(&saved_overlays) && self.exported_overlays.is_none() {
            if let Some(v) = saved_overlays {
                if let Ok(items) = serde_json::from_value::<Vec<Item>>(v) {
                    self.exported_overlays = Maybe::Some(items);
                    changed = true;
                }
            }
        }
        if self.export_log.is_none() {
            self.export_log = Some(match self.export.get() {
                Some(e) => vec![ExportLogEntry {
                    name: e.name.clone(),
                    path: e.path.clone(),
                    at: e.at,
                    part: None,
                    text_free: None,
                    sealed: None,
                    extra: Extra::new(),
                }],
                None => Vec::new(),
            });
            changed = true;
        }
        changed || any
    }

    /// The pages were changed in the app (`edit` set): open the app's copy, not the original.
    pub fn pages_edited(&self) -> bool {
        self.edit.is_some()
    }
}

/// Where a file was and what it was like when the app last looked (`fingerprintPath`):
/// `{ path, size, mtime, hash }`.
///
/// - `path`: the page's path namespace (`"~/Documents/a.pdf"` for files under the home folder,
///   `"/Volumes/…"` or `"/C:/…"` otherwise; see `sw_store::paths`), `null` for a download;
/// - `size`: bytes; `mtime`: `stat().mtimeMs` (ms since the epoch, with a fraction);
/// - `hash`: the first 16 bytes of the SHA-256 of the contents, lower-case hex (32 characters).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct FileStamp {
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub path: Maybe<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub mtime: Maybe<f64>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub hash: Maybe<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The file saved last: a [`FileStamp`] plus `{ name, at, sealed? }` (`performSave`:
/// `{ ...fp, name, at, ...seal }`, or `{ path: null, name, at, size, hash, sealed? }` for a download).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Export {
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub path: Maybe<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub mtime: Maybe<f64>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub hash: Maybe<String>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub name: Maybe<String>,
    /// ms since the epoch
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// 1.3 seal: the file was sealed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<SealedInfo>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Export {
    /// the fingerprint part, for change detection
    pub fn stamp(&self) -> FileStamp {
        FileStamp { path: self.path.clone(), size: self.size, mtime: self.mtime.clone(), hash: self.hash.clone(), extra: Extra::new() }
    }
}

/// `sealed: { at, fingerprint, name }`
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct SealedInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// the sealer's certificate fingerprint, `"XXXX XXXX …"`
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub fingerprint: Maybe<String>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub name: Maybe<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `exportLog` entry: `{ name, path, at, part?, textFree?, sealed? }` (`sealed` is `true` here).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportLogEntry {
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub name: Maybe<String>,
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub path: Maybe<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    /// only some pages were saved
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<bool>,
    /// a text-free copy
    #[serde(rename = "textFree", default, skip_serializing_if = "Option::is_none")]
    pub text_free: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sealed: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `edit: { at }` (1.3 pages)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DocEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<i64>,
    #[serde(flatten)]
    pub extra: Extra,
}
