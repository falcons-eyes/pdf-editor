//! Sealworks (Rust): the Slint app for macOS, Windows and Android. See rust/ARCHITECTURE.md.
//!
//! - [`model`]: the app without UI (Library, open document, items, save, seal, verify)
//! - `ui`: the Slint window's glue; `selftest`: the scripted run (`sealworks --selftest <dir>`)

slint::include_modules!();

pub mod adapt;
pub mod assets;
pub mod fixture;
pub mod fonts;
pub mod i18n;
pub mod model;
pub mod platform;
pub mod selftest;
pub mod ui;
pub mod util;

use std::path::{Path, PathBuf};

use std::time::Instant;

pub use model::App;

/// Prints the time to the first frame once (cold start measurement).
fn report_first_frame(w: &AppWindow, t0: Instant) {
    let done = std::cell::Cell::new(false);
    let _ = w.window().set_rendering_notifier(move |state, _| {
        if matches!(state, slint::RenderingState::AfterRendering) && !done.get() {
            done.set(true);
            eprintln!("sealworks: first frame {} ms after start", t0.elapsed().as_millis());
        }
    });
}

pub fn run_with(store_dir: &Path, cache_dir: &Path, fallback_save: Option<PathBuf>, script: Option<selftest::Script>, t0: Instant) -> Result<(), String> {
    fonts::register_render_fallback();
    let mut app = App::open(store_dir, cache_dir)?;
    app.fallback_save_dir = fallback_save.or_else(platform::documents_dir);
    let w = AppWindow::new().map_err(|e| e.to_string())?;
    report_first_frame(&w, t0);
    // SEALWORKS_SIZE=411x900: a phone-sized window on the desktop (to check the compact layout)
    if let Some((a, b)) = std::env::var("SEALWORKS_SIZE").ok().and_then(|s| s.split_once('x').map(|(a, b)| (a.to_string(), b.to_string()))) {
        if let (Ok(a), Ok(b)) = (a.parse::<f32>(), b.parse::<f32>()) {
            w.window().set_size(slint::LogicalSize::new(a, b));
        }
    }
    let ui = ui::Ui::new(app, &w);
    // SEALWORKS_OPEN=<pdf>: open a document at start (measurements, "open with")
    if let Some(p) = std::env::var_os("SEALWORKS_OPEN") {
        let r = ui.app.borrow_mut().open_pdf_path(Path::new(&p));
        match r {
            Ok(()) => {
                ui.refresh_home();
                ui.enter_editor();
            }
            Err(e) => eprintln!("sealworks: {e}"),
        }
    }
    if let Some(s) = script {
        selftest::start(ui.clone(), s);
    }
    let r = w.run().map_err(|e| e.to_string());
    drop(ui);
    r
}

/// Desktop entry: the store from PDFE_HOME_OVERRIDE or the OS location (sw-store), a cache next to it.
pub fn run_desktop(script: Option<selftest::Script>, t0: Instant) -> Result<(), String> {
    let store_dir = sw_store::store_dir().map_err(|e| e.to_string())?;
    let cache = match sw_store::location::home_override() {
        Some(h) => h.join("Library").join("Caches").join("Sealworks RS"),
        None => std::env::temp_dir().join("sealworks-rs-cache"),
    };
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    run_with(&store_dir, &cache, None, script, t0)
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    let t0 = Instant::now();
    let files = app.internal_data_path().unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let store_dir = sw_store::android_store_dir(&files);
    let cache = files.parent().map(|p| p.join("cache")).unwrap_or_else(|| files.join("cache"));
    let _ = std::fs::create_dir_all(&cache);
    let saved = files.join("saved");
    let _ = std::fs::create_dir_all(&saved);
    slint::android::init(app).unwrap();
    // `adb shell am start ... --es selftest 1` is not readable from NativeActivity; a marker file starts the script
    let script = files.join("selftest").exists().then(|| selftest::Script { out: files.join("selftest-out"), hold_secs: 600, pages: 20, quit: false });
    if let Err(e) = run_with(&store_dir, &cache, Some(saved), script, t0) {
        eprintln!("sealworks: {e}");
    }
}
