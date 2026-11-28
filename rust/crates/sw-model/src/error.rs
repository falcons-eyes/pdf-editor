//! The error type shared by the Sealworks crates.

use std::path::PathBuf;

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// a file system operation failed
    #[error("{op} {path}: {source}")]
    Io {
        op: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// a JSON file (or value) is not what was expected
    #[error("{what}: {source}")]
    Json {
        what: String,
        #[source]
        source: serde_json::Error,
    },
    /// a store file exists but can't be read, or doesn't have the expected shape; it is not saved
    /// over for the rest of this session (as the page does with `blocked`)
    #[error("{file} can't be used ({reason}); it is left as it is")]
    Blocked { file: String, reason: String },
    /// the write allowlist refused (the page's EPERM): write only where the person chose
    #[error("not allowed: {0}")]
    NotAllowed(String),
    /// a PDF could not be read or written
    #[error("PDF: {0}")]
    Pdf(String),
    /// the PDF is encrypted (password protected)
    #[error("the PDF is encrypted")]
    Encrypted,
    /// sealing, verifying or key handling failed
    #[error("seal: {0}")]
    Seal(String),
    /// an image could not be decoded or encoded
    #[error("image: {0}")]
    Image(String),
    /// an argument or a value is out of range or malformed
    #[error("invalid: {0}")]
    Invalid(String),
    /// not available on this platform or in this build
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn io(op: &'static str, path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Error::Io { op, path: path.into(), source }
    }
    pub fn json(what: impl Into<String>, source: serde_json::Error) -> Self {
        Error::Json { what: what.into(), source }
    }
    /// the io::ErrorKind, when this is an I/O error
    pub fn io_kind(&self) -> Option<std::io::ErrorKind> {
        match self {
            Error::Io { source, .. } => Some(source.kind()),
            _ => None,
        }
    }
    /// "needs permission" (EPERM/EACCES or the allowlist), as the page's `isPermErr`
    pub fn is_permission(&self) -> bool {
        matches!(self, Error::NotAllowed(_)) || self.io_kind() == Some(std::io::ErrorKind::PermissionDenied)
    }
}
