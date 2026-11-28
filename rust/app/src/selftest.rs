//! The scripted run: opens a made-up PDF, places a drawn signature, a text stamp, a date stamp and an image stamp
//! through the app's own model API, edits them (move, resize, rotate, opacity), saves, seals and saves, verifies
//! (and checks that a changed copy reads "modified after sealing"), with window snapshots along the way.
//! Results go to `<out>/selftest.json`; the exit code is 0 only if every check passed.

use crate::assets::{Pt, Stroke};
use crate::ui::Ui;
use crate::AppWindow;
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Script {
    pub out: PathBuf,
    /// keep the window open this long at the end (for external RSS and screenshot tools)
    pub hold_secs: u64,
    pub pages: usize,
    /// quit when done
    pub quit: bool,
}

struct State {
    step: usize,
    wait_until: Option<Instant>,
    checks: Vec<(String, bool, String)>,
    timings: Vec<(String, u128)>,
    saved: Option<PathBuf>,
    sealed: Option<PathBuf>,
    t0: Instant,
}

fn snapshot(w: &AppWindow, path: &Path) -> Result<(), String> {
    let buf = w.window().take_snapshot().map_err(|e| e.to_string())?;
    let img = image::RgbaImage::from_raw(buf.width(), buf.height(), buf.as_bytes().to_vec()).ok_or("snapshot")?;
    img.save(path).map_err(|e| e.to_string())
}

/// A made-up handwritten-looking signature, in pad pixels (the pad is about 600 × 220).
fn signature_strokes() -> Vec<Stroke> {
    let mut strokes = vec![];
    let mut t = 0.0;
    let mut s1 = vec![];
    for i in 0..60 {
        let f = i as f32 / 59.0;
        let x = 60.0 + f * 300.0;
        let y = 120.0 - (f * 18.0).sin() * 28.0 * (1.0 - f * 0.5) - f * 20.0;
        t += 12.0;
        s1.push(Pt { x, y, t });
    }
    strokes.push(Stroke { pts: s1, color: [0x1d, 0x3f, 0xb8], width: 2.6 });
    let mut s2 = vec![];
    for i in 0..20 {
        let f = i as f32 / 19.0;
        t += 10.0;
        s2.push(Pt { x: 80.0 + f * 320.0, y: 150.0 - f * 6.0, t });
    }
    strokes.push(Stroke { pts: s2, color: [0x1d, 0x3f, 0xb8], width: 2.6 });
    strokes
}

pub fn start(ui: Rc<Ui>, script: Script) {
    let _ = std::fs::create_dir_all(script.out.join("shots"));
    let _ = std::fs::create_dir_all(script.out.join("in"));
    let _ = std::fs::create_dir_all(script.out.join("saved"));
    let st = Rc::new(RefCell::new(State { step: 0, wait_until: None, checks: vec![], timings: vec![], saved: None, sealed: None, t0: Instant::now() }));
    let timer = Rc::new(Timer::default());
    let tk = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(120), move || {
        let mut s = st.borrow_mut();
        if let Some(t) = s.wait_until {
            if Instant::now() < t {
                return;
            }
            s.wait_until = None;
        }
        let step = s.step;
        s.step += 1;
        drop(s);
        let more = run_step(&ui, &script, &st, step);
        if !more {
            tk.stop();
        }
    });
    // keep the timer alive for the window's lifetime
    std::mem::forget(timer);
}

fn check(st: &Rc<RefCell<State>>, name: &str, ok: bool, detail: impl Into<String>) {
    let d = detail.into();
    eprintln!("{} {name}{}", if ok { "ok  " } else { "FAIL" }, if d.is_empty() { String::new() } else { format!(" — {d}") });
    st.borrow_mut().checks.push((name.into(), ok, d));
}
fn wait(st: &Rc<RefCell<State>>, ms: u64) {
    st.borrow_mut().wait_until = Some(Instant::now() + Duration::from_millis(ms));
}
fn shot(ui: &Ui, script: &Script, name: &str) {
    let w = ui.win.upgrade().unwrap();
    let p = script.out.join("shots").join(format!("{name}.png"));
    match snapshot(&w, &p) {
        Ok(()) => eprintln!("     snapshot {}", p.display()),
        Err(e) => eprintln!("     snapshot failed: {e}"),
    }
}

