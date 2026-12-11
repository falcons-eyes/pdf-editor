//! sw-i18n: Korean and English UI strings for Sealworks (see rust/ARCHITECTURE.md).
//!
//! The strings live in `strings/ko.toml` and `strings/en.toml`, keyed exactly as the `STR` table in
//! `web/pdf-editor.html` (a test checks that every key there is here, in both languages, with the same
//! placeholders). Template syntax: see [`template`] (module docs). Keys ending in `@a` are the phone apps' wording and win
//! over the plain key on Android and iOS; on iOS a key ending in `@i` wins over both.
//!
//! ```
//! use sw_i18n::{t, t_on, Arg, Lang, Platform};
//! assert_eq!(t(Lang::En, "fb.nPdf", &[("n", Arg::from(2))]), "2 PDFs");
//! assert_eq!(t_on(Platform::Windows, Lang::Ko, "os.fmWin", &[]), "파일 탐색기");
//! ```

use std::collections::HashMap;
use std::fmt;
use std::sync::OnceLock;

pub mod template;
mod system;

pub use system::{set_system_locale, system_locale};
pub use template::{final_sound, kbd, ParseError};

/// The two UI languages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Ko,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Ko, Lang::En];

    /// "ko" / "en", as stored in prefs.json (`lang`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ko => "ko",
            Lang::En => "en",
        }
    }
    /// The language named in itself (never translated).
    pub fn endonym(self) -> &'static str {
        match self {
            Lang::Ko => "한국어",
            Lang::En => "English",
        }
    }
    /// A stored code ("ko", "en"); anything else is None.
    pub fn from_code(code: &str) -> Option<Lang> {
        match code {
            "ko" => Some(Lang::Ko),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
    /// Korean for any Korean locale tag ("ko", "ko-KR", "ko_KR.UTF-8"), English otherwise.
    pub fn from_locale(tag: &str) -> Lang {
        if tag.len() >= 2 && tag[..2].eq_ignore_ascii_case("ko") {
            Lang::Ko
        } else {
            Lang::En
        }
    }
    /// The system language: Korean if the system is Korean, otherwise English.
    pub fn system() -> Lang {
        system_locale().map(|t| Lang::from_locale(&t)).unwrap_or(Lang::En)
    }
    /// prefs.json `lang` if it holds a known code, else the system language.
    pub fn from_pref(pref: Option<&str>) -> Lang {
        pref.and_then(Lang::from_code).unwrap_or_else(Lang::system)
    }
    fn idx(self) -> usize {
        match self {
            Lang::Ko => 0,
            Lang::En => 1,
        }
    }
    fn other(self) -> Lang {
        match self {
            Lang::Ko => Lang::En,
            Lang::En => Lang::Ko,
        }
    }
}

/// Which wording to use: Finder and ⌘ on a Mac, 파일 탐색기 and Ctrl on Windows, the Files app, "this device" and touch
/// wording (`@a` keys) on Android and iOS, and iOS's own (`@i` keys, e.g. 공유 for "show in folder") before those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Mac,
    Windows,
    Android,
    Ios,
}

impl Platform {
    /// The platform this binary was built for (other Unix systems get the Mac wording).
    pub const fn current() -> Platform {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "android") {
            Platform::Android
        } else if cfg!(target_os = "ios") {
            Platform::Ios
        } else {
            Platform::Mac
        }
    }
    /// The key suffixes of this platform's overrides, the one that wins first.
    pub fn suffixes(self) -> &'static [&'static str] {
        match self {
            Platform::Android => &["@a"],
            Platform::Ios => &["@i", "@a"],
            _ => &[],
        }
    }
}

/// A template argument. User data (file and document names) goes in as given and is never rewritten.
#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Num(i64),
    Text(String),
}

impl fmt::Display for Arg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Arg::Num(n) => write!(f, "{n}"),
            Arg::Text(s) => f.write_str(s),
        }
    }
}

macro_rules! arg_from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Arg {
            fn from(n: $t) -> Arg { Arg::Num(n as i64) }
        }
    )*};
}
arg_from_int!(i8, i16, i32, i64, u8, u16, u32, u64, usize, isize);

