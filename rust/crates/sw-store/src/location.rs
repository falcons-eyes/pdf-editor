//! Where the data store lives.
//!
//! The page keeps its store at the page path `~/Library/Application Support/PDF Editor`
//! (`Store.DIR`), which `desktop/src/paths.js` maps to:
//! - macOS: `~/Library/Application Support/PDF Editor`
//! - Windows: `%APPDATA%\PDF Editor` (Electron's `app.getPath("appData")`)
//! - Linux: `$XDG_CONFIG_HOME/PDF Editor` or `~/.config/PDF Editor`
//! - Android (Capacitor, `mobile/src/android-desktop.js`): `<filesDir>/store`
//!
//! `PDFE_HOME_OVERRIDE=<dir>` (tests, development) wins everywhere: `~` becomes that folder and the
//! mapping is literal, so the store is `<dir>/Library/Application Support/PDF Editor` on every OS.
//!
//! Not covered: the Mac App Store build (its container's appData) and the Microsoft Store build
//! (the package's LocalState); the Rust app is a regular build.

use std::path::{Path, PathBuf};
use sw_model::{Error, Result};

/// The store folder's name under the OS's application data folder.
pub const APP_FOLDER: &str = "PDF Editor";
/// Same variable as the Electron app.
pub const HOME_OVERRIDE_ENV: &str = "PDFE_HOME_OVERRIDE";
/// The page's own path of the store.
pub const STORE_PAGE_PATH: &str = "~/Library/Application Support/PDF Editor";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    MacOs,
    Windows,
    Linux,
    Android,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "android") {
            Os::Android
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// What the store location depends on (read from the environment by [`Env::from_process`]).
#[derive(Clone, Debug, Default)]
pub struct Env {
    /// `PDFE_HOME_OVERRIDE`
    pub home_override: Option<PathBuf>,
    /// the user's home folder
    pub home: Option<PathBuf>,
    /// `%APPDATA%` (Windows)
    pub appdata: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME` (Linux)
    pub xdg_config_home: Option<PathBuf>,
    /// the app's files dir (Android: `Context.getFilesDir()`, passed in by the app)
    pub android_files_dir: Option<PathBuf>,
}

impl Env {
    pub fn from_process() -> Env {
        let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        Env {
            home_override: home_override(),
            home: var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }),
            appdata: var("APPDATA"),
            xdg_config_home: var("XDG_CONFIG_HOME"),
            android_files_dir: None,
        }
    }
}

/// `PDFE_HOME_OVERRIDE`, made absolute and with symlinks resolved (as main.js does), if set.
pub fn home_override() -> Option<PathBuf> {
    let v = std::env::var_os(HOME_OVERRIDE_ENV).filter(|v| !v.is_empty())?;
    let p = PathBuf::from(v);
    let abs = if p.is_absolute() { p } else { std::env::current_dir().ok()?.join(p) };
    Some(std::fs::canonicalize(&abs).unwrap_or(abs))
}

/// The store folder for `os` given `env`. The override always wins.
pub fn store_dir_for(os: Os, env: &Env) -> Result<PathBuf> {
    if let Some(h) = &env.home_override {
        return Ok(h.join("Library").join("Application Support").join(APP_FOLDER));
    }
    let need = |v: &Option<PathBuf>, what: &str| v.clone().ok_or_else(|| Error::Unsupported(format!("no {what}: can't find the data store")));
    Ok(match os {
        Os::MacOs => need(&env.home, "home folder")?.join("Library").join("Application Support").join(APP_FOLDER),
        Os::Windows => need(&env.appdata, "%APPDATA%")?.join(APP_FOLDER),
        Os::Linux => match &env.xdg_config_home {
            Some(x) if x.is_absolute() => x.join(APP_FOLDER),
            _ => need(&env.home, "home folder")?.join(".config").join(APP_FOLDER),
        },
        Os::Android => need(&env.android_files_dir, "files dir")?.join("store"),
    })
}

/// The store folder of this process (desktop). On Android use [`android_store_dir`].
pub fn store_dir() -> Result<PathBuf> {
    store_dir_for(Os::current(), &Env::from_process())
}

/// The store folder on Android: `<files_dir>/store`, unless `PDFE_HOME_OVERRIDE` is set.
pub fn android_store_dir(files_dir: &Path) -> PathBuf {
    let env = Env { home_override: home_override(), android_files_dir: Some(files_dir.to_path_buf()), ..Env::default() };
    store_dir_for(Os::Android, &env).expect("files dir given")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_os() {
        let env = Env {
            home: Some("/Users/demo".into()),
            appdata: Some(r"C:\Users\demo\AppData\Roaming".into()),
            android_files_dir: Some("/data/user/0/com.example/files".into()),
            ..Env::default()
        };
        assert_eq!(store_dir_for(Os::MacOs, &env).unwrap(), Path::new("/Users/demo/Library/Application Support/PDF Editor"));
        assert_eq!(store_dir_for(Os::Windows, &env).unwrap(), Path::new(r"C:\Users\demo\AppData\Roaming").join("PDF Editor"));
        assert_eq!(store_dir_for(Os::Linux, &env).unwrap(), Path::new("/Users/demo/.config/PDF Editor"));
        assert_eq!(store_dir_for(Os::Android, &env).unwrap(), Path::new("/data/user/0/com.example/files/store"));
        let o = Env { home_override: Some("/tmp/h".into()), ..env };
        for os in [Os::MacOs, Os::Windows, Os::Linux, Os::Android] {
            assert_eq!(store_dir_for(os, &o).unwrap(), Path::new("/tmp/h/Library/Application Support/PDF Editor"));
        }
        assert!(store_dir_for(Os::Windows, &Env::default()).is_err());
    }
}
