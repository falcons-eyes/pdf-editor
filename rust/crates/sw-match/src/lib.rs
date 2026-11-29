//! sw-match: paper round trips (see docs/superpowers/specs/2026-11-29-paper-roundtrip-design.md).
//!
//! A fingerprint of every exported or sealed document (hashes inside the seal, an encrypted record on the
//! device), matching a returned scan or photo back to the page it came from, deciding what changed with the
//! recognizer's own probabilities, separating added ink, a restored copy, and account-number checks.

pub mod account;
pub mod align;
pub mod diff;
pub mod ink;
pub mod pair;
pub mod print;
pub mod quality;
pub mod records;
pub mod restore;
pub mod roundtrip;
pub mod sent;
pub mod validate;
pub mod xmp;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("OCR: {0}")]
    Ocr(#[from] sw_ocr::Error),
    #[error("PDF: {0}")]
    Pdf(String),
    #[error("store: {0}")]
    Store(String),
    /// A fingerprint record or embedded print does not verify.
    #[error("tampered: {0}")]
    Tampered(String),
    /// A restored copy was not made (something changed or needs a look).
    #[error("refused: {0}")]
    Refused(String),
}

pub type Result<T> = std::result::Result<T, Error>;