impl From<&str> for Arg {
    fn from(s: &str) -> Arg {
        Arg::Text(s.to_string())
    }
}
impl From<String> for Arg {
    fn from(s: String) -> Arg {
        Arg::Text(s)
    }
}
impl From<&String> for Arg {
    fn from(s: &String) -> Arg {
        Arg::Text(s.clone())
    }
}

/// `args![n = 3, name = "계약서.pdf"]` builds the argument list for [`t`].
#[macro_export]
macro_rules! args {
    ($($k:ident = $v:expr),* $(,)?) => { [$((stringify!($k), $crate::Arg::from($v))),*] };
}

static KO_SRC: &str = include_str!("../strings/ko.toml");
static EN_SRC: &str = include_str!("../strings/en.toml");

type Table = HashMap<String, String>;

fn tables() -> &'static [Table; 2] {
    static T: OnceLock<[Table; 2]> = OnceLock::new();
    T.get_or_init(|| {
        let load = |name: &str, src: &str| -> Table {
            toml::from_str(src).unwrap_or_else(|e| panic!("sw-i18n: strings/{name}.toml does not parse: {e}"))
        };
        [load("ko", KO_SRC), load("en", EN_SRC)]
    })
}

/// The raw template for exactly this key in this language (no platform override, no fallback).
pub fn raw(lang: Lang, key: &str) -> Option<&'static str> {
    tables()[lang.idx()].get(key).map(String::as_str)
}

/// The template the platform would use: its override (`key@a` on Android; `key@i`, then `key@a` on iOS) if there is
/// one, else the key.
pub fn lookup(platform: Platform, lang: Lang, key: &str) -> Option<&'static str> {
    platform
        .suffixes()
        .iter()
        .find_map(|sfx| raw(lang, &format!("{key}{sfx}")))
        .or_else(|| raw(lang, key))
}

/// Every key of a language, platform overrides included (unsorted).
pub fn keys(lang: Lang) -> impl Iterator<Item = &'static str> {
    tables()[lang.idx()].keys().map(String::as_str)
}

/// Translate for the platform this binary runs on. See [`t_on`].
pub fn t(lang: Lang, key: &str, args: &[(&str, Arg)]) -> String {
    t_on(Platform::current(), lang, key, args)
}

/// Translate with explicit platform wording.
///
/// A missing key is a bug: debug builds panic with the key; release builds log it to stderr and fall back to the
/// other language, then to the key itself. A template that doesn't parse is treated the same way.
pub fn t_on(platform: Platform, lang: Lang, key: &str, args: &[(&str, Arg)]) -> String {
    let tpl = match lookup(platform, lang, key) {
        Some(s) => s,
        None => {
            missing(lang, key);
            match lookup(platform, lang.other(), key) {
                Some(s) => s,
                None => return key.to_string(),
            }
        }
    };
    format_on(platform, lang, tpl, args).unwrap_or_else(|e| {
        loud(format_args!("sw-i18n: template {key} ({}) does not parse: {e}", lang.code()));
        key.to_string()
    })
}

/// Like [`t_on`] but None for a missing key, without complaint (for optional wording).
pub fn try_t(platform: Platform, lang: Lang, key: &str, args: &[(&str, Arg)]) -> Option<String> {
    lookup(platform, lang, key).and_then(|tpl| format_on(platform, lang, tpl, args).ok())
}

/// Render any template string (used by `t_on`; handy for templates kept outside the tables).
pub fn format_on(platform: Platform, lang: Lang, tpl: &str, args: &[(&str, Arg)]) -> Result<String, ParseError> {
    let tpl = kbd(platform, tpl);
    let nodes = template::parse(&tpl)?;
    let word = |k: &str| lookup(platform, lang, k).unwrap_or(k).to_string();
    let mut cx = template::Ctx { lang, platform, args, last: String::new(), word: &word };
    let mut out = String::with_capacity(tpl.len() + 16);
    template::render(&nodes, &mut cx, &mut out);
    Ok(out)
}

