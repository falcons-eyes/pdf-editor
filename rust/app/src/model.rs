//! The app's model, without any UI: the Library (documents.json, library.json, prefs.json through sw-store), the
//! open document (bytes, render handle, placed items), placing and editing items, saving, sealing and verifying.
//! The Slint UI in `ui.rs` and the scripted test in `selftest.rs` both drive the app through this API.
//!
//! Units: item boxes are PDF points in the page's displayed space, origin top left, y down; `rot` degrees
//! clockwise (the same as `S.overlays` in web/pdf-editor.html, see sw-pdf's crate docs).

use crate::assets::{self, NewImage};
use crate::i18n::{tr, tr_args};
use image::RgbaImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use sw_i18n::{Arg, Lang};
use sw_model::{Asset, Doc, ExportLogEntry, Item, Maybe, Prefs, SealedInfo};
use sw_store::Store;

pub type Result<T> = std::result::Result<T, String>;

/// PDFs larger than this are refused (as the current app does).
pub const MAX_PDF: u64 = 300 * 1024 * 1024;
const PT_PER_MM: f64 = 72.0 / 25.4;
const MARK_MM: f64 = 5.0;

pub fn now_ms() -> i64 {
    sw_model::now_ms()
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub struct Editor {
    pub doc_id: String,
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    pub render: Arc<sw_render::RenderDoc>,
    pub pdf: sw_pdf::PdfDoc,
    /// displayed page sizes, points
    pub sizes: Vec<(f64, f64)>,
    pub items: Vec<Item>,
    pub cur: usize,
    pub sel: Option<usize>,
}

impl Editor {
    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }
    pub fn page_size(&self, i: usize) -> (f64, f64) {
        self.sizes.get(i).copied().unwrap_or((595.0, 842.0))
    }
}

#[derive(Debug, Clone)]
pub struct SaveOutcome {
    pub path: PathBuf,
    pub file_name: String,
    pub sealed: bool,
    pub size: usize,
}

pub struct App {
    pub store: Store,
    pub docs: Vec<Doc>,
    pub library: Vec<Asset>,
    pub prefs: Prefs,
    pub lang: Lang,
    pub editor: Option<Editor>,
    pub paths: Option<sw_store::PathMapper>,
    pub cache_dir: PathBuf,
    /// a default folder for saving when the document has no original on disk (Android: the app's files)
    pub fallback_save_dir: Option<PathBuf>,
    seal: sw_seal::IdentityStore,
    fonts: Option<Arc<sw_pdf::stamp::FontSet>>,
    previews: HashMap<String, Arc<RgbaImage>>,
}

impl App {
    /// Opens the store at `store_dir` (created if missing).
    pub fn open(store_dir: &Path, cache_dir: &Path) -> Result<App> {
        std::fs::create_dir_all(store_dir).map_err(err)?;
        let store = Store::open(store_dir).map_err(err)?;
        let mut docs = store.documents().map_err(err)?;
        for d in &mut docs {
            d.migrate();
        }
        let library = store.library().map_err(err)?;
        let prefs = store.prefs().map_err(err)?;
        let lang = Lang::from_pref(prefs.lang.as_deref());
        // Tests and development (PDFE_HOME_OVERRIDE) protect the key with a file key in the store: they never
        // read or write the real "Sealworks Safe Storage" Keychain item that the installed app uses.
        let seal = if sw_store::location::home_override().is_some() || cfg!(target_os = "android") {
            sw_seal::IdentityStore::new(store.seal_dir(), None)
        } else {
            sw_seal::IdentityStore::for_store(store_dir)
        };
        Ok(App {
            store,
            docs,
            library,
            prefs,
            lang,
            editor: None,
            paths: sw_store::PathMapper::for_this_process().ok(),
            cache_dir: cache_dir.to_path_buf(),
            fallback_save_dir: None,
            seal,
            fonts: None,
            previews: HashMap::new(),
        })
    }

    pub fn store_dir(&self) -> &Path {
        self.store.dir()
    }

