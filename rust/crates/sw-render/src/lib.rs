//! sw-render: rasterize PDF pages, thumbnails, text runs with positions, the hidden text check,
//! the forms fingerprint and page pictures for cover burn-in / the text-free copy. See rust/ARCHITECTURE.md.
//!
//! Everything here is pure Rust on top of `hayro` (rendering) and `hayro-interpret` (a custom device sees the
//! glyphs). No network, no files except a system CJK font when a PDF uses a Korean font it does not embed
//! (see [`fonts`]).
//!
//! Coordinates:
//! * "PDF user space": points, y up, as written in the content stream (what pdf.js calls `page.view` space).
//! * "view space": points at scale 1 as the page is displayed, origin top-left, y down, after `/Rotate` and the
//!   crop box. This is the space of the app's placed items (`S.overlays` x, y, w, h) and of pdf.js
//!   `getViewport({ scale: 1 })`.

pub mod fonts;
mod device;
mod fingerprint;
mod hidden;
mod images;
// shared with sw-pdf (one copy of the banded JPEG encoder)
#[path = "../../sw-pdf/src/jpeg.rs"]
mod jpeg;
mod picture;
mod raster;

pub use fingerprint::{prints_match, PageFingerprint};
pub use fonts::{set_cjk_font, CjkStyle};
pub use images::PageImage;
pub use hidden::{HiddenFinding, HiddenKind, HiddenReport, Severity, HID_MAX_PAGES};
pub use picture::{encode_jpeg, picture_scale, picture_threads, CoverBox, JPEG_PAGES_AT_ONCE, CoverColor, PICTURE_DPI, MAX_CANVAS_PX};
pub use raster::{doc_key, CacheKey, PageCache, RenderSession};
pub use device::TextRun;

use hayro::hayro_syntax::{LoadPdfError, Pdf};
use image::RgbaImage;
use std::sync::Arc;

/// Errors from this crate.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The bytes are not a PDF we can read.
    #[error("not a readable PDF")]
    Invalid,
    /// The PDF is encrypted with a user password.
    #[error("the PDF needs a password")]
    Password,
    /// A page index past the end.
    #[error("page {page} is out of range (the document has {count} pages)")]
    PageOutOfRange { page: usize, count: usize },
    /// The requested image would be too large.
    #[error("image too large ({w} x {h} px)")]
    TooLarge { w: u64, h: u64 },
    /// Image encoding failed.
    #[error("image encoding: {0}")]
    Image(String),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// An opened PDF for rendering and reading text. Cheap to keep around; parse once, render many pages.
/// `Send + Sync`, so it can live on a render thread.
pub struct RenderDoc {
    pdf: Pdf,
}

impl RenderDoc {
    /// Open a PDF from its bytes (owner-password-only encryption is handled; a user password is not).
    pub fn open(bytes: impl Into<Vec<u8>>) -> Result<Self> {
        Self::open_shared(Arc::new(bytes.into()))
    }

    /// Open from shared bytes without copying them.
    pub fn open_shared(bytes: Arc<Vec<u8>>) -> Result<Self> {
        match Pdf::new(bytes) {
            Ok(pdf) => Ok(Self { pdf }),
            Err(LoadPdfError::Decryption(_)) => Err(Error::Password),
            Err(LoadPdfError::Invalid) => Err(Error::Invalid),
        }
    }

    /// Number of pages.
    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    pub(crate) fn page(&self, i: usize) -> Result<&hayro::hayro_syntax::page::Page<'_>> {
        let pages = self.pdf.pages();
        pages.get(i).ok_or(Error::PageOutOfRange { page: i, count: pages.len() })
    }

    /// Page size in points as displayed (after rotation and crop box), like pdf.js `getViewport({ scale: 1 })`.
    pub fn page_size(&self, i: usize) -> Result<(f32, f32)> {
        Ok(self.page(i)?.render_dimensions())
    }

    /// Displayed page sizes of every page.
    pub fn page_sizes(&self) -> Vec<(f32, f32)> {
        self.pdf.pages().iter().map(|p| p.render_dimensions()).collect()
    }

    /// The underlying hayro document (for callers that need more than this crate offers).
    pub fn hayro(&self) -> &Pdf {
        &self.pdf
    }
}

// ---------- the contract API from ARCHITECTURE.md (each call parses the bytes; keep a RenderDoc to reuse) ----------

/// Render page `page` (0-based) at `scale` (1.0 = 72 dpi), white background, annotations drawn.
/// The image is `ceil(w * scale) x ceil(h * scale)` like the app's canvas.
pub fn render_page(doc_bytes: &[u8], page: usize, scale: f32) -> Result<RgbaImage> {
    RenderDoc::open(doc_bytes.to_vec())?.render(page, scale)
}

/// Text runs on page `page` (0-based): text, bbox, size, render mode, colours, alpha.
pub fn text_runs(doc_bytes: &[u8], page: usize) -> Result<Vec<TextRun>> {
    RenderDoc::open(doc_bytes.to_vec())?.text_runs(page)
}

/// The hidden text check (1.3 "숨은 글자 검사") over the first [`HID_MAX_PAGES`] pages.
pub fn hidden_text(doc_bytes: &[u8]) -> Result<Vec<HiddenFinding>> {
    Ok(RenderDoc::open(doc_bytes.to_vec())?.hidden_text().findings)
}

/// The raster images page `page` (0-based) draws, decoded, with their corners in view space.
pub fn page_images(doc_bytes: &[u8], page: usize) -> Result<Vec<PageImage>> {
    RenderDoc::open(doc_bytes.to_vec())?.page_images(page)
}

/// The forms fingerprint (`fp` in forms.json) of a document.
pub fn page_fingerprint(doc_bytes: &[u8]) -> Result<PageFingerprint> {
    Ok(RenderDoc::open(doc_bytes.to_vec())?.fingerprint())
}

#[cfg(test)]
mod send_sync {
    fn is_send_sync<T: Send + Sync>() {}
    #[test]
    fn render_doc_is_send_sync() {
        is_send_sync::<super::RenderDoc>();
        is_send_sync::<super::PageCache>();
    }
}
