//! Glue between the Slint window (ui/app.slint) and the model (model.rs).

use crate::assets::{self, Pt, Stroke};
use crate::i18n::{tr, tr_args};
use crate::model::App;
use crate::{AppWindow, AssetView, DocRow, ItemView, PadStroke, Thumb, Tr, VerifyView};
use image::RgbaImage;
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use sw_i18n::{Arg, Lang};

pub fn to_image(img: &RgbaImage) -> Image {
    let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    Image::from_rgba8(buf)
}

fn lang_idx(l: Lang) -> i32 {
    if l == Lang::Ko { 0 } else { 1 }
}

pub struct Ui {
    pub app: RefCell<App>,
    pub win: slint::Weak<AppWindow>,
    docs: Rc<VecModel<DocRow>>,
    thumbs: Rc<VecModel<Thumb>>,
    items: Rc<VecModel<ItemView>>,
    assets: Rc<VecModel<AssetView>>,
    pad: Rc<VecModel<PadStroke>>,
    strokes: RefCell<Vec<Stroke>>,
    pad_t0: Instant,
    item_imgs: RefCell<HashMap<(String, bool, i32), Image>>,
    render_gen: Arc<std::sync::atomic::AtomicU64>,
    zoom_timer: Timer,
    toast_timer: Timer,
    save_dir: RefCell<Option<PathBuf>>,
    pub last_saved: RefCell<Option<PathBuf>>,
    rendered_at: Cell<f32>,
}

impl Ui {
    pub fn new(app: App, win: &AppWindow) -> Rc<Ui> {
        let ui = Rc::new(Ui {
            app: RefCell::new(app),
            win: win.as_weak(),
            docs: Rc::new(VecModel::default()),
            thumbs: Rc::new(VecModel::default()),
            items: Rc::new(VecModel::default()),
            assets: Rc::new(VecModel::default()),
            pad: Rc::new(VecModel::default()),
            strokes: RefCell::new(vec![]),
            pad_t0: Instant::now(),
            item_imgs: RefCell::new(HashMap::new()),
            render_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            zoom_timer: Timer::default(),
            toast_timer: Timer::default(),
            save_dir: RefCell::new(None),
            last_saved: RefCell::new(None),
            rendered_at: Cell::new(0.0),
        });
        win.set_docs(ModelRc::from(ui.docs.clone()));
        win.set_thumbs(ModelRc::from(ui.thumbs.clone()));
        win.set_items(ModelRc::from(ui.items.clone()));
        win.set_assets(ModelRc::from(ui.assets.clone()));
        win.set_pad_strokes(ModelRc::from(ui.pad.clone()));
        win.set_version(env!("CARGO_PKG_VERSION").into());
        win.set_can_pick_dir(crate::platform::HAS_PICKER);
        let lang = ui.app.borrow().lang;
        win.global::<Tr>().set_lang(lang_idx(lang));
        win.global::<Tr>().on_t(|key, lang| tr(if lang == 0 { Lang::Ko } else { Lang::En }, &key).into());
        win.set_today(crate::util::today_text(lang).into());
        Self::connect(&ui, win);
        ui.refresh_home();
        ui.refresh_assets();
        ui
    }

    fn w(&self) -> AppWindow {
        self.win.upgrade().expect("window")
    }

    pub fn toast(&self, msg: &str, error: bool) {
        let w = self.w();
        w.set_toast(msg.into());
        w.set_toast_error(error);
        let weak = self.win.clone();
        self.toast_timer.start(TimerMode::SingleShot, Duration::from_millis(if error { 6000 } else { 3500 }), move || {
            if let Some(w) = weak.upgrade() {
                w.set_toast("".into());
            }
        });
    }

    fn t(&self, key: &str) -> String {
        tr(self.app.borrow().lang, key)
    }

    // ---------------------------------------------------------------- home