    fn page_path(&self, p: &Path) -> String {
        self.paths.as_ref().and_then(|m| m.to_page(p)).unwrap_or_else(|| p.display().to_string())
    }
    fn os_path(&self, page: &str) -> Option<PathBuf> {
        self.paths.as_ref().and_then(|m| m.to_os(page).ok()).or_else(|| Some(PathBuf::from(page)))
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
        self.prefs.lang = Some(lang.code().to_string());
        let _ = self.store.save_prefs(&self.prefs);
    }

    pub fn t(&self, key: &str) -> String {
        tr(self.lang, key)
    }

    pub fn fonts(&mut self) -> Result<Arc<sw_pdf::stamp::FontSet>> {
        if let Some(f) = &self.fonts {
            return Ok(f.clone());
        }
        let f = Arc::new(crate::fonts::stamp_fonts(&self.cache_dir)?);
        self.fonts = Some(f.clone());
        Ok(f)
    }

    // ------------------------------------------------------------------ documents

    fn persist_docs(&self) -> Result<()> {
        self.store.save_documents(&self.docs).map_err(err)
    }

    fn doc_mut(&mut self, id: &str) -> Option<&mut Doc> {
        self.docs.iter_mut().find(|d| d.id == id)
    }

    /// Opens a PDF from disk: adds it to the Library as a copy (or finds it there) and opens the editor.
    pub fn open_pdf_path(&mut self, path: &Path) -> Result<()> {
        let meta = std::fs::metadata(path).map_err(err)?;
        if meta.len() > MAX_PDF {
            return Err(self.t("open.tooBig"));
        }
        let bytes = std::fs::read(path).map_err(|_| tr_args(self.lang, "open.readFail", &[("name", Arg::from(file_name(path)))]))?;
        let name = file_name(path);
        self.open_pdf_bytes(&name, bytes, Some(path))
    }

    /// Opens PDF bytes (from a file, a share intent, or the example document).
    pub fn open_pdf_bytes(&mut self, name: &str, bytes: Vec<u8>, path: Option<&Path>) -> Result<()> {
        self.close_editor();
        let pdf = sw_pdf::PdfDoc::open(bytes.clone()).map_err(|e| match e {
            sw_pdf::Error::Encrypted => self.t("open.password"),
            _ => self.t("open.bad"),
        })?;
        let hash = sw_store::content_hash(&bytes);
        let page_path = path.map(|p| self.page_path(p));
        let found = self.docs.iter().position(|d| {
            (page_path.is_some() && d.source.get().and_then(|s| s.path.get()) == page_path.as_ref())
                || d.copy_hash.get() == Some(&hash)
        });
        let now = now_ms();
        let id = match found {
            Some(i) => {
                let d = &mut self.docs[i];
                d.opened_at = Some(now);
                d.id.clone()
            }
            None => {
                let mut d = Doc::new(name, pdf.page_count() as u32, bytes.len() as u64, Some(hash.clone()), now);
                if let (Some(p), Some(pp)) = (path, page_path.clone()) {
                    d.source = Maybe::Some(sw_store::fingerprint(&pp, p, &bytes));
                }
                self.store.put_copy(&d.id, &bytes).map_err(err)?;
                d.copy = true;
                let id = d.id.clone();
                self.docs.insert(0, d);
                self.docs.truncate(sw_store::MAX_DOCS);
                id
            }
        };
        // move to the front (most recent first)
        if let Some(i) = self.docs.iter().position(|d| d.id == id) {
            let d = self.docs.remove(i);
            self.docs.insert(0, d);
        }
        let render = Arc::new(sw_render::RenderDoc::open(bytes.clone()).map_err(|_| self.t("open.bad"))?);
        if self.store.thumb(&id).ok().flatten().is_none() {
            if let Ok(img) = render.thumbnail(0, 160) {
                if let Ok(jpeg) = sw_render::encode_jpeg(&img, 80) {
                    let _ = self.store.put_thumb(&id, &jpeg);
                }
            }
        }
        let doc = self.docs.iter().find(|d| d.id == id).unwrap();
        let sizes = (0..pdf.page_count()).map(|i| pdf.page_size_f64(i)).collect();
        self.editor = Some(Editor {
            doc_id: id.clone(),
            name: doc.name.clone(),
            bytes: Arc::new(bytes),
            render,
            pdf,
            sizes,
            items: doc.overlays.clone(),
            cur: 0,
            sel: None,
        });
        self.persist_docs()
    }

