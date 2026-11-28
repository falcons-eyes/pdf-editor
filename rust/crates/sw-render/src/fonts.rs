//! Fonts and CMaps that a PDF uses but does not carry.
//!
//! * The standard 14 fonts come from hayro's `embed-fonts` feature (the Foxit CFF fonts, BSD-3, about 240 KB;
//!   the same substitutes pdf.js ships as `standard-fonts.json` in the current app).
//! * The predefined CMaps (`KSC-EUC-H`, `KSCms-UHC-H`, `UniKS-UCS2-H`, `Adobe-Korea1-UCS2`, ... all 61 of them)
//!   come from hayro's `embed-cmaps` feature (Adobe's CMap resources, BSD-3, about 256 KB brotli). They are the
//!   same files as the pdf.js `cmaps-ko.json` bundle, plus the Japanese and Chinese ones.
//! * A CJK font that is not embedded (a Korean form made with `HYGoThic-Medium` + `UniKS-UCS2-H`, for example)
//!   needs a real font with Hangul. hayro maps the CIDs to Unicode through the UCS2 CMap and then looks the
//!   characters up in whatever font we hand it. pdf.js in Electron does the same with the system's Korean font
//!   (Chromium falls back to Apple SD Gothic Neo on macOS, Malgun Gothic on Windows, Noto CJK on Android),
//!   so we use the operating system's font too and bundle nothing (one face of it, read once per process). The app can register its own font with
//!   [`set_cjk_font`] (for example a bundled OFL font), which is used before the system ones.

use hayro::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery};
use hayro::hayro_interpret::hayro_cmap::CidFamily;
use hayro::hayro_interpret::{InterpreterSettings, RenderContent};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

/// Which kind of CJK font a query wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CjkStyle {
    /// Gothic / Dotum / sans-serif.
    Sans,
    /// Myeongjo / Batang / serif.
    Serif,
}

#[derive(Clone)]
struct Slot {
    data: FontData,
    index: u32,
}

#[derive(Default)]
struct Registry {
    user_sans: Option<Slot>,
    user_serif: Option<Slot>,
    // system fonts, looked up once: None = not looked up yet, Some(None) = not found
    sys: [Option<Option<Slot>>; 4], // sans, serif, sans bold, serif bold
}

fn registry() -> &'static Mutex<Registry> {
    static R: OnceLock<Mutex<Registry>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Registry::default()))
}

/// Register a font (TTF, OTF or a collection with `index`) to use for CJK text whose font is not embedded.
/// It takes precedence over the operating system's fonts. Pass the bytes of a font with Hangul.
pub fn set_cjk_font(style: CjkStyle, data: Arc<dyn AsRef<[u8]> + Send + Sync>, index: u32) {
    let mut r = registry().lock().unwrap_or_else(|e| e.into_inner());
    let slot = Some(Slot { data, index });
    match style {
        CjkStyle::Sans => r.user_sans = slot,
        CjkStyle::Serif => r.user_serif = slot,
    }
}

/// Where the operating system keeps a Korean font: (path, collection index), in order of preference.
fn system_candidates(style: CjkStyle, bold: bool) -> &'static [(&'static str, u32)] {
    #[cfg(target_os = "macos")]
    {
        match (style, bold) {
            (CjkStyle::Sans, false) => &[("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0), ("/System/Library/Fonts/Supplemental/AppleGothic.ttf", 0)],
            (CjkStyle::Sans, true) => &[("/System/Library/Fonts/AppleSDGothicNeo.ttc", 6), ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0)],
            (CjkStyle::Serif, _) => &[("/System/Library/Fonts/Supplemental/AppleMyungjo.ttf", 0), ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0)],
        }
    }
    #[cfg(target_os = "windows")]
    {
        match (style, bold) {
            (CjkStyle::Sans, false) => &[("C:\\Windows\\Fonts\\malgun.ttf", 0), ("C:\\Windows\\Fonts\\gulim.ttc", 0)],
            (CjkStyle::Sans, true) => &[("C:\\Windows\\Fonts\\malgunbd.ttf", 0), ("C:\\Windows\\Fonts\\malgun.ttf", 0)],
            (CjkStyle::Serif, _) => &[("C:\\Windows\\Fonts\\batang.ttc", 0), ("C:\\Windows\\Fonts\\malgun.ttf", 0)],
        }
    }
    #[cfg(target_os = "android")]
    {
        // NotoSansCJK-Regular.ttc: 0 JP, 1 KR, 2 SC, 3 TC, 4 HK (Android's fonts.xml uses index 1 for "ko")
        match style {
            CjkStyle::Sans => &[("/system/fonts/NotoSansCJK-Regular.ttc", 1), ("/system/fonts/NotoSansKR-Regular.otf", 0)],
            CjkStyle::Serif => &[("/system/fonts/NotoSerifCJK-Regular.ttc", 1), ("/system/fonts/NotoSansCJK-Regular.ttc", 1)],
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "android")))]
    {
        let _ = bold;
        match style {
            CjkStyle::Sans => &[("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 1), ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 1), ("/usr/share/fonts/truetype/nanum/NanumGothic.ttf", 0)],
            CjkStyle::Serif => &[("/usr/share/fonts/opentype/noto/NotoSerifCJK-Regular.ttc", 1), ("/usr/share/fonts/truetype/nanum/NanumMyeongjo.ttf", 0), ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 1)],
        }
    }
}