    pub fn refresh_home(&self) {
        let app = self.app.borrow();
        let lang = app.lang;
        let rows: Vec<DocRow> = app
            .docs
            .iter()
            .map(|d| {
                let pages = tr_args(lang, "home.pages", &[("n", Arg::from(d.pages)), ("size", Arg::from(crate::util::human_size(d.size)))]);
                let meta = pages.trim_start_matches(" · ").to_string();
                let saved = d.export.get().map(|e| e.at.is_some()).unwrap_or(false) && d.exported_overlays.get() == Some(&d.overlays);
                let status = match d.export.get().and_then(|e| e.at) {
                    Some(at) if saved => tr_args(lang, "home.savedAt", &[("t", Arg::from(crate::util::date_time(lang, at)))]),
                    _ => tr(lang, "home.status.work"),
                };
                DocRow {
                    id: d.id.clone().into(),
                    name: d.name.clone().into(),
                    meta: meta.into(),
                    status: status.into(),
                    saved,
                    items: d.overlays.len() as i32,
                    thumb: app.thumb_of(&d.id).map(|i| to_image(&i)).unwrap_or_default(),
                }
            })
            .collect();
        self.docs.set_vec(rows);
    }

    pub fn refresh_assets(&self) {
        let ids: Vec<(String, String, String)> = self.app.borrow().visible_assets().iter().map(|a| (a.id.clone(), a.name.clone(), a.kind.clone())).collect();
        let mut app = self.app.borrow_mut();
        let rows: Vec<AssetView> = ids
            .into_iter()
            .map(|(id, name, kind)| AssetView {
                img: app.asset_preview(&id).map(|i| to_image(&i)).unwrap_or_default(),
                id: id.into(),
                name: name.into(),
                kind: kind.into(),
            })
            .collect();
        self.assets.set_vec(rows);
    }

    // ---------------------------------------------------------------- editor

    /// After the model opened a document: show the editor.
    pub fn enter_editor(self: &Rc<Self>) {
        let w = self.w();
        {
            let app = self.app.borrow();
            let Some(ed) = &app.editor else { return };
            w.set_doc_name(ed.name.clone().into());
            w.set_page_count(ed.page_count() as i32);
            w.set_cur_page(ed.cur as i32);
            let (pw, ph) = ed.page_size(ed.cur);
            w.set_page_w(pw as f32);
            w.set_page_h(ph as f32);
            w.set_page_image(Image::default());
            self.thumbs.set_vec((0..ed.page_count()).map(|i| Thumb { n: i as i32 + 1, img: Image::default(), has_items: ed.items.iter().any(|o| o.page as usize == i) }).collect::<Vec<_>>());
        }
        w.set_sel(-1);
        w.set_screen(1);
        self.refresh_items();
        self.fit_width();
        self.start_thumbs();
    }

    pub fn fit_width(self: &Rc<Self>) {
        let w = self.w();
        let size = w.window().size().to_logical(w.window().scale_factor());
        let compact = size.width < 760.0;
        let avail = size.width - if compact { 0.0 } else { 156.0 + 300.0 } - 48.0;
        let pw = w.get_page_w().max(1.0);
        let z = (avail / pw).clamp(0.1, 6.0);
        w.invoke_zoom_to(z);
        self.render_page();
    }

    pub fn goto_page(self: &Rc<Self>, n: i32) {
        let w = self.w();
        {
            let mut app = self.app.borrow_mut();
            let Some(ed) = app.editor.as_mut() else { return };
            if n < 0 || n as usize >= ed.page_count() {
                return;
            }
            ed.cur = n as usize;
            ed.sel = None;
            let (pw, ph) = ed.page_size(ed.cur);
            w.set_page_w(pw as f32);
            w.set_page_h(ph as f32);
            w.set_cur_page(n);
        }
        w.set_sel(-1);
        w.set_page_image(Image::default());
        self.render_page();
    }