    /// Opens a document of the Library from its copy.
    pub fn open_doc(&mut self, id: &str) -> Result<()> {
        let d = self.docs.iter().find(|d| d.id == id).ok_or_else(|| self.t("open.noCopy"))?;
        let name = d.name.clone();
        let bytes = match self.store.copy(id).map_err(err)? {
            Some(b) => b,
            None => {
                let src = d.source.get().and_then(|s| s.path.get()).and_then(|p| self.os_path(p));
                match src.and_then(|p| std::fs::read(p).ok()) {
                    Some(b) => b,
                    None => return Err(self.t("open.noCopy")),
                }
            }
        };
        let path = d.source.get().and_then(|s| s.path.get()).and_then(|p| self.os_path(p));
        self.open_pdf_bytes(&name, bytes, path.as_deref())
    }

    pub fn remove_doc(&mut self, id: &str) -> Result<()> {
        if self.editor.as_ref().map(|e| e.doc_id == id).unwrap_or(false) {
            self.editor = None;
        }
        self.docs.retain(|d| d.id != id);
        let _ = self.store.drop_doc(id);
        self.persist_docs()
    }

    pub fn close_editor(&mut self) {
        if self.editor.is_some() {
            let _ = self.persist_items();
        }
        self.editor = None;
    }

    /// Writes the open document's items to documents.json (the app's autosave).
    pub fn persist_items(&mut self) -> Result<()> {
        let Some(ed) = &self.editor else { return Ok(()) };
        let (id, items) = (ed.doc_id.clone(), ed.items.clone());
        if let Some(d) = self.doc_mut(&id) {
            if d.overlays != items {
                d.overlays = items;
                d.edited_at = Maybe::Some(now_ms());
            }
        }
        self.persist_docs()
    }

    pub fn thumb_of(&self, id: &str) -> Option<RgbaImage> {
        let b = self.store.thumb(id).ok().flatten()?;
        image::load_from_memory(&b).ok().map(|i| i.to_rgba8())
    }

    // ------------------------------------------------------------------ Library

    /// Library entries the user sees (newest first, hidden ones left out).
    pub fn visible_assets(&self) -> Vec<&Asset> {
        let mut v: Vec<&Asset> = self.library.iter().filter(|a| !a.is_hidden()).collect();
        v.sort_by_key(|a| std::cmp::Reverse(a.last_used.or(a.created).unwrap_or(0)));
        v
    }

    fn add_asset(&mut self, kind: &str, name: &str, img: NewImage) -> Result<String> {
        let a = Asset {
            id: sw_model::uid(),
            kind: kind.into(),
            name: name.into(),
            src: None,
            mime: img.mime.into(),
            w: img.w,
            h: img.h,
            has_alpha: Some(img.has_alpha),
            auto_remove_bg: Some(img.auto_remove_bg),
            created: Some(now_ms()),
            sample: Some(false),
            tpl: None,
            last_w: None,
            last_used: None,
            hidden: None,
            log_use: None,
            extra: Default::default(),
        };
        self.store.put_asset_image(&a, &img.bytes).map_err(err)?;
        let id = a.id.clone();
        self.library.push(a);
        self.store.save_library(&self.library.iter().map(|a| a.meta()).collect::<Vec<_>>()).map_err(|_| self.t("lib.saveFail"))?;
        Ok(id)
    }

    /// A drawn signature (pad strokes in pad pixels) into the Library.
    pub fn add_drawn_signature(&mut self, strokes: &[assets::Stroke]) -> Result<String> {
        let img = assets::raster_strokes(strokes).ok_or("empty")?;
        let new = assets::from_rgba(&img)?;
        let name = tr_args(self.lang, "draw.name", &[("date", Arg::from(crate::util::short_date(self.lang)))]);
        self.add_asset("draw", &name, new)
    }