/// Tables a renderer never needs (bitmaps, layout, Apple-specific metadata). Dropping them keeps the font we
/// hand to hayro small; hayro hashes the whole font data on every render, so a 55 MB collection would cost
/// ~40 ms per page, a 3 MB extracted face ~2 ms.
const DROP_TABLES: &[&[u8; 4]] = &[
    b"bdat", b"bloc", b"EBDT", b"EBLC", b"EBSC", b"CBDT", b"CBLC", b"sbix", b"SVG ", b"hdmx", b"VDMX", b"LTSH", b"PCLT",
    b"GSUB", b"GPOS", b"GDEF", b"BASE", b"JSTF", b"MATH", b"morx", b"mort", b"kerx", b"kern", b"feat", b"just", b"lcar",
    b"opbd", b"prop", b"trak", b"bsln", b"ltag", b"meta", b"DSIG", b"CVTM", b"TPNM", b"STAT", b"Zapf",
];

fn be16(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?))
}
fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Read face `index` of a font file (TTF, OTF or TTC) into a standalone font with only the tables a
/// renderer uses, reading just those tables from disk.
fn extract_face(path: &Path, index: u32) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let mut read_at = |off: u64, len: usize| -> Option<Vec<u8>> {
        let mut buf = vec![0; len];
        f.seek(SeekFrom::Start(off)).ok()?;
        f.read_exact(&mut buf).ok()?;
        Some(buf)
    };
    let head = read_at(0, 12)?;
    let face_off = if &head[..4] == b"ttcf" {
        let n = be32(&head, 8)?;
        if index >= n {
            return None;
        }
        be32(&read_at(12 + 4 * index as u64, 4)?, 0)? as u64
    } else {
        0
    };
    let dir = read_at(face_off, 12)?;
    let num = be16(&dir, 4)? as usize;
    let recs = read_at(face_off + 12, 16 * num)?;
    let mut tables = Vec::new();
    for i in 0..num {
        let r = &recs[16 * i..16 * i + 16];
        let tag: [u8; 4] = r[..4].try_into().ok()?;
        if DROP_TABLES.iter().any(|t| **t == tag) {
            continue;
        }
        let (sum, off, len) = (be32(r, 4)?, be32(r, 8)? as u64, be32(r, 12)? as usize);
        tables.push((tag, sum, read_at(off, len)?));
    }
    tables.sort_by_key(|t| t.0);
    let n = tables.len() as u16;
    let entry_selector = 15 - n.max(1).leading_zeros() as u16; // floor(log2(n))
    let search_range = 16u16 << entry_selector;
    let mut out = Vec::new();
    out.extend_from_slice(&dir[..4]); // sfnt version
    for v in [n, search_range, entry_selector, n * 16 - search_range] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut off = 12 + 16 * tables.len();
    for (tag, sum, data) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&sum.to_be_bytes());
        out.extend_from_slice(&(off as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        off += (data.len() + 3) & !3;
    }
    for (_, _, data) in &tables {
        out.extend_from_slice(data);
        out.resize((out.len() + 3) & !3, 0);
    }
    Some(out)
}

fn load_system(path: &str, index: u32) -> Option<FontData> {
    let data = extract_face(Path::new(path), index)?;
    Some(Arc::new(data))
}

fn cjk_font(style: CjkStyle, bold: bool) -> Option<(FontData, u32)> {
    let mut r = registry().lock().unwrap_or_else(|e| e.into_inner());
    let user = match style {
        CjkStyle::Sans => r.user_sans.clone(),
        CjkStyle::Serif => r.user_serif.clone().or_else(|| r.user_sans.clone()),
    };
    if let Some(s) = user {
        return Some((s.data, s.index));
    }
    let k = match (style, bold) {
        (CjkStyle::Sans, false) => 0,
        (CjkStyle::Serif, false) => 1,
        (CjkStyle::Sans, true) => 2,
        (CjkStyle::Serif, true) => 3,
    };
    if r.sys[k].is_none() {
        let found = system_candidates(style, bold)
            .iter()
            .find_map(|(path, index)| load_system(path, *index).map(|data| Slot { data, index: 0 }));
        r.sys[k] = Some(found);
    }
    r.sys[k].clone().flatten().map(|s| (s.data, s.index))
}

