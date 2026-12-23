//! sw-ocr: on-device OCR for Sealworks (see `docs/superpowers/specs/2026-11-29-ocr-design.md`).
//!
//! One [`OcrEngine`] trait. Apple platforms use Vision; Windows and Android use PaddleOCR (PP-OCRv5 mobile
//! detector + Korean recognizer) on `tract`. Engines return an [`OcrPage`]; [`OcrPage::to_page_text`] turns
//! it into [`sw_model::PageText`], the same shape the find code uses for a PDF's real text.
//! No network code: model files ship with the app.

pub mod field;
pub mod live;
pub mod look;
pub mod numbers;
pub mod paper;
mod page_text;
pub mod pipeline;
pub mod presets;
pub mod progress;
pub mod rectify;
pub mod split;
#[cfg(feature = "paddle")]
pub mod paddle;
pub mod types;
#[cfg(all(target_vendor = "apple", feature = "vision"))]
pub mod vision;

pub use field::{FieldRead, FieldRequest};
pub use types::{CharBox, OcrLine, OcrPage, OcrRequest, Quad};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The engine cannot run here (no Korean support, models missing, an OS call failed). Never read as
    /// "nothing to cover": callers show these pages as unread.
    #[error("OCR engine unavailable: {0}")]
    EngineUnavailable(String),
    /// A model file is missing or its SHA-256 is not the pinned one.
    #[error("OCR model file does not match: {0}")]
    ModelMismatch(String),
    #[error("cancelled")]
    Cancelled,
    #[error("image: {0}")]
    Image(String),
}

pub type Result<T> = std::result::Result<T, Error>;

pub trait OcrEngine: Send + Sync {
    /// Free read of an image, or of `req.roi` in it. Quads come back in the image's pixels.
    fn read(&self, req: &OcrRequest) -> Result<OcrPage>;
    /// Constrained read of one crop (an expected character set and pattern).
    fn read_field(&self, req: &FieldRequest) -> Result<FieldRead>;
    fn name(&self) -> &'static str;
}
