//! The page's path namespace <-> OS paths (port of `desktop/src/paths.js`).
//!
//! Paths stored in `documents.json`, `prefs.json` and `seal-log.json` are page paths: always
//! `/`-separated; `~` and `~/x` are the home folder, anything else is absolute. On Windows the OS
//! path `C:\a\b` is `/C:/a/b` and `\\srv\share\x` is `//srv/share/x`. The store itself is
//! `~/Library/Application Support/PDF Editor`, which on Windows and Linux is `<appData>/PDF Editor`
//! (`map_app_support`). With a home override (tests) `~` is the override folder and that mapping is
//! literal.
//!
//! Android's page paths (`/android/<id>/<name>` for documents picked through the system picker)
//! are not handled here: they are content URIs, resolved by the Android layer.

use crate::location::{Env, Os};
use std::path::{Path, PathBuf};
use sw_model::{Error, Result};

const APP_SUPPORT: &str = "Library/Application Support";

#[derive(Clone, Debug)]
pub struct PathMapper {
    windows: bool,
    home: String,
    app_data: String,
    map_app_support: bool,
}

impl PathMapper {
    /// `home`: the page's `~`; `app_data`: Electron's appData (`%APPDATA%`, `~/.config`, …);
    /// `home_override`: `~` is a test folder (the mapping is then literal on every OS).
    pub fn new(os: Os, home: impl AsRef<Path>, app_data: impl AsRef<Path>, home_override: bool) -> Self {
        let windows = os == Os::Windows;
        let s = |p: &Path| norm(windows, &p.to_string_lossy());
        PathMapper { windows, home: s(home.as_ref()), app_data: s(app_data.as_ref()), map_app_support: os != Os::MacOs && !home_override }
    }

    /// The mapping of this process (desktop): honours `PDFE_HOME_OVERRIDE`.
    pub fn for_this_process() -> Result<Self> {
        let env = Env::from_process();
        let os = Os::current();
        if let Some(h) = &env.home_override {
            return Ok(PathMapper::new(os, h, h, true));
        }
        let home = env.home.clone().ok_or_else(|| Error::Unsupported("no home folder".into()))?;
        let app_data = match os {
            Os::Windows => env.appdata.clone().ok_or_else(|| Error::Unsupported("no %APPDATA%".into()))?,
            Os::MacOs => home.join("Library").join("Application Support"),
            _ => match &env.xdg_config_home {
                Some(x) if x.is_absolute() => x.clone(),
                _ => home.join(".config"),
            },
        };
        Ok(PathMapper::new(os, home, app_data, false))
    }

    fn sep(&self) -> char {
        if self.windows {
            '\\'
        } else {
            '/'
        }
    }

