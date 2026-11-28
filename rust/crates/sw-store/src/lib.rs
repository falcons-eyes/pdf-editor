//! sw-store: the data store, compatible with the files the current app writes
//! (see rust/ARCHITECTURE.md and the `Store` object in `web/pdf-editor.html`).
//!
//! ```text
//! <store>/                      macOS ~/Library/Application Support/PDF Editor, Windows %APPDATA%\PDF Editor,
//!                               Android <filesDir>/store, or $PDFE_HOME_OVERRIDE/Library/Application Support/PDF Editor
//!   prefs.json                  Prefs (or null)
//!   documents.json              [Doc]           the Library (보관함), newest first, at most 300
//!   library.json                [Asset]         Library items without their image (`src`)
//!   seal-log.json               [SealLogRecord] oldest first, at most 1,000
//!   forms.json                  [Form]
//!   docs/<doc id>.pdf           the app's copy of each document (`copy: true`)
//!   thumbs/<doc id>.jpg         first-page thumbnail, 160 px wide, JPEG
//!   library/<asset id>.png|jpg  each Library item's image (by its `mime`)
//!   seal/                       the sealer identity (sw-seal; never written through this crate)
//!   <name>.<uid>.tmp            a JSON write in progress (renamed over <name> when complete)
//!   <name>.damaged-<ms>         a copy of a JSON file that could not be parsed
//! ```
//!
//! JSON files are written like the page writes them (`JSON.stringify`, compact, through a temporary
//! file and a rename), with every object's keys in the order they had on disk, so loading and saving
//! an unchanged store leaves the files byte for byte as they were.

pub mod atomic;
pub mod guard;
pub mod location;
pub mod order;
pub mod paths;
pub mod stamp;

pub use guard::{Allowed, Via, WriteGuard, WriteOp};
pub use location::{android_store_dir, store_dir, store_dir_for, Env, Os, APP_FOLDER, HOME_OVERRIDE_ENV, STORE_PAGE_PATH};
pub use paths::PathMapper;
pub use stamp::{content_hash, file_state, fingerprint, sha256_hex, FileState};

use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use sw_model::{Asset, Doc, Error, Form, Prefs, Result, SealLogRecord, LOG_MAX};

pub const PREFS: &str = "prefs.json";
pub const DOCUMENTS: &str = "documents.json";
pub const LIBRARY: &str = "library.json";
pub const SEAL_LOG: &str = "seal-log.json";
pub const FORMS: &str = "forms.json";
pub const DOCS_DIR: &str = "docs";
pub const THUMBS_DIR: &str = "thumbs";
pub const LIBRARY_DIR: &str = "library";
pub const SEAL_DIR: &str = "seal";
/// What "Import data from the previous version" copies (never `seal/`, never `.electron/`).
pub const IMPORT_ITEMS: [&str; 8] = [PREFS, DOCUMENTS, LIBRARY, SEAL_LOG, FORMS, LIBRARY_DIR, DOCS_DIR, THUMBS_DIR];
/// The Library keeps the newest 300 documents (`MAX_DOCS`).
pub const MAX_DOCS: usize = 300;

/// How often a store file that exists but can't be read is tried again (antivirus, sync apps).
const READ_TRIES: u32 = 5;

/// The data store in one folder.
///
/// A JSON file that exists but can't be read, or whose contents don't have the expected shape, is
/// *blocked*: its load returns [`Error::Blocked`] and it is never saved over in this session (the
/// page does the same, so a passing lock or a newer format never costs the person their data).
/// A file that isn't JSON at all is copied to `<name>.damaged-<ms>` and loads as empty, as the page
/// does.
pub struct Store {
    dir: PathBuf,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    /// each JSON file as last read or written: the key order for the next save
    shapes: HashMap<&'static str, Value>,
    blocked: HashSet<&'static str>,
}

impl Store {
    /// Opens (and creates if needed) the store at `dir` with its `library/`, `thumbs/` and `docs/`
    /// folders, as the page's `useDisk` does.
    pub fn open(dir: impl Into<PathBuf>) -> Result<Store> {
        let dir = dir.into();
        for sub in ["", LIBRARY_DIR, THUMBS_DIR, DOCS_DIR] {
            let d = if sub.is_empty() { dir.clone() } else { dir.join(sub) };
            std::fs::create_dir_all(&d).map_err(|e| Error::io("mkdir", &d, e))?;
        }
        Ok(Store { dir, state: Mutex::new(State::default()) })
    }