/// Is there a font for CJK text a PDF does not embed (registered with [`set_cjk_font`] or found on the system)?
pub fn cjk_font_available(style: CjkStyle) -> bool {
    cjk_font(style, false).is_some()
}

/// Font names that are Korean (or CJK) fonts even without a CID system info.
const CJK_NAMES: &[&str] = &[
    "gulim", "dotum", "batang", "gungsuh", "malgun", "hygothic", "hygraphic", "hyheadline", "hymyeongjo", "hysmyeongjo",
    "hypmokgak", "hyshortsamul", "hygungso", "hcr", "hamchorom", "hancom", "haansoft", "nanum", "myeongjo", "myungjo",
    "applesdgothic", "applegothic", "applemyungjo", "notosanscjk", "notoserifcjk", "notosanskr", "notoserifkr",
    "sourcehan", "spoqa", "pretendard", "kopub", "yoon", "sandoll", "msgothic", "msmincho", "mspgothic", "mincho",
    "simsun", "simhei", "mingliu", "pmingliu", "stsong", "stheiti", "kozmin", "kozgo", "heiseimin", "heiseikaku",
    "adobesong", "adobeming", "adobemyungjo", "adobegothic",
];
const SERIF_HINTS: &[&str] = &["myeongjo", "myungjo", "batang", "gungsuh", "mincho", "song", "ming", "serif", "hcrbatang"];

fn squash(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ' ' | '-' | '_' | ',')).flat_map(char::to_lowercase).collect()
}

/// Is this query for a CJK font, and which style?
pub(crate) fn cjk_style_of(q: &FallbackFontQuery) -> Option<CjkStyle> {
    let names: Vec<String> = [&q.post_script_name, &q.font_name, &q.font_family].iter().filter_map(|n| n.as_deref()).map(squash).collect();
    let by_collection = q
        .character_collection
        .as_ref()
        .is_some_and(|cc| matches!(cc.family, CidFamily::AdobeKorea1 | CidFamily::AdobeJapan1 | CidFamily::AdobeGB1 | CidFamily::AdobeCNS1));
    let by_name = names.iter().any(|n| !n.is_ascii() || CJK_NAMES.iter().any(|k| n.contains(k)));
    if !by_collection && !by_name {
        return None;
    }
    let serif = names.iter().any(|n| SERIF_HINTS.iter().any(|k| n.contains(k))) || (q.is_serif && !names.iter().any(|n| n.contains("gothic") || n.contains("dotum") || n.contains("gulim") || n.contains("sans")));
    Some(if serif { CjkStyle::Serif } else { CjkStyle::Sans })
}

fn resolve(query: &FontQuery) -> Option<(FontData, u32)> {
    match query {
        FontQuery::Standard(s) => Some(s.get_font_data()),
        FontQuery::Fallback(f) => {
            if let Some(style) = cjk_style_of(f) {
                if let Some(found) = cjk_font(style, f.is_bold || f.font_weight >= 600) {
                    return Some(found);
                }
            }
            Some(f.pick_standard_font().get_font_data())
        }
    }
}

/// Interpreter settings with our font resolver; `annotations` draws annotation appearances (as the page view does).
pub(crate) fn settings(annotations: bool) -> InterpreterSettings {
    InterpreterSettings {
        font_resolver: Arc::new(resolve),
        render_content: if annotations { RenderContent::all() } else { RenderContent::PAGE },
        ..InterpreterSettings::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_names_are_cjk() {
        let q = |n: &str, serif: bool| FallbackFontQuery { post_script_name: Some(n.into()), is_serif: serif, ..Default::default() };
        assert_eq!(cjk_style_of(&q("HYGoThic-Medium", false)), Some(CjkStyle::Sans));
        assert_eq!(cjk_style_of(&q("HYSMyeongJo-Medium", true)), Some(CjkStyle::Serif));
        assert_eq!(cjk_style_of(&q("Batang", false)), Some(CjkStyle::Serif));
        assert_eq!(cjk_style_of(&q("맑은고딕", false)), Some(CjkStyle::Sans));
        assert_eq!(cjk_style_of(&q("Arial", false)), None);
        assert_eq!(cjk_style_of(&q("TimesNewRoman", true)), None);
    }
}