fn run_step(ui: &Rc<Ui>, script: &Script, st: &Rc<RefCell<State>>, step: usize) -> bool {
    let w = ui.win.upgrade().unwrap();
    match step {
        0 => {
            eprintln!("selftest: store {}", ui.app.borrow().store_dir().display());
            w.invoke_set_lang(0); // Korean first, English later
            shot(ui, script, "01-home-empty");
            // made-up input files
            let pdf = script.out.join("in").join("Made-up agreement.pdf");
            std::fs::write(&pdf, crate::fixture::sample_pdf(script.pages)).unwrap();
            std::fs::write(script.out.join("in").join("made-up-stamp.png"), crate::fixture::sample_stamp_png()).unwrap();
            let t = Instant::now();
            let r = ui.app.borrow_mut().open_pdf_path(&pdf);
            st.borrow_mut().timings.push(("open_pdf_ms".into(), t.elapsed().as_millis()));
            check(st, "open made-up PDF", r.is_ok(), format!("{:?} pages {}", r.err(), ui.app.borrow().editor.as_ref().map(|e| e.page_count()).unwrap_or(0)));
            ui.refresh_home();
            ui.enter_editor();
            wait(st, 1500);
        }
        1 => {
            check(st, "page rendered", w.get_page_image().size().width > 0, format!("{:?}", w.get_page_image().size()));
            let mut app = ui.app.borrow_mut();
            // a drawn signature on the left signature line, a text stamp and a date stamp on the right
            let sig = app.add_drawn_signature(&signature_strokes());
            let txt = app.add_text_stamp("홍길동", "pen", "#1d3fb8");
            let today = crate::util::today_text(app.lang);
            let date = app.add_text_stamp(&today, "sans", "#111318");
            let img = app.add_image_file(&script.out.join("in").join("made-up-stamp.png"));
            check(st, "Library items made", sig.is_ok() && txt.is_ok() && date.is_ok() && img.is_ok(), format!("{:?} {:?} {:?} {:?}", sig.as_ref().err(), txt.as_ref().err(), date.as_ref().err(), img.as_ref().err()));
            let (sig, txt, date, img) = (sig.unwrap(), txt.unwrap(), date.unwrap(), img.unwrap());
            let auto = app.asset(&img).and_then(|a| a.auto_remove_bg).unwrap_or(false);
            check(st, "stamp image: white background detected", auto, "");
            let a = app.place(&sig, Some(0), Some((165.0, 690.0)));
            let b = app.place(&txt, Some(0), Some((425.0, 690.0)));
            let c = app.place(&date, Some(0), Some((425.0, 740.0)));
            let d = app.place(&img, Some(0), Some((480.0, 600.0)));
            let e = app.place(&sig, Some(1), None);
            check(st, "placed 5 items", [&a, &b, &c, &d, &e].iter().all(|r| r.is_ok()), "");
            // edits: move, resize, rotate, opacity
            let r = app
                .move_item(0, 5.0, -3.0)
                .and_then(|_| app.resize_item(3, 64.0))
                .and_then(|_| app.rotate_item(3, 15.0))
                .and_then(|_| app.set_opacity(2, 0.85));
            check(st, "move, resize, rotate, opacity", r.is_ok(), format!("{:?}", r.err()));
            let ed = app.editor.as_ref().unwrap();
            let it = &ed.items[3];
            check(st, "stamp edited", (it.w - 64.0).abs() < 0.01 && (it.rot - 15.0).abs() < 0.01 && it.fx.remove_bg(), format!("w {} rot {} bg {}", it.w, it.rot, it.fx.remove_bg()));
            if let Some(ed) = app.editor.as_mut() {
                ed.sel = Some(3);
            }
            drop(app);
            ui.refresh_assets();
            ui.refresh_items();
            wait(st, 600);
        }
        2 => {
            shot(ui, script, "02-editor-items");
            // the documents.json record has the items (autosave)
            let app = ui.app.borrow();
            let id = app.editor.as_ref().unwrap().doc_id.clone();
            let docs = app.store.documents().unwrap_or_default();
            let n = docs.iter().find(|d| d.id == id).map(|d| d.overlays.len()).unwrap_or(0);
            check(st, "items autosaved to documents.json", n == 5, format!("{n}"));
            drop(app);
            // the dialogs
            w.invoke_open_draw();
            for p in signature_strokes() {
                let mut first = true;
                for q in p.pts {
                    ui.pad_point(q.x + 60.0, q.y, first);
                    first = false;
                }
            }
            wait(st, 300);
        }
        3 => {
            shot(ui, script, "03-draw-dialog");
            w.invoke_close_dialog();
            w.invoke_open_text();
            w.set_txt_text("확인함".into());
            w.set_txt_font(2);
            w.set_txt_ink(2);
            ui.text_preview();
            wait(st, 300);
        }
        4 => {
            shot(ui, script, "04-text-dialog");
            w.invoke_close_dialog();
            ui.open_save(false);
            wait(st, 300);
        }
        5 => {
            shot(ui, script, "05-save-dialog");
            let (name, dir) = ui.app.borrow().save_suggestion();
            let expect_suffix = ui.app.borrow().t("save.suffix");
            check(st, "suggested name has the suffix", name.ends_with(&expect_suffix), format!("{name} in {:?}", dir));
            check(st, "suggested folder is next to the original", dir.as_deref() == Some(script.out.join("in").canonicalize().unwrap().as_path()) || dir.as_deref() == Some(script.out.join("in").as_path()), format!("{:?}", dir));
            // save into the test's own folder
            let t = Instant::now();
            let r = ui.app.borrow_mut().save(&script.out.join("saved"), &name, false, None);
            st.borrow_mut().timings.push(("save_ms".into(), t.elapsed().as_millis()));
            check(st, "saved as a new file", r.is_ok(), format!("{:?}", r.as_ref().map(|o| o.path.display().to_string())));
            st.borrow_mut().saved = r.ok().map(|o| o.path);
            w.invoke_close_dialog();
            ui.open_save(true);
            w.set_sealer_name("Jordan Lee (made up)".into());
            wait(st, 300);
        }
        6 => {
            shot(ui, script, "06-seal-dialog");
            let (name, _) = ui.app.borrow().save_suggestion();
            let t = Instant::now();
            let r = ui.app.borrow_mut().save(&script.out.join("saved"), &format!("{name}_sealed"), true, Some("Jordan Lee (made up)"));
            st.borrow_mut().timings.push(("seal_and_save_ms".into(), t.elapsed().as_millis()));
            check(st, "sealed and saved", r.as_ref().map(|o| o.sealed).unwrap_or(false), format!("{:?}", r.as_ref().err()));
            st.borrow_mut().sealed = r.ok().map(|o| o.path);
            w.invoke_close_dialog();
            ui.refresh_home();
        }
        7 => {
            let (saved, sealed) = { let s = st.borrow(); (s.saved.clone(), s.sealed.clone()) };
            if let Some(p) = &saved {
                let rep = ui.verify_path(p);
                check(st, "plain save reads 'not sealed'", rep.map(|r| r.status == sw_seal::Status::None).unwrap_or(false), "");
                // the items are in the file: the signature line area is no longer white
                let bytes = std::fs::read(p).unwrap();
                let img = sw_render::render_page(&bytes, 0, 1.0).unwrap();
                let ink = (150..190u32).flat_map(|x| (677..697u32).map(move |y| (x, y))).filter(|&(x, y)| img.get_pixel(x, y).0[0] < 200).count();
                check(st, "signature drawn into the saved PDF", ink > 10, format!("{ink} dark pixels near the signature"));
                let pages = sw_pdf::PdfDoc::open(bytes).map(|d| d.page_count()).unwrap_or(0);
                check(st, "saved PDF keeps every page", pages == script.pages, format!("{pages}"));
            }
            if let Some(p) = &sealed {
                w.set_dialog("verify".into());
                let rep = ui.verify_path(p);
                let ok = rep.as_ref().map(|r| r.status == sw_seal::Status::Intact).unwrap_or(false);
                let mine = rep.as_ref().and_then(|r| r.signatures.first()).map(|s| s.mine).unwrap_or(false);
                check(st, "sealed file verifies intact", ok, format!("{:?}", rep.as_ref().map(|r| r.status)));
                check(st, "seal is recognised as mine", mine, "");
                // a changed copy: an incremental update appended after sealing
                let mut b = std::fs::read(p).unwrap();
                b.extend_from_slice(b"\n% changed after sealing\n");
                let changed = script.out.join("saved").join("changed-after-sealing.pdf");
                std::fs::write(&changed, &b).unwrap();
                let rep2 = ui.app.borrow().verify_bytes(&b);
                check(st, "changed copy does not read intact", rep2.as_ref().map(|r| r.status != sw_seal::Status::Intact).unwrap_or(true), format!("{:?}", rep2.as_ref().map(|r| r.status)));
            }
            let log = ui.app.borrow().store.seal_log().map(|l| l.len()).unwrap_or(0);
            check(st, "seal log has the sealed save", log >= 1, format!("{log}"));
            wait(st, 300);
        }
        8 => {
            shot(ui, script, "07-verify-dialog");
            w.invoke_close_dialog();
            w.invoke_set_lang(1);
            wait(st, 300);
        }
        9 => {
            shot(ui, script, "08-editor-english");
            w.set_dialog("about".into());
            wait(st, 300);
        }
        10 => {
            shot(ui, script, "09-about");
            w.invoke_close_dialog();
            w.invoke_go_home();
            wait(st, 400);
        }
        11 => {
            shot(ui, script, "10-home-english");
            w.invoke_set_lang(0);
            let s = st.borrow();
            let passed = s.checks.iter().filter(|c| c.1).count();
            let report = serde_json::json!({
                "passed": passed,
                "failed": s.checks.len() - passed,
                "checks": s.checks.iter().map(|(n, ok, d)| serde_json::json!({"name": n, "ok": ok, "detail": d})).collect::<Vec<_>>(),
                "timings": s.timings.iter().map(|(k, v)| (k.clone(), serde_json::json!(v))).collect::<serde_json::Map<_, _>>(),
                "elapsed_ms": s.t0.elapsed().as_millis() as u64,
                "pid": std::process::id(),
            });
            let _ = std::fs::write(script.out.join("selftest.json"), serde_json::to_string_pretty(&report).unwrap());
            eprintln!("selftest: {passed}/{} checks passed", s.checks.len());
            eprintln!("SELFTEST-DONE pid={}", std::process::id());
            let code = if passed == s.checks.len() { 0 } else { 1 };
            drop(s);
            if script.hold_secs > 0 {
                // reopen the 20-page document so its memory can be measured from outside
                let id = ui.app.borrow().docs.first().map(|d| d.id.clone());
                if let Some(id) = id {
                    if ui.app.borrow_mut().open_doc(&id).is_ok() {
                        ui.enter_editor();
                    }
                }
                let quit = script.quit;
                Timer::single_shot(Duration::from_secs(script.hold_secs), move || {
                    if quit {
                        std::process::exit(code);
                    }
                });
            } else if script.quit {
                std::process::exit(code);
            }
            return false;
        }
        _ => return false,
    }
    true
}