    fn parts<'a>(&self, s: &'a str) -> Vec<&'a str> {
        let w = self.windows;
        s.split(move |c| c == '/' || (w && c == '\\')).filter(|x| !x.is_empty()).collect()
    }

    fn join(&self, base: &str, parts: &[&str]) -> String {
        let mut s = base.to_string();
        for p in parts {
            if !s.ends_with(self.sep()) {
                s.push(self.sep());
            }
            s.push_str(p);
        }
        norm(self.windows, &s)
    }

    /// page path -> OS path
    pub fn to_os(&self, p: &str) -> Result<PathBuf> {
        if p.is_empty() || p.contains('\0') {
            return Err(Error::Invalid(format!("invalid path: {p:?}")));
        }
        let missing = || Error::io("stat", p, std::io::Error::new(std::io::ErrorKind::NotFound, "no such file or directory"));
        if p == "~" || p.starts_with("~/") {
            let rest = if p == "~" { "" } else { &p[2..] };
            if self.map_app_support && (rest == APP_SUPPORT || rest.starts_with(&format!("{APP_SUPPORT}/"))) {
                return Ok(self.join(&self.app_data, &self.parts(&rest[APP_SUPPORT.len()..])).into());
            }
            return Ok(self.join(&self.home, &self.parts(rest)).into());
        }
        if self.windows {
            if p == "/" {
                return Err(Error::Unsupported("the list of drives is not a folder".into()));
            }
            let b = p.strip_prefix('/').unwrap_or(p).as_bytes();
            if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'/' || b[2] == b'\\') {
                let drive = format!("{}:\\", (b[0] as char).to_ascii_uppercase());
                let rest = if b.len() > 3 { &p[p.len() - (b.len() - 3)..] } else { "" };
                return Ok(self.join(&drive, &self.parts(rest)).into());
            }
            if p.starts_with("//") || p.starts_with("\\\\") {
                let seg = self.parts(p);
                if seg.len() < 2 {
                    return Err(missing());
                }
                return Ok(format!("\\\\{}", seg.join("\\")).into());
            }
            if p.starts_with('/') {
                return Err(missing());
            }
            return Ok(self.join(&self.home, &self.parts(p)).into());
        }
        if p.starts_with('/') {
            return Ok(norm(false, p).into());
        }
        Ok(self.join(&self.home, &self.parts(p)).into())
    }

    /// OS path -> page path (`None` for an empty or relative path)
    pub fn to_page(&self, o: &Path) -> Option<String> {
        let o = o.to_string_lossy();
        if o.is_empty() {
            return None;
        }
        let o = norm(self.windows, &o);
        if !is_abs(self.windows, &o) {
            return None;
        }
        if self.map_app_support {
            if let Some(rel) = self.rel(&self.app_data, &o) {
                let parts = self.parts(&rel).join("/");
                return Some(if parts.is_empty() { format!("~/{APP_SUPPORT}") } else { format!("~/{APP_SUPPORT}/{parts}") });
            }
        }
        if let Some(rel) = self.rel(&self.home, &o) {
            let parts = self.parts(&rel).join("/");
            return Some(if parts.is_empty() { "~".into() } else { format!("~/{parts}") });
        }
        if self.windows {
            if o.starts_with("\\\\") {
                return Some(format!("//{}", self.parts(&o).join("/")));
            }
            let b = o.as_bytes();
            if b.len() >= 2 && b[1] == b':' {
                let rest = self.parts(&o[2..]).join("/");
                let d = (b[0] as char).to_ascii_uppercase();
                return Some(if rest.is_empty() { format!("/{d}:") } else { format!("/{d}:/{rest}") });
            }
        }
        Some(o)
    }

    /// `o` relative to `base` when inside it (or equal: `Some("")`)
    fn rel(&self, base: &str, o: &str) -> Option<String> {
        let (b, p) = if self.windows { (base.to_lowercase(), o.to_lowercase()) } else { (base.to_string(), o.to_string()) };
        if p == b {
            return Some(String::new());
        }
        let bs = if b.ends_with(self.sep()) { b.clone() } else { format!("{b}{}", self.sep()) };
        // lower-casing keeps byte lengths for ASCII; fall back to char counts otherwise
        if p.starts_with(&bs) {
            let n = bs.chars().count();
            return Some(o.chars().skip(n).collect());
        }
        None
    }
}