/// Argument names a template reads (simple placeholders and plural/select variables), without the reserved ones
/// ({fm}, {pc}, {app}, the Korean particles). Sorted, no duplicates.
pub fn arg_names(tpl: &str) -> Result<Vec<String>, ParseError> {
    let nodes = template::parse(tpl)?;
    let mut v = Vec::new();
    template::names(&nodes, &mut v);
    let mut v: Vec<String> = v
        .into_iter()
        .filter(|n| *n != "fm" && *n != "pc" && *n != "app" && !template::PARTICLES.iter().any(|(p, _, _)| p == n))
        .map(str::to_string)
        .collect();
    v.sort();
    v.dedup();
    Ok(v)
}

/// A piece of a rendered string: `**bold**` marks become bold spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span<'a> {
    pub text: &'a str,
    pub bold: bool,
}

/// Split a rendered string on `**bold**` (same rule as the web app's `rich()`); empty pieces are dropped.
pub fn rich(s: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(a) = rest.find("**") {
        let after = &rest[a + 2..];
        // `.+?` : the bold part needs at least one character
        let Some(c1) = after.chars().next().map(char::len_utf8) else { break };
        let Some(b) = after[c1..].find("**").map(|b| b + c1) else { break };
        if a > 0 {
            out.push(Span { text: &rest[..a], bold: false });
        }
        out.push(Span { text: &after[..b], bold: true });
        rest = &after[b + 2..];
    }
    if !rest.is_empty() {
        out.push(Span { text: rest, bold: false });
    }
    out
}

fn missing(lang: Lang, key: &str) {
    loud(format_args!("sw-i18n: missing key {key} ({})", lang.code()));
}

