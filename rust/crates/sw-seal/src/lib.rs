//! sw-seal: the sealer identity, PAdES sealing and verification, .p12 import/export and key protection
//! per OS (see rust/ARCHITECTURE.md). Port of desktop/src/{seal,pdfsig,pki,der,pdfobj}.js.
//!
//! - [`IdentityStore`]: `<store>/seal/` (identity.json, cert.pem, chain.pem, key.bin) with the same
//!   files and error codes (EPASSWORD, ENOENT, EEXIST, EINVAL, EIO) as the Electron app.
//! - [`seal`]: certification signature (DocMDP P=1), SubFilter ETSI.CAdES.detached, appended as an
//!   incremental update (our own writer in [`sign`]; lopdf only reads).
//! - [`verify`]: intact / modified / invalid / none, per signature details, and the No AI notice.
//! - [`KeyProtector`]: key.bin protection (`PDFEK1F` file key, `PDFEK1O` = Electron safeStorage on
//!   macOS/Windows, Android Keystore format).
//!
//! Pure-Rust crypto (RustCrypto), no network.

pub mod cert;
pub mod der;
pub mod error;
pub mod identity;
pub mod keys;
pub mod p12;
pub mod pdfobj;
pub mod pki;
pub mod protect;
pub mod sign;
pub mod time;
pub mod verify;
pub mod xmp;

pub use cert::{describe_cert, fingerprint_of, CertInfo};
pub use error::{Code, Reason, Result, SealError};
pub use identity::{Identity, IdentityStore, PublicIdentity};
pub use p12::{export_p12, import_p12};
pub use protect::{FileProtector, KeyProtector, OsProtector, Protection, SafeStorage};
pub use sign::{seal_pdf, SealOptions};
pub use verify::{verify_pdf, AiNotice, SignatureInfo, Status, VerifyOptions, VerifyReport};

/// Seals a PDF with an unlocked identity (DocMDP P=1, ETSI.CAdES.detached), `/Reason` = `reason`.
pub fn seal(pdf: Vec<u8>, id: &Identity, reason: &str) -> Result<Vec<u8>> {
    let o = SealOptions {
        name: Some(id.public.name.clone()),
        reason: Some(reason.to_string()).filter(|s| !s.is_empty()),
        app_name: Some("Sealworks".into()),
        ..Default::default()
    };
    seal_pdf(&pdf, id.key(), &id.cert_der, &id.chain_ders, &o)
}

/// Verifies a PDF's seals (no own identity, no trusted list; see [`verify_pdf`] for those).
pub fn verify(pdf: &[u8]) -> Result<VerifyReport> {
    verify_pdf(pdf, &VerifyOptions::default())
}
