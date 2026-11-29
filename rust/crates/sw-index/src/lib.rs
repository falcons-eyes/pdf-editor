//! sw-index: Library search over PDF text and OCR text. Personal numbers (registration, account, card,
//! passport) are never stored as text: only as `HMAC-SHA256(index_key, digits)`, so a search for the whole
//! number finds it and nothing else does.

pub mod fields;
pub mod keys;
pub mod pii;
pub mod search;

pub use keys::{hmac_digits, index_key, IndexKey};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("store: {0}")]
    Store(String),
    #[error("key: {0}")]
    Key(String),
}

pub type Result<T> = std::result::Result<T, Error>;