    /// Opens the store of this process: `PDFE_HOME_OVERRIDE` if set, else the OS's location.
    pub fn open_default() -> Result<Store> {
        Store::open(location::store_dir()?)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
    /// the sealer identity folder (owned by sw-seal; keep it out of any write grant)
    pub fn seal_dir(&self) -> PathBuf {
        self.dir.join(SEAL_DIR)
    }
    /// A write allowlist whose only root is this store and whose private folder is `seal/`.
    pub fn write_guard(&self) -> WriteGuard {
        let mut g = WriteGuard::new([&self.dir]);
        g.protect(self.seal_dir());
        g
    }
    /// whether `file` (e.g. [`DOCUMENTS`]) is blocked for this session
    pub fn is_blocked(&self, file: &str) -> bool {
        self.state.lock().unwrap().blocked.contains(file)
    }

    // ---------------- JSON files ----------------

    /// `documents.json`, with old records brought up to date (`migrateRecord`).
    pub fn documents(&self) -> Result<Vec<Doc>> {
        let mut docs: Vec<Doc> = self.load_list(DOCUMENTS)?;
        for d in &mut docs {
            d.migrate();
        }
        Ok(docs)
    }
    pub fn save_documents(&self, docs: &[Doc]) -> Result<()> {
        self.save_json(DOCUMENTS, docs)
    }

    /// `library.json`: the Library items (without `src`; see [`Store::asset_image`]).
    pub fn library(&self) -> Result<Vec<Asset>> {
        self.load_list(LIBRARY)
    }
    /// Saves the Library: example items (`sample: true`) are left out and `src` is never written,
    /// as the page's `saveAssets(userAssets())`.
    pub fn save_library(&self, assets: &[Asset]) -> Result<()> {
        let metas: Vec<Asset> = assets.iter().filter(|a| !a.is_sample()).map(Asset::meta).collect();
        self.save_json(LIBRARY, &metas)
    }

    /// `prefs.json`, or the defaults when it is missing or `null`.
    pub fn prefs(&self) -> Result<Prefs> {
        Ok(self.load_json::<Option<Prefs>>(PREFS)?.flatten().unwrap_or_default())
    }
    pub fn save_prefs(&self, prefs: &Prefs) -> Result<()> {
        self.save_json(PREFS, prefs)
    }

    /// `forms.json`
    pub fn forms(&self) -> Result<Vec<Form>> {
        self.load_list(FORMS)
    }
    pub fn save_forms(&self, forms: &[Form]) -> Result<()> {
        self.save_json(FORMS, forms)
    }

    /// `seal-log.json`, oldest first
    pub fn seal_log(&self) -> Result<Vec<SealLogRecord>> {
        self.load_list(SEAL_LOG)
    }
    pub fn save_seal_log(&self, log: &[SealLogRecord]) -> Result<()> {
        self.save_json(SEAL_LOG, log)
    }
    /// Adds a record and keeps the newest [`LOG_MAX`] (the page's `logSave`). Returns the log.
    pub fn append_seal_log(&self, rec: SealLogRecord) -> Result<Vec<SealLogRecord>> {
        let mut log = self.seal_log()?;
        log.push(rec);
        if log.len() > LOG_MAX {
            log.drain(..log.len() - LOG_MAX);
        }
        self.save_seal_log(&log)?;
        Ok(log)
    }

    /// Reads a store JSON file as a raw value (`None` when missing or damaged).
    pub fn load_value(&self, file: &'static str) -> Result<Option<Value>> {
        let Some(bytes) = self.read_file(file)? else { return Ok(None) };
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(v) => {
                self.state.lock().unwrap().shapes.insert(file, v.clone());
                Ok(Some(v))
            }
            Err(_) => {
                // keep a copy of a damaged file, then carry on as if it were empty (the page's readJSON)
                let damaged = self.dir.join(format!("{file}.damaged-{}", sw_model::now_ms()));
                let _ = std::fs::copy(self.dir.join(file), damaged);
                self.state.lock().unwrap().shapes.remove(file);
                Ok(None)
            }
        }
    }

    fn load_json<T: DeserializeOwned>(&self, file: &'static str) -> Result<Option<T>> {
        let Some(v) = self.load_value(file)? else { return Ok(None) };
        serde_json::from_value::<T>(v).map(Some).map_err(|e| self.block(file, e.to_string()))
    }

    /// a list file: anything but an array loads as empty (`Array.isArray(v) ? v : []`)
    fn load_list<T: DeserializeOwned>(&self, file: &'static str) -> Result<Vec<T>> {
        match self.load_json::<Value>(file)? {
            Some(v @ Value::Array(_)) => serde_json::from_value(v).map_err(|e| self.block(file, e.to_string())),
            _ => Ok(Vec::new()),
        }
    }