    /// A picture file (signature or stamp image) into the Library.
    pub fn add_image_file(&mut self, path: &Path) -> Result<String> {
        let bytes = std::fs::read(path).map_err(err)?;
        if bytes.len() > 25 * 1024 * 1024 {
            return Err(tr_args(self.lang, "img.tooBig", &[("name", Arg::from(file_name(path)))]));
        }
        let new = assets::from_encoded(&bytes).map_err(|_| tr_args(self.lang, "img.cantRead", &[("name", Arg::from(file_name(path)))]))?;
        let stem = Path::new(&file_name(path)).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let name = if stem.is_empty() { self.t("img.default") } else { stem };
        self.add_asset("image", &name, new)
    }

    /// The picture a text or date stamp gets (`renderText`).
    pub fn render_text(&mut self, text: &str, font: &str, color: &str) -> Result<RgbaImage> {
        let fonts = self.fonts()?;
        Ok(sw_pdf::stamp::render_text(&fonts, text, sw_pdf::stamp::StampFont::from_key(font), sw_pdf::stamp::color(color)))
    }

    /// A text or date stamp (`font` = "sans" | "pen" | "serif", `color` = "#rrggbb") into the Library.
    pub fn add_text_stamp(&mut self, text: &str, font: &str, color: &str) -> Result<String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("empty".into());
        }
        let img = self.render_text(text, font, color)?;
        let new = assets::from_rgba(&img)?;
        let mark = sw_pdf::stamp::Mark::of(text).is_some();
        let name: String = text.chars().take(40).collect();
        self.add_asset(if mark { "mark" } else { "text" }, &name, new)
    }

    pub fn hide_asset(&mut self, id: &str) -> Result<()> {
        if let Some(a) = self.library.iter_mut().find(|a| a.id == id) {
            a.hidden = Some(true);
        }
        self.store.save_library(&self.library.iter().map(|a| a.meta()).collect::<Vec<_>>()).map_err(err)
    }

    pub fn asset(&self, id: &str) -> Option<&Asset> {
        self.library.iter().find(|a| a.id == id)
    }

    /// The asset's picture, decoded and at most 900 px on the long side (for the screen).
    pub fn asset_preview(&mut self, id: &str) -> Option<Arc<RgbaImage>> {
        if let Some(p) = self.previews.get(id) {
            return Some(p.clone());
        }
        let a = self.asset(id)?.clone();
        let bytes = self.store.asset_image(&a).ok()?;
        let img = image::load_from_memory(&bytes).ok()?;
        let img = if img.width().max(img.height()) > 900 { img.thumbnail(900, 900) } else { img };
        let p = Arc::new(img.to_rgba8());
        self.previews.insert(id.to_string(), p.clone());
        Some(p)
    }

    /// The item's picture as it will look on the page (background removal and ink applied).
    pub fn item_preview(&mut self, it: &Item) -> Option<RgbaImage> {
        let base = self.asset_preview(it.asset_id.as_deref()?)?;
        let mut img = (*base).clone();
        let fx = sw_pdf::Fx { remove_bg: it.fx.remove_bg(), ink: it.fx.ink().map(str::to_string) };
        if fx.remove_bg || fx.ink.is_some() {
            sw_pdf::fx::apply(&mut img, &fx);
        }
        Some(img)
    }

    // ------------------------------------------------------------------ items on the page

    fn default_size(&self, a: &Asset, page: (f64, f64)) -> (f64, f64) {
        let (pw, ph) = page;
        let (aw, ah) = (a.w.max(1) as f64, a.h.max(1) as f64);
        let mut w = a.last_w.unwrap_or(match a.kind.as_str() {
            "mark" => MARK_MM * PT_PER_MM,
            "seal" => 22.0 * PT_PER_MM,
            "text" => (pw * 0.3).min(aw * 0.22),
            _ => pw * 0.24,
        });
        let mut h = w * ah / aw;
        let (max_h, max_w) = (ph * 0.4, pw * 0.9);
        if h > max_h {
            h = max_h;
            w = h * aw / ah;
        }
        if w > max_w {
            w = max_w;
            h = w * ah / aw;
        }
        (w, h)
    }

    /// Places a Library item on `page` (centred on `at`, or in the middle of the page) and selects it.
    /// Returns the item's index.
    pub fn place(&mut self, asset_id: &str, page: Option<usize>, at: Option<(f64, f64)>) -> Result<usize> {
        let a = self.asset(asset_id).cloned().ok_or("no such asset")?;
        let ed = self.editor.as_ref().ok_or_else(|| self.t("open.first"))?;
        let page = page.unwrap_or(ed.cur).min(ed.page_count().saturating_sub(1));
        let size = ed.page_size(page);
        let (w, h) = self.default_size(&a, size);
        let (cx, cy) = at.unwrap_or((size.0 / 2.0, size.1 / 2.0));
        let mut o = Item::new(asset_id, page as u32, cx - w / 2.0, cy - h / 2.0, w, h);
        o.fx.remove_bg = Some(a.auto_remove_bg.unwrap_or(false));
        clamp_inside(&mut o, size);
        let ed = self.editor.as_mut().unwrap();
        ed.items.push(o);
        let i = ed.items.len() - 1;
        ed.sel = Some(i);
        if let Some(a) = self.library.iter_mut().find(|x| x.id == asset_id) {
            a.last_used = Some(now_ms());
        }
        let _ = self.store.save_library(&self.library.iter().map(|a| a.meta()).collect::<Vec<_>>());
        self.persist_items()?;
        Ok(i)
    }

    /// Edits item `i` in place, keeps its centre on its page, then autosaves.
    pub fn edit_item(&mut self, i: usize, f: impl FnOnce(&mut Item)) -> Result<()> {
        let ed = self.editor.as_mut().ok_or("no document")?;
        let size = ed.sizes.get(ed.items.get(i).ok_or("no such item")?.page as usize).copied().unwrap_or((595.0, 842.0));
        let it = &mut ed.items[i];
        let w0 = it.w;
        f(it);
        it.w = it.w.max(4.0);
        it.h = it.h.max(4.0);
        it.rot = it.rot.rem_euclid(360.0);
        it.opacity = it.opacity.clamp(0.05, 1.0);
        clamp_inside(it, size);
        let (resized, w, aid) = ((it.w - w0).abs() > 0.01, it.w, it.asset_id.clone());
        if resized {
            if let Some(a) = aid.and_then(|id| self.library.iter_mut().find(|a| a.id == id)) {
                a.last_w = Some(w);
            }
        }
        self.persist_items()
    }

    pub fn move_item(&mut self, i: usize, dx: f64, dy: f64) -> Result<()> {
        self.edit_item(i, |o| {
            o.x += dx;
            o.y += dy;
        })
    }
    /// Resizes keeping the aspect ratio and the centre.
    pub fn resize_item(&mut self, i: usize, new_w: f64) -> Result<()> {
        self.edit_item(i, |o| {
            let (cx, cy, k) = (o.x + o.w / 2.0, o.y + o.h / 2.0, o.h / o.w.max(0.001));
            o.w = new_w.max(4.0);
            o.h = o.w * k;
            o.x = cx - o.w / 2.0;
            o.y = cy - o.h / 2.0;
        })
    }
    pub fn rotate_item(&mut self, i: usize, deg: f64) -> Result<()> {
        self.edit_item(i, |o| o.rot = deg)
    }
    pub fn set_opacity(&mut self, i: usize, op: f64) -> Result<()> {
        self.edit_item(i, |o| o.opacity = op)
    }
    pub fn set_remove_bg(&mut self, i: usize, on: bool) -> Result<()> {
        self.edit_item(i, |o| o.fx.remove_bg = Some(on))
    }
    pub fn set_ink(&mut self, i: usize, ink: Option<&str>) -> Result<()> {
        self.edit_item(i, |o| o.fx.ink = match ink { Some(c) => Maybe::Some(c.to_string()), None => Maybe::Null })
    }
    pub fn remove_item(&mut self, i: usize) -> Result<()> {
        let ed = self.editor.as_mut().ok_or("no document")?;
        if i < ed.items.len() {
            ed.items.remove(i);
        }
        ed.sel = None;
        self.persist_items()
    }

    // ------------------------------------------------------------------ save, seal, verify

    /// The name (without .pdf) and folder the save dialog starts with: next to the original, `name_서명.pdf`
    /// (`name_signed.pdf` in English), or the name of the last saved file.
    pub fn save_suggestion(&self) -> (String, Option<PathBuf>) {
        let Some(ed) = &self.editor else { return (String::new(), None) };
        let d = self.docs.iter().find(|d| d.id == ed.doc_id);
        let export_name = d.and_then(|d| d.export.get()).and_then(|e| e.name.get()).cloned();
        let name = match export_name {
            Some(n) => stem(&n),
            None => stem(&ed.name) + &self.t("save.suffix"),
        };
        let src_dir = d
            .and_then(|d| d.source.get())
            .and_then(|s| s.path.get())
            .and_then(|p| self.os_path(p))
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .filter(|p| p.is_dir());
        let last = self.prefs.last_dir("save").and_then(|p| self.os_path(p)).filter(|p| p.is_dir());
        (name, src_dir.or(last).or_else(|| self.fallback_save_dir.clone()))
    }

    /// The finished PDF of the open document (sw-pdf `build`, as `buildPdf`).
    pub fn build_pdf(&mut self) -> Result<Vec<u8>> {
        let ed = self.editor.as_ref().ok_or("no document")?;
        let mut map = sw_pdf::AssetMap::new();
        let mut items = vec![];
        for it in &ed.items {
            if it.is_slot() {
                continue;
            }
            if let Some(aid) = &it.asset_id {
                if !map.0.contains_key(aid) {
                    let a = self.library.iter().find(|a| &a.id == aid).ok_or_else(|| format!("missing Library item {aid}"))?;
                    let bytes = self.store.asset_image(a).map_err(err)?;
                    let kind = if a.mime == "image/jpeg" { sw_pdf::ImageKind::Jpeg } else { sw_pdf::ImageKind::Png };
                    map.insert(aid, kind, bytes);
                }
            }
            items.push(crate::adapt::to_pdf_item(it));
        }
        sw_pdf::build(&ed.pdf, &items, &map, &sw_pdf::BuildOptions::default()).map_err(err)
    }

    pub fn sealer(&self) -> Option<sw_seal::PublicIdentity> {
        self.seal.identity()
    }

    pub fn create_sealer(&mut self, name: &str, org: Option<&str>) -> Result<sw_seal::PublicIdentity> {
        self.seal.create_identity(name, org, None, false).map_err(|e| tr_args(self.lang, "seal.createFail", &[("msg", Arg::from(e.to_string()))]))
    }

    /// Saves the open document as a new PDF `dir/file_name` (".pdf" is added if missing); with `seal`, the
    /// finished bytes are sealed first (a sealer identity named `sealer_name` is created if there is none yet).
    /// Nothing is written if building or sealing fails.
    pub fn save(&mut self, dir: &Path, file_name: &str, seal: bool, sealer_name: Option<&str>) -> Result<SaveOutcome> {
        let mut file_name = file_name.trim().to_string();
        if file_name.is_empty() {
            return Err(self.t("save.fail"));
        }
        if !file_name.to_lowercase().ends_with(".pdf") {
            file_name.push_str(".pdf");
        }
        let path = dir.join(&file_name);
        let ed = self.editor.as_ref().ok_or("no document")?;
        let doc_id = ed.doc_id.clone();
        let src = self.docs.iter().find(|d| d.id == doc_id).and_then(|d| d.source.get()).and_then(|s| s.path.get()).and_then(|p| self.os_path(p));
        if src.as_deref() == Some(path.as_path()) {
            return Err(self.t("save.sameAsSrc"));
        }
        let mut bytes = self.build_pdf()?;
        let mut sealed = None;
        if seal {
            if self.sealer().is_none() {
                let n = sealer_name.map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| self.t("save.seal.needName"))?;
                self.create_sealer(n, None)?;
            }
            let reason = self.t("seal.reason");
            bytes = self
                .seal
                .sign(&bytes, Some(&reason), None, self.lang.code())
                .map_err(|e| tr_args(self.lang, "seal.signFail", &[("msg", Arg::from(e.to_string()))]))?;
            let id = self.sealer();
            sealed = Some(SealedInfo {
                at: Some(now_ms()),
                fingerprint: id.as_ref().map(|i| i.fingerprint.clone()).into(),
                name: id.as_ref().map(|i| i.name.clone()).into(),
                extra: Default::default(),
            });
        }
        std::fs::write(&path, &bytes).map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { self.t("save.noPerm") } else { self.t("save.fail") })?;

        // the document's record: the saved file's fingerprint (to notice later edits), never read back
        let page_path = self.page_path(&path);
        let fp = sw_store::fingerprint(&page_path, &path, &bytes);
        let at = now_ms();
        let items = self.editor.as_ref().unwrap().items.clone();
        let sealer = self.sealer();
        let dir_page = self.page_path(dir);
        if let Some(d) = self.doc_mut(&doc_id) {
            d.overlays = items.clone();
            d.export = Maybe::Some(sw_model::Export {
                path: fp.path.clone(),
                size: fp.size,
                mtime: fp.mtime.clone(),
                hash: fp.hash.clone(),
                name: Maybe::Some(file_name.clone()),
                at: Some(at),
                sealed: sealed.clone(),
                extra: Default::default(),
            });
            d.exported_overlays = Maybe::Some(items.clone());
            let mut log = d.export_log.take().unwrap_or_default();
            log.push(ExportLogEntry {
                name: Maybe::Some(file_name.clone()),
                path: Maybe::Some(page_path.clone()),
                at: Some(at),
                part: None,
                text_free: None,
                sealed: sealed.as_ref().map(|_| true),
                extra: Default::default(),
            });
            let n = log.len();
            d.export_log = Some(log.into_iter().skip(n.saturating_sub(20)).collect());
        }
        self.persist_docs()?;
        self.prefs.set_last_dir("save", dir_page);
        let _ = self.store.save_prefs(&self.prefs);

        // the seal log (직인 사용 대장): sealed saves and saves using an item marked "log every use"
        let logged: Vec<sw_model::LogItem> = items
            .iter()
            .filter_map(|it| self.asset(it.asset_id.as_deref()?))
            .filter(|a| a.logs_use())
            .map(|a| sw_model::LogItem { name: a.name.clone(), kind: a.kind.clone(), extra: Default::default() })
            .collect();
        if sealed.is_some() || !logged.is_empty() {
            let rec = sw_model::SealLogRecord {
                at,
                file: file_name.clone(),
                path: Maybe::Some(page_path),
                size: bytes.len() as u64,
                sha256: Maybe::Some(sw_store::sha256_hex(&bytes)),
                sealed: sealed.is_some(),
                sealer: match (&sealed, sealer) {
                    (Some(_), Some(s)) => Maybe::Some(sw_model::Sealer { name: Maybe::Some(s.name), org: s.org.into(), fingerprint: Maybe::Some(s.fingerprint), extra: Default::default() }),
                    _ => Maybe::Null,
                },
                doc: Maybe::Some(self.editor.as_ref().unwrap().name.clone()),
                items: logged,
                extra: Default::default(),
            };
            let _ = self.store.append_seal_log(rec);
        }
        Ok(SaveOutcome { path, file_name, sealed: sealed.is_some(), size: bytes.len() })
    }

    /// Checks a PDF's seal. Checking never adds the file to the Library.
    pub fn verify_bytes(&self, bytes: &[u8]) -> Result<sw_seal::VerifyReport> {
        let mine = self.sealer().map(|s| s.fingerprint);
        let trusted = self.prefs.trusted.iter().flatten().map(|t| (t.fingerprint.clone(), t.label.clone())).collect();
        sw_seal::verify_pdf(bytes, &sw_seal::VerifyOptions { my_fingerprint: mine, trusted }).map_err(err)
    }
}

pub fn clamp_inside(o: &mut Item, (pw, ph): (f64, f64)) {
    let cx = (o.x + o.w / 2.0).clamp(0.0, pw);
    let cy = (o.y + o.h / 2.0).clamp(0.0, ph);
    o.x = cx - o.w / 2.0;
    o.y = cy - o.h / 2.0;
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Document.pdf".into())
}

/// The name without its extension (`stem` in the page).
pub fn stem(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 => name[..i].to_string(),
        _ => name.to_string(),
    }
}