    /// Renders the current page in the background at the zoom's pixel density (at most 4096 px on the long side).
    pub fn render_page(self: &Rc<Self>) {
        let w = self.w();
        let (render, cur, (pw, ph)) = {
            let app = self.app.borrow();
            let Some(ed) = &app.editor else { return };
            (ed.render.clone(), ed.cur, ed.page_size(ed.cur))
        };
        let dpr = w.window().scale_factor();
        let mut scale = w.get_zoom() * dpr;
        let cap = 4096.0 / pw.max(ph) as f32;
        scale = scale.min(cap).max(0.2);
        let gen = self.render_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let genc = self.render_gen.clone();
        let weak = self.win.clone();
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = render.render(cur, scale);
            let ms = t0.elapsed().as_millis();
            if genc.load(std::sync::atomic::Ordering::SeqCst) != gen {
                return;
            }
            if let Ok(img) = res {
                let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
                let _ = slint::invoke_from_event_loop(move || {
                    if genc.load(std::sync::atomic::Ordering::SeqCst) != gen {
                        return;
                    }
                    if let Some(w) = weak.upgrade() {
                        if w.get_cur_page() as usize == cur {
                            w.set_page_image(Image::from_rgba8(buf));
                        }
                    }
                    if std::env::var_os("SEALWORKS_TRACE").is_some() {
                        eprintln!("render page {} at {:.2}: {} ms", cur + 1, scale, ms);
                    }
                });
            }
        });
        self.rendered_at.set(scale);
    }

    fn start_thumbs(&self) {
        let (render, n) = {
            let app = self.app.borrow();
            let Some(ed) = &app.editor else { return };
            (ed.render.clone(), ed.page_count())
        };
        // VecModel is not Send: the worker sends pixels, the event loop updates the model by index
        let weak = self.win.clone();
        std::thread::spawn(move || {
            for i in 0..n {
                let Ok(img) = render.thumbnail(i, 120) else { continue };
                let buf = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
                let weak = weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(w) = weak.upgrade() else { return };
                    let m = w.get_thumbs();
                    if let Some(mut row) = m.row_data(i) {
                        row.img = Image::from_rgba8(buf);
                        m.set_row_data(i, row);
                    }
                });
            }
        });
    }

    fn item_image(&self, it: &sw_model::Item) -> Image {
        let key = (it.asset_id.clone().unwrap_or_default(), it.fx.remove_bg(), ink_idx(it.fx.ink()));
        if let Some(i) = self.item_imgs.borrow().get(&key) {
            return i.clone();
        }
        let img = self.app.borrow_mut().item_preview(it).map(|i| to_image(&i)).unwrap_or_default();
        self.item_imgs.borrow_mut().insert(key, img.clone());
        img
    }

    fn item_view(&self, it: &sw_model::Item, n: usize) -> ItemView {
        let app = self.app.borrow();
        let a = it.asset_id.as_deref().and_then(|id| app.asset(id));
        let kind = a.map(|a| a.kind.clone()).unwrap_or_default();
        let name = a.map(|a| a.name.clone()).unwrap_or_else(|| tr(app.lang, "ov.item"));
        let kind_label = tr(app.lang, &format!("kind.{}", if kind.is_empty() { "image" } else { &kind }));
        let label = tr_args(app.lang, "ov.aria", &[("kind", Arg::from(kind_label)), ("name", Arg::from(name)), ("page", Arg::from(it.page + 1))]);
        drop(app);
        let _ = n;
        ItemView {
            id: it.id.clone().into(),
            page: it.page as i32,
            x: it.x as f32,
            y: it.y as f32,
            w: it.w as f32,
            h: it.h as f32,
            rot: it.rot as f32,
            opacity: it.opacity as f32,
            img: self.item_image(it),
            label: label.into(),
            kind: kind.into(),
            remove_bg: it.fx.remove_bg(),
            ink: ink_idx(it.fx.ink()),
        }
    }

    pub fn refresh_items(&self) {
        let items: Vec<sw_model::Item> = self.app.borrow().editor.as_ref().map(|e| e.items.clone()).unwrap_or_default();
        let rows: Vec<ItemView> = items.iter().enumerate().map(|(i, it)| self.item_view(it, i)).collect();
        self.items.set_vec(rows);
        let sel = self.app.borrow().editor.as_ref().and_then(|e| e.sel).map(|i| i as i32).unwrap_or(-1);
        self.w().set_sel(sel);
        // the page list's markers
        let marks: Vec<bool> = {
            let app = self.app.borrow();
            match &app.editor {
                Some(ed) => (0..ed.page_count()).map(|p| ed.items.iter().any(|o| o.page as usize == p)).collect(),
                None => vec![],
            }
        };
        for (i, m) in marks.into_iter().enumerate() {
            if let Some(mut r) = self.thumbs.row_data(i) {
                if r.has_items != m {
                    r.has_items = m;
                    self.thumbs.set_row_data(i, r);
                }
            }
        }
    }

    fn refresh_item(&self, i: usize) {
        let it = self.app.borrow().editor.as_ref().and_then(|e| e.items.get(i).cloned());
        if let Some(it) = it {
            let v = self.item_view(&it, i);
            self.items.set_row_data(i, v);
        }
    }

    fn sel(&self) -> Option<usize> {
        let s = self.w().get_sel();
        (s >= 0 && (s as usize) < self.items.row_count()).then_some(s as usize)
    }

    fn report<T>(&self, r: Result<T, String>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.toast(&e, true);
                None
            }
        }
    }

    pub fn place(self: &Rc<Self>, asset_id: &str) {
        let r = self.app.borrow_mut().place(asset_id, None, None);
        if let Some(i) = self.report(r) {
            self.refresh_items();
            self.w().set_sel(i as i32);
            let label = self.items.row_data(i).map(|r| r.label.to_string()).unwrap_or_default();
            self.toast(&tr_args(self.app.borrow().lang, "ov.placed", &[("label", Arg::from(label))]), false);
        }
    }

    // ---------------------------------------------------------------- save / seal / verify

    pub fn open_save(&self, seal: bool) {
        let w = self.w();
        let (name, dir) = self.app.borrow().save_suggestion();
        *self.save_dir.borrow_mut() = dir.clone();
        w.set_save_name(name.into());
        w.set_save_dir(dir.map(|d| d.display().to_string()).unwrap_or_default().into());
        w.set_save_seal(seal);
        let id = self.app.borrow().sealer();
        w.set_has_sealer(id.is_some());
        w.set_sealer_text(
            id.map(|i| tr_args(self.app.borrow().lang, "save.seal.as", &[("name", Arg::from(i.name))]) + " · " + &short_fp(&i.fingerprint))
                .unwrap_or_default()
                .into(),
        );
        w.set_dialog("save".into());
    }

    pub fn do_save(self: &Rc<Self>) -> Option<crate::model::SaveOutcome> {
        let w = self.w();
        let Some(dir) = self.save_dir.borrow().clone() else {
            self.toast(&self.t("save.pickFolder"), true);
            return None;
        };
        let name = w.get_save_name().to_string();
        let seal = w.get_save_seal();
        let sealer = w.get_sealer_name().to_string();
        w.set_saving(true);
        let r = self.app.borrow_mut().save(&dir, &name, seal, Some(&sealer));
        w.set_saving(false);
        let out = self.report(r)?;
        w.set_dialog("".into());
        let lang = self.app.borrow().lang;
        self.toast(&tr_args(lang, if out.sealed { "save.doneSealed" } else { "save.done" }, &[("file", Arg::from(out.file_name.clone()))]), false);
        *self.last_saved.borrow_mut() = Some(out.path.clone());
        self.refresh_home();
        Some(out)
    }

    pub fn verify_path(&self, path: &std::path::Path) -> Option<sw_seal::VerifyReport> {
        let w = self.w();
        let lang = self.app.borrow().lang;
        let file = crate::model::file_name(path);
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                w.set_verify(VerifyView { state: "error".into(), file: file.into(), headline: tr_args(lang, "verify.fail", &[("msg", Arg::from(e.to_string()))]).into(), ..Default::default() });
                return None;
            }
        };
        match self.app.borrow().verify_bytes(&bytes) {
            Ok(rep) => {
                let (state, head, body) = match rep.status {
                    sw_seal::Status::Intact => ("intact", "seal.intact", "verify.intact.p"),
                    sw_seal::Status::Modified => ("modified", "seal.modified", "verify.modified.p"),
                    sw_seal::Status::Invalid => ("invalid", "seal.invalid", "verify.invalid.p"),
                    _ => ("none", "seal.none", "verify.none.p"),
                };
                // the signature that covers the whole file is the last one; with more than one, every signer is
                // named, so an earlier seal can't stand in for whoever signed the file as it is now
                let s = rep.signatures.last();
                let who = |s: &sw_seal::SignatureInfo| s.name.clone() + &s.org.as_ref().map(|o| format!(" · {o}")).unwrap_or_default();
                let mut signer = s.map(who).unwrap_or_default();
                if rep.signatures.len() > 1 {
                    let all: Vec<String> = rep.signatures.iter().map(|x| x.name.clone()).collect();
                    let n = crate::i18n::tr_args(lang, "verify.n", &[("n", sw_i18n::Arg::Num(rep.signatures.len() as i64))]);
                    signer = format!("{signer}  ({n}: {})", all.join(", "));
                }
                w.set_verify(VerifyView {
                    state: state.into(),
                    file: file.into(),
                    headline: tr(lang, head).into(),
                    body: tr(lang, body).into(),
                    signer: signer.into(),
                    signed_at: s.and_then(|s| s.signed_at).map(|t| crate::util::date_time(lang, t)).unwrap_or_default().into(),
                    fingerprint: s.map(|s| s.fingerprint.clone()).unwrap_or_default().into(),
                    mine: s.map(|s| s.mine).unwrap_or(false),
                });
                Some(rep)
            }
            Err(e) => {
                w.set_verify(VerifyView { state: "error".into(), file: file.into(), headline: tr_args(lang, "verify.fail", &[("msg", Arg::from(e))]).into(), ..Default::default() });
                None
            }
        }
    }

    // ---------------------------------------------------------------- pad

    fn pad_sync(&self) {
        let w = self.w();
        let ink = w.get_pad_ink().clamp(0, 2);
        let width = assets::WEIGHTS[w.get_pad_weight().clamp(0, 2) as usize];
        let rows: Vec<PadStroke> = self.strokes.borrow().iter().map(|s| PadStroke { commands: assets::stroke_commands(s).into(), ink, width }).collect();
        self.pad.set_vec(rows);
    }

    pub fn pad_point(&self, x: f32, y: f32, start: bool) {
        let w = self.w();
        let color = sw_pdf::stamp::color(assets::INKS[w.get_pad_ink().clamp(0, 2) as usize]);
        let width = assets::WEIGHTS[w.get_pad_weight().clamp(0, 2) as usize];
        let t = self.pad_t0.elapsed().as_secs_f64() * 1000.0;
        {
            let mut st = self.strokes.borrow_mut();
            if start || st.is_empty() {
                st.push(Stroke { pts: vec![], color, width });
            }
            let s = st.last_mut().unwrap();
            if let Some(l) = s.pts.last() {
                if (l.x - x).hypot(l.y - y) < 1.0 {
                    return;
                }
            }
            s.pts.push(Pt { x, y, t });
        }
        self.pad_sync();
    }

    pub fn pad_save(self: &Rc<Self>) {
        let w = self.w();
        // the chosen ink and weight apply to every stroke (as the page's swatches do)
        let color = sw_pdf::stamp::color(assets::INKS[w.get_pad_ink().clamp(0, 2) as usize]);
        let width = assets::WEIGHTS[w.get_pad_weight().clamp(0, 2) as usize];
        let strokes: Vec<Stroke> = self.strokes.borrow().iter().map(|s| Stroke { pts: s.pts.clone(), color, width }).collect();
        let r = self.app.borrow_mut().add_drawn_signature(&strokes);
        if let Some(id) = self.report(r) {
            self.strokes.borrow_mut().clear();
            self.pad_sync();
            w.set_dialog("".into());
            self.refresh_assets();
            if self.app.borrow().editor.is_some() {
                self.place(&id);
            } else {
                self.toast(&self.t("draw.added"), false);
            }
        }
    }

    pub fn text_preview(&self) {
        let w = self.w();
        let text = w.get_txt_text().to_string();
        if text.trim().is_empty() {
            w.set_txt_preview(Image::default());
            return;
        }
        let font = ["sans", "pen", "serif"][w.get_txt_font().clamp(0, 2) as usize];
        let color = assets::INKS[w.get_txt_ink().clamp(0, 2) as usize];
        let r = self.app.borrow_mut().render_text(text.trim(), font, color);
        if let Ok(img) = r {
            w.set_txt_preview(to_image(&img));
        }
    }

    // ---------------------------------------------------------------- wiring

    fn connect(ui: &Rc<Ui>, w: &AppWindow) {
        macro_rules! cb {
            ($on:ident, |$u:ident $(, $a:ident : $t:ty)*| $body:block) => {{
                let weak = Rc::downgrade(ui);
                w.$on(move |$($a: $t),*| {
                    if let Some($u) = weak.upgrade() { $body }
                });
            }};
        }

        cb!(on_open_pdf, |u| {
            let title = u.t("menu.open");
            match crate::platform::pick_pdf(&title) {
                Some(p) => {
                    let r = u.app.borrow_mut().open_pdf_path(&p);
                    if u.report(r).is_some() {
                        u.refresh_home();
                        u.enter_editor();
                    }
                }
                None if !crate::platform::HAS_PICKER => {
                    let r = crate::fixture::open_example(&mut u.app.borrow_mut());
                    if u.report(r).is_some() {
                        u.toast(&u.t("android.pick"), false);
                        u.refresh_home();
                        u.enter_editor();
                    }
                }
                None => {}
            }
        });
        cb!(on_open_doc, |u, id: SharedString| {
            let r = u.app.borrow_mut().open_doc(&id);
            if u.report(r).is_some() {
                u.refresh_home();
                u.enter_editor();
            }
        });
        cb!(on_remove_doc, |u, id: SharedString| {
            let name = u.app.borrow().docs.iter().find(|d| d.id == id.as_str()).map(|d| d.name.clone()).unwrap_or_default();
            let r = u.app.borrow_mut().remove_doc(&id);
            if u.report(r).is_some() {
                u.refresh_home();
                let lang = u.app.borrow().lang;
                u.toast(&tr_args(lang, "home.removed", &[("name", Arg::from(name))]), false);
            }
        });
        cb!(on_go_home, |u| {
            u.app.borrow_mut().close_editor();
            u.render_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            u.items.set_vec(vec![]);
            u.refresh_home();
            u.w().set_screen(0);
        });
        cb!(on_goto_page, |u, n: i32| { u.goto_page(n); });
        cb!(on_fit_width, |u| { u.fit_width(); });
        cb!(on_zoom_changed, |u| {
            let weak = Rc::downgrade(&u);
            u.zoom_timer.start(TimerMode::SingleShot, Duration::from_millis(160), move || {
                if let Some(u) = weak.upgrade() {
                    u.render_page();
                }
            });
        });
        cb!(on_select, |u, i: i32| {
            let n = u.items.row_count() as i32;
            let i = if i >= 0 && i < n { i } else { -1 };
            if let Some(ed) = u.app.borrow_mut().editor.as_mut() {
                ed.sel = (i >= 0).then_some(i as usize);
            }
            // an item on another page: go there
            if i >= 0 {
                if let Some(r) = u.items.row_data(i as usize) {
                    if r.page != u.w().get_cur_page() {
                        u.goto_page(r.page);
                    }
                }
            }
            u.w().set_sel(i);
        });
        cb!(on_item_committed, |u, i: i32| {
            let Some(row) = u.items.row_data(i as usize) else { return };
            let r = u.app.borrow_mut().edit_item(i as usize, |o| {
                o.x = row.x as f64;
                o.y = row.y as f64;
                o.w = row.w as f64;
                o.h = row.h as f64;
                o.rot = row.rot as f64;
            });
            u.report(r);
            u.refresh_item(i as usize);
        });
        cb!(on_nudge, |u, dx: f32, dy: f32, dw: f32, drot: f32| {
            let Some(i) = u.sel() else { return };
            let r = u.app.borrow_mut().edit_item(i, |o| {
                o.x += dx as f64;
                o.y += dy as f64;
                if dw != 0.0 {
                    let (cx, cy, k) = (o.x + o.w / 2.0, o.y + o.h / 2.0, o.h / o.w.max(0.001));
                    o.w = (o.w + dw as f64).max(4.0);
                    o.h = o.w * k;
                    o.x = cx - o.w / 2.0;
                    o.y = cy - o.h / 2.0;
                }
                o.rot += drot as f64;
            });
            u.report(r);
            u.refresh_item(i);
        });
        cb!(on_set_opacity, |u, v: f32| {
            let Some(i) = u.sel() else { return };
            let r = u.app.borrow_mut().set_opacity(i, v as f64);
            u.report(r);
            u.refresh_item(i);
        });
        cb!(on_set_remove_bg, |u, on: bool| {
            let Some(i) = u.sel() else { return };
            let r = u.app.borrow_mut().set_remove_bg(i, on);
            u.report(r);
            u.refresh_item(i);
        });
        cb!(on_set_ink, |u, ink: i32| {
            let Some(i) = u.sel() else { return };
            let c = (0..3).contains(&ink).then(|| assets::INKS[ink as usize]);
            let r = u.app.borrow_mut().set_ink(i, c);
            u.report(r);
            u.refresh_item(i);
        });
        cb!(on_delete_item, |u| {
            let Some(i) = u.sel() else { return };
            let label = u.items.row_data(i).map(|r| r.label.to_string()).unwrap_or_default();
            let r = u.app.borrow_mut().remove_item(i);
            if u.report(r).is_some() {
                u.refresh_items();
                let lang = u.app.borrow().lang;
                u.toast(&tr_args(lang, "ov.removed", &[("label", Arg::from(label))]).split(". ").next().unwrap_or("").to_string(), false);
            }
        });
        cb!(on_place_asset, |u, id: SharedString| { u.place(&id); });
        cb!(on_remove_asset, |u, id: SharedString| {
            let name = u.app.borrow().asset(&id).map(|a| a.name.clone()).unwrap_or_default();
            let r = u.app.borrow_mut().hide_asset(&id);
            if u.report(r).is_some() {
                u.refresh_assets();
                let lang = u.app.borrow().lang;
                u.toast(&tr_args(lang, "lib.removed", &[("name", Arg::from(name))]), false);
            }
        });
        cb!(on_open_draw, |u| {
            u.strokes.borrow_mut().clear();
            u.pad_sync();
            u.w().set_dialog("draw".into());
        });
        cb!(on_pad_down, |u, x: f32, y: f32| { u.pad_point(x, y, true); });
        cb!(on_pad_move, |u, x: f32, y: f32| { u.pad_point(x, y, false); });
        cb!(on_pad_up, |_u| {});
        cb!(on_pad_undo, |u| {
            u.strokes.borrow_mut().pop();
            u.pad_sync();
        });
        cb!(on_pad_clear, |u| {
            u.strokes.borrow_mut().clear();
            u.pad_sync();
        });
        cb!(on_pad_save, |u| { u.pad_save(); });
        cb!(on_import_image, |u| {
            let title = u.t("menu.addImage");
            let Some(p) = crate::platform::pick_image(&title) else {
                if !crate::platform::HAS_PICKER {
                    u.toast(&u.t("android.pick"), true);
                }
                return;
            };
            let r = u.app.borrow_mut().add_image_file(&p);
            if let Some(id) = u.report(r) {
                u.refresh_assets();
                if u.app.borrow().editor.is_some() {
                    u.place(&id);
                }
            }
        });
        cb!(on_open_text, |u| {
            let w = u.w();
            w.set_txt_text("".into());
            w.set_txt_preview(Image::default());
            w.set_today(crate::util::today_text(u.app.borrow().lang).into());
            w.set_dialog("text".into());
        });
        cb!(on_text_changed, |u| { u.text_preview(); });
        cb!(on_text_add, |u| {
            let w = u.w();
            let text = w.get_txt_text().to_string();
            let font = ["sans", "pen", "serif"][w.get_txt_font().clamp(0, 2) as usize];
            let color = assets::INKS[w.get_txt_ink().clamp(0, 2) as usize];
            let r = u.app.borrow_mut().add_text_stamp(&text, font, color);
            if let Some(id) = u.report(r) {
                w.set_dialog("".into());
                u.refresh_assets();
                if u.app.borrow().editor.is_some() {
                    u.place(&id);
                }
            }
        });
        cb!(on_open_save, |u, seal: bool| {
            if u.items.row_count() == 0 {
                u.toast(&u.t("save.nothing"), false);
                return;
            }
            u.open_save(seal);
        });
        cb!(on_save_pick_dir, |u| {
            let title = u.t("save.pickFolder");
            let start = u.save_dir.borrow().clone();
            if let Some(d) = crate::platform::pick_folder(&title, start.as_deref()) {
                u.w().set_save_dir(d.display().to_string().into());
                *u.save_dir.borrow_mut() = Some(d);
            }
        });
        cb!(on_do_save, |u| { u.do_save(); });
        cb!(on_open_verify, |u| {
            u.w().set_verify(VerifyView::default());
            u.w().set_dialog("verify".into());
        });
        cb!(on_verify_pick, |u| {
            let title = u.t("verify.pickTitle");
            let p = crate::platform::pick_pdf(&title).or_else(|| if crate::platform::HAS_PICKER { None } else { u.last_saved.borrow().clone() });
            if let Some(p) = p {
                u.verify_path(&p);
            }
        });
        cb!(on_set_lang, |u, l: i32| {
            let lang = if l == 0 { Lang::Ko } else { Lang::En };
            u.app.borrow_mut().set_lang(lang);
            let w = u.w();
            w.global::<Tr>().set_lang(l);
            w.set_today(crate::util::today_text(lang).into());
            u.refresh_home();
            if u.app.borrow().editor.is_some() {
                u.refresh_items();
            }
        });
        cb!(on_close_dialog, |u| {
            u.w().set_dialog("".into());
        });
    }
}

fn ink_idx(ink: Option<&str>) -> i32 {
    match ink {
        Some(c) => assets::INKS.iter().position(|x| x.eq_ignore_ascii_case(c)).map(|i| i as i32).unwrap_or(-1),
        None => -1,
    }
}

pub fn short_fp(fp: &str) -> String {
    let g: Vec<&str> = fp.split(' ').collect();
    g.iter().take(4).cloned().collect::<Vec<_>>().join(" ") + if g.len() > 4 { " …" } else { "" }
}