    fn block(&self, file: &'static str, reason: String) -> Error {
        self.state.lock().unwrap().blocked.insert(file);
        Error::Blocked { file: file.to_string(), reason }
    }

    fn read_file(&self, file: &'static str) -> Result<Option<Vec<u8>>> {
        let path = self.dir.join(file);
        let mut last = None;
        for i in 0..READ_TRIES {
            match std::fs::read(&path) {
                Ok(b) => return Ok(Some(b)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => {
                    last = Some(e);
                    if i + 1 < READ_TRIES {
                        std::thread::sleep(std::time::Duration::from_millis(200 * (i as u64 + 1)));
                    }
                }
            }
        }
        Err(self.block(file, last.map(|e| e.to_string()).unwrap_or_default()))
    }

    /// Writes a store JSON file: `JSON.stringify` text, keys in the order they had on disk,
    /// through a temporary file and a rename. One write at a time per store.
    pub fn save_json<T: Serialize + ?Sized>(&self, file: &'static str, value: &T) -> Result<()> {
        let mut st = self.state.lock().unwrap();
        if st.blocked.contains(file) {
            return Err(Error::Blocked { file: file.to_string(), reason: "it could not be read in this session".into() });
        }
        let mut v = serde_json::to_value(value).map_err(|e| Error::json(file, e))?;
        if let Some(old) = st.shapes.get(file) {
            v = order::reorder_like(v, old);
        }
        let bytes = sw_model::json::to_js_vec(&v).map_err(|e| Error::json(file, e))?;
        atomic::write_atomic(&self.dir.join(file), &bytes)?;
        st.shapes.insert(file, v);
        Ok(())
    }

    // ---------------- documents, thumbnails, Library images ----------------

    /// `docs/<id>.pdf`
    pub fn copy_path(&self, doc_id: &str) -> Result<PathBuf> {
        Ok(self.dir.join(DOCS_DIR).join(format!("{}.pdf", safe_id(doc_id)?)))
    }
    /// The app's copy of a document (`None` if there is none).
    pub fn copy(&self, doc_id: &str) -> Result<Option<Vec<u8>>> {
        read_opt(&self.copy_path(doc_id)?)
    }
    pub fn put_copy(&self, doc_id: &str, pdf: &[u8]) -> Result<()> {
        atomic::write_atomic(&self.copy_path(doc_id)?, pdf)
    }

    /// `thumbs/<id>.jpg`
    pub fn thumb_path(&self, doc_id: &str) -> Result<PathBuf> {
        Ok(self.dir.join(THUMBS_DIR).join(format!("{}.jpg", safe_id(doc_id)?)))
    }
    pub fn thumb(&self, doc_id: &str) -> Result<Option<Vec<u8>>> {
        read_opt(&self.thumb_path(doc_id)?)
    }
    /// `jpeg`: the first page, 160 px wide, JPEG quality 0.8 (as `makeThumb`)
    pub fn put_thumb(&self, doc_id: &str, jpeg: &[u8]) -> Result<()> {
        atomic::write_atomic(&self.thumb_path(doc_id)?, jpeg)
    }

    /// Removes a document's copy and thumbnail (missing files are fine), as `dropDoc`.
    pub fn drop_doc(&self, doc_id: &str) -> Result<()> {
        for p in [self.copy_path(doc_id)?, self.thumb_path(doc_id)?] {
            match std::fs::remove_file(&p) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(Error::io("remove", p, e)),
            }
        }
        Ok(())
    }

    /// `library/<id>.png` or `.jpg` (by `mime`)
    pub fn asset_path(&self, asset: &Asset) -> Result<PathBuf> {
        safe_id(&asset.id)?;
        Ok(self.dir.join(LIBRARY_DIR).join(asset.file_name()))
    }
    /// The image bytes of a Library item (PNG or JPEG, as `mime` says).
    pub fn asset_image(&self, asset: &Asset) -> Result<Vec<u8>> {
        let p = self.asset_path(asset)?;
        std::fs::read(&p).map_err(|e| Error::io("read", p, e))
    }
    pub fn put_asset_image(&self, asset: &Asset, bytes: &[u8]) -> Result<()> {
        atomic::write_atomic(&self.asset_path(asset)?, bytes)
    }
}

/// ids become file names: refuse anything that could leave the folder
fn safe_id(id: &str) -> Result<&str> {
    let ok = !id.is_empty() && id.len() <= 128 && id != "." && id != ".." && !id.contains(['/', '\\', '\0', ':']);
    if ok {
        Ok(id)
    } else {
        Err(Error::Invalid(format!("not a usable id: {id:?}")))
    }
}

fn read_opt(p: &Path) -> Result<Option<Vec<u8>>> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::io("read", p, e)),
    }
}