#[track_caller]
fn loud(msg: fmt::Arguments<'_>) {
    if cfg!(debug_assertions) {
        panic!("{msg}");
    } else {
        eprintln!("{msg}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plurals_and_args() {
        let en = |k: &str, a: &[(&str, Arg)]| t_on(Platform::Mac, Lang::En, k, a);
        let ko = |k: &str, a: &[(&str, Arg)]| t_on(Platform::Mac, Lang::Ko, k, a);
        assert_eq!(en("fb.nPdf", &args![n = 1]), "1 PDF");
        assert_eq!(en("fb.nPdf", &args![n = 3]), "3 PDFs");
        assert_eq!(en("title.home", &args![n = 1, m = 2]), "1 document · 2 signatures & stamps");
        assert_eq!(en("status.items", &args![n = 2, p = 1]), "2 items on 1 page");
        assert!(en("pages.deleted", &args![n = 4]).starts_with("Removed page 4"));
        assert!(en("pages.deleted", &args![n = 4, k = 1]).contains("4"));
        assert!(ko("pages.deleted", &args![n = 4, k = 2]).contains("2"));
        assert!(!ko("img.added", &args![n = 1]).contains('1'));
        assert!(ko("img.added", &args![n = 5]).contains('5'));
        assert_eq!(ko("lib.count", &args![n = 7]), "7개");
    }

    #[test]
    fn platform_words_and_particles() {
        let f = |p: Platform, tpl: &str, a: &[(&str, Arg)]| format_on(p, Lang::Ko, tpl, a).unwrap();
        assert_eq!(f(Platform::Mac, "{fm}{에서}", &[]), "Finder{에서}");
        assert_eq!(f(Platform::Windows, "{fm}{으로}", &[]), "파일 탐색기로");
        assert_eq!(f(Platform::Android, "{pc}{을}", &[]), "기기를");
        assert_eq!(f(Platform::Mac, "{name}{을}", &args![name = "계약서"]), "계약서를");
        assert_eq!(f(Platform::Mac, "{name}{을}", &args![name = "도장"]), "도장을");
        assert_eq!(f(Platform::Mac, "{name}{으로}", &args![name = "서울"]), "서울로");
        assert_eq!(f(Platform::Mac, "{name}{으로}", &args![name = "집"]), "집으로");
        assert_eq!(f(Platform::Mac, "{n}{이}", &args![n = 3]), "3이");
        assert_eq!(f(Platform::Mac, "{이름} 칸", &[]), "{이름} 칸");
        assert_eq!(f(Platform::Windows, "⇧⌘S 또는 ⌘Z, ⌫", &[]), "Ctrl+Shift+S 또는 Ctrl+Z, Delete");
        // user data is never rewritten
        assert_eq!(f(Platform::Windows, "{name}", &args![name = "⌘.pdf"]), "⌘.pdf");
    }

    #[test]
    fn app_name() {
        // {app} is Sealworks unless the shell passes its own name (the GitHub DMG's native Mac app)
        assert_eq!(t_on(Platform::Mac, Lang::En, "dflt.ask", &[]), "Open PDFs in Sealworks from now on?");
        assert_eq!(t_on(Platform::Mac, Lang::Ko, "dflt.ask", &[]), "다음부터 PDF를 열면 Sealworks로 바로 열리게 할까요?");
        assert_eq!(t_on(Platform::Mac, Lang::En, "dflt.mac.btn", &args![app = "Sealworks Native"]), "Make Sealworks Native the default PDF app");
        assert_eq!(t_on(Platform::Mac, Lang::Ko, "dflt.mac.btn", &args![app = "Sealworks Native"]), "Sealworks Native를 기본 PDF 앱으로");
        assert!(arg_names("{app}{을} {name}").unwrap() == vec!["name".to_string()]);
    }

    #[test]
    fn android_overrides() {
        let mac = t_on(Platform::Mac, Lang::En, "verify.drop", &[]);
        let and = t_on(Platform::Android, Lang::En, "verify.drop", &[]);
        assert_ne!(mac, and);
        assert_eq!(and, raw(Lang::En, "verify.drop@a").unwrap());
        // keys with no override fall through
        assert_eq!(t_on(Platform::Android, Lang::En, "lib.name", &[]), "Library");
    }

    #[test]
    fn ios_overrides() {
        // iOS shares the phone wording, the Files app and "device" with Android
        assert_eq!(t_on(Platform::Ios, Lang::En, "verify.drop", &[]), raw(Lang::En, "verify.drop@a").unwrap());
        assert_eq!(t_on(Platform::Ios, Lang::Ko, "home.col.file", &[]), "저장한 파일 (파일 앱)");
        assert_eq!(format_on(Platform::Ios, Lang::Ko, "{pc}{을}", &[]).unwrap(), "기기를");
        // and its own words win: "show in folder" is the share sheet there
        assert_eq!(t_on(Platform::Ios, Lang::Ko, "showIn", &[]), "공유");
        assert_eq!(t_on(Platform::Android, Lang::Ko, "showIn", &[]), "파일 앱에서 보기");
        assert_eq!(t_on(Platform::Mac, Lang::En, "showIn", &[]), "Show in Finder");
    }

    #[test]
    fn locale_tags() {
        assert_eq!(Lang::from_locale("ko-KR"), Lang::Ko);
        assert_eq!(Lang::from_locale("KO_kr.UTF-8"), Lang::Ko);
        assert_eq!(Lang::from_locale("en-US"), Lang::En);
        assert_eq!(Lang::from_locale("ja-JP"), Lang::En);
        assert_eq!(Lang::from_locale(""), Lang::En);
        assert_eq!(Lang::from_pref(Some("ko")), Lang::Ko);
        set_system_locale(Some("ko-KR"));
        assert_eq!(Lang::system(), Lang::Ko);
        assert_eq!(Lang::from_pref(Some("zz")), Lang::Ko);
        set_system_locale(Some("fr-FR"));
        assert_eq!(Lang::system(), Lang::En);
        set_system_locale(None);
        let _ = Lang::system(); // the real system call must not crash
    }

    #[test]
    fn rich_spans() {
        let r = rich("**권한** 다른 앱");
        assert_eq!(r, vec![Span { text: "권한", bold: true }, Span { text: " 다른 앱", bold: false }]);
        assert_eq!(rich("plain"), vec![Span { text: "plain", bold: false }]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "missing key")]
    fn missing_key_is_loud() {
        let _ = t(Lang::En, "no.such.key", &[]);
    }

    #[test]
    fn template_errors() {
        assert!(template::parse("{n, plural, one {a}}").is_err()); // no other
        assert!(template::parse("{n").is_err());
        assert!(template::parse("a } b").is_err());
        assert!(template::parse("{n, plural, one {a} other {b}}").is_ok());
        assert_eq!(arg_names("{fm} {name}{을} {n, plural, one {x} other {{n} {k}}}").unwrap(), ["k", "n", "name"]);
    }
}