fn is_abs(windows: bool, s: &str) -> bool {
    if windows {
        let b = s.as_bytes();
        s.starts_with("\\\\") || (b.len() >= 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
    } else {
        s.starts_with('/')
    }
}

/// Lexical normalisation (`path.normalize`): one separator, no `.`, `..` folded.
fn norm(windows: bool, s: &str) -> String {
    let sep = if windows { '\\' } else { '/' };
    let (prefix, rest) = if windows {
        if let Some(r) = s.strip_prefix("\\\\").or_else(|| s.strip_prefix("//")) {
            ("\\\\".to_string(), r)
        } else if s.len() >= 2 && s.as_bytes()[1] == b':' {
            let abs = s.len() > 2 && matches!(s.as_bytes()[2], b'\\' | b'/');
            (format!("{}{}", &s[..2], if abs { "\\" } else { "" }), &s[2..])
        } else if s.starts_with('\\') || s.starts_with('/') {
            ("\\".to_string(), s)
        } else {
            (String::new(), s)
        }
    } else if s.starts_with('/') {
        ("/".to_string(), s)
    } else {
        (String::new(), s)
    };
    let mut out: Vec<&str> = Vec::new();
    for part in rest.split(|c| c == '/' || (windows && c == '\\')) {
        match part {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|l| *l != "..") {
                    out.pop();
                } else if prefix.is_empty() {
                    out.push("..");
                }
            }
            p => out.push(p),
        }
    }
    let body = out.join(&sep.to_string());
    if prefix.is_empty() && body.is_empty() {
        ".".into()
    } else {
        format!("{prefix}{body}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac() {
        let m = PathMapper::new(Os::MacOs, "/Users/demo", "/Users/demo/Library/Application Support", false);
        assert_eq!(m.to_os("~/Library/Application Support/PDF Editor").unwrap(), Path::new("/Users/demo/Library/Application Support/PDF Editor"));
        assert_eq!(m.to_os("~/Documents/a.pdf").unwrap(), Path::new("/Users/demo/Documents/a.pdf"));
        assert_eq!(m.to_os("/Volumes/USB/../USB/b.pdf").unwrap(), Path::new("/Volumes/USB/b.pdf"));
        assert_eq!(m.to_os("Desktop").unwrap(), Path::new("/Users/demo/Desktop"));
        assert_eq!(m.to_page(Path::new("/Users/demo/Documents/a.pdf")).unwrap(), "~/Documents/a.pdf");
        assert_eq!(m.to_page(Path::new("/Users/demo")).unwrap(), "~");
        assert_eq!(m.to_page(Path::new("/Users/demox/a")).unwrap(), "/Users/demox/a");
        assert_eq!(m.to_page(Path::new("/tmp/x.pdf")).unwrap(), "/tmp/x.pdf");
        // a backslash is part of a Mac file name
        assert_eq!(m.to_os("~/a\\b.pdf").unwrap(), Path::new("/Users/demo/a\\b.pdf"));
    }

    #[test]
    fn windows() {
        let m = PathMapper::new(Os::Windows, r"C:\Users\Demo", r"C:\Users\Demo\AppData\Roaming", false);
        assert_eq!(m.to_os("~/Library/Application Support/PDF Editor").unwrap(), PathBuf::from(r"C:\Users\Demo\AppData\Roaming\PDF Editor"));
        assert_eq!(m.to_os("~/Documents/a.pdf").unwrap(), PathBuf::from(r"C:\Users\Demo\Documents\a.pdf"));
        assert_eq!(m.to_os("/d:/work/x.pdf").unwrap(), PathBuf::from(r"D:\work\x.pdf"));
        assert_eq!(m.to_os("//srv/share/x.pdf").unwrap(), PathBuf::from(r"\\srv\share\x.pdf"));
        assert!(m.to_os("/nope").is_err());
        assert_eq!(m.to_page(Path::new(r"C:\Users\Demo\AppData\Roaming\PDF Editor\docs")).unwrap(), "~/Library/Application Support/PDF Editor/docs");
        assert_eq!(m.to_page(Path::new(r"c:\users\demo\Desktop\a.pdf")).unwrap(), "~/Desktop/a.pdf");
        assert_eq!(m.to_page(Path::new(r"D:\work\x.pdf")).unwrap(), "/D:/work/x.pdf");
        assert_eq!(m.to_page(Path::new(r"\\srv\share\x.pdf")).unwrap(), "//srv/share/x.pdf");
    }

    #[test]
    fn override_is_literal() {
        let m = PathMapper::new(Os::Windows, r"C:\t\home", r"C:\t\home", true);
        assert_eq!(m.to_os("~/Library/Application Support/PDF Editor").unwrap(), PathBuf::from(r"C:\t\home\Library\Application Support\PDF Editor"));
        let l = PathMapper::new(Os::Linux, "/tmp/h", "/tmp/h", true);
        assert_eq!(l.to_os("~/Library/Application Support/PDF Editor/docs/a.pdf").unwrap(), Path::new("/tmp/h/Library/Application Support/PDF Editor/docs/a.pdf"));
        assert_eq!(l.to_page(Path::new("/tmp/h/Library/Application Support/PDF Editor")).unwrap(), "~/Library/Application Support/PDF Editor");
    }
}
