//! Fonts: the UI font (IBM Plex Sans KR, merged from the app's web subsets by `examples/fontpack.rs` and
//! embedded by the .slint import), and the stamp fonts sw-pdf rasterizes text and date stamps with.

use std::path::Path;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/stamp_fonts.rs"));
}

/// The UI font's bytes, also given to sw-render for PDFs whose Korean fonts are not embedded.
pub const UI_FONT: &[u8] = include_bytes!("../fonts/IBMPlexSansKR-Regular.ttf");

/// The stamp fonts (`fonts.css` and its WOFF2 subsets for the three looks), written once into
/// `<cache>/stamp-fonts-<n>/` and opened with sw-pdf's FontSet (which decodes a subset when a character needs it).
pub fn stamp_fonts(cache_dir: &Path) -> Result<sw_pdf::stamp::FontSet, String> {
    let dir = cache_dir.join(format!("stamp-fonts-{}", embedded::FILES.len()));
    let css = dir.join("fonts.css");
    if !css.exists() {
        std::fs::create_dir_all(dir.join("files")).map_err(|e| e.to_string())?;
        for (rel, bytes) in embedded::FILES {
            std::fs::write(dir.join(rel), bytes).map_err(|e| e.to_string())?;
        }
        std::fs::write(&css, embedded::CSS).map_err(|e| e.to_string())?;
    }
    sw_pdf::stamp::FontSet::from_dir(&dir).map_err(|e| e.to_string())
}

/// Hands the bundled Korean font to the renderer (used before the system's fonts).
pub fn register_render_fallback() {
    sw_render::set_cjk_font(sw_render::CjkStyle::Sans, std::sync::Arc::new(UI_FONT), 0);
}
