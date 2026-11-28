//! Errors with the codes and short messages of `desktop/src/seal.js` (`CODE: message`).

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    EPASSWORD,
    ENOENT,
    EEXIST,
    EINVAL,
    EIO,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::EPASSWORD => "EPASSWORD",
            Code::ENOENT => "ENOENT",
            Code::EEXIST => "EEXIST",
            Code::EINVAL => "EINVAL",
            Code::EIO => "EIO",
        }
    }
}

/// The reasons seal.js names (`key` in its errors); each has a code and a ko/en message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Password,
    NoIdentity,
    Exists,
    NotPdf,
    NotBytes,
    Encrypted,
    TooBig,
    NoPages,
    NotP12,
    P12Incomplete,
    P12Mismatch,
    BadCert,
    KeyType,
    CertExpired,
    IdentityExpired,
    NeedName,
    NeedPassword,
    BadEmail,
    TooLong,
    BadText,
    Key,
    Io,
}

impl Reason {
    /// (code, Korean, English) exactly as in seal.js `MSG`
    pub fn message(self) -> (Code, &'static str, &'static str) {
        use Code::*;
        match self {
            Reason::Password => (EPASSWORD, "비밀번호가 맞지 않습니다", "wrong password"),
            Reason::NoIdentity => (ENOENT, "봉인하는 사람 정보가 아직 없습니다", "there is no sealer identity yet"),
            Reason::Exists => (EEXIST, "봉인하는 사람 정보가 이미 있습니다", "a sealer identity already exists"),
            Reason::NotPdf => (EINVAL, "읽을 수 있는 PDF가 아닙니다", "not a readable PDF"),
            Reason::NotBytes => (EINVAL, "파일 내용이 없습니다", "no file data"),
            Reason::Encrypted => (EINVAL, "암호가 걸린 PDF는 봉인할 수 없습니다", "password-protected PDFs can't be sealed"),
            Reason::TooBig => (EINVAL, "300MB가 넘는 PDF는 다룰 수 없습니다", "PDFs over 300 MB aren't supported"),
            Reason::NoPages => (EINVAL, "페이지가 없는 PDF입니다", "the PDF has no pages"),
            Reason::NotP12 => (EINVAL, ".p12/.pfx 인증서 파일이 아니거나 읽을 수 없습니다", "not a readable .p12/.pfx certificate file"),
            Reason::P12Incomplete => (EINVAL, "인증서 파일에 인증서나 개인 키가 없습니다", "the certificate file lacks a certificate or private key"),
            Reason::P12Mismatch => (EINVAL, "인증서와 개인 키가 짝이 맞지 않습니다", "the certificate doesn't match its private key"),
            Reason::BadCert => (EINVAL, "인증서를 읽을 수 없습니다", "the certificate can't be read"),
            Reason::KeyType => (EINVAL, "지원하지 않는 키 종류입니다 (RSA·EC만 가능)", "unsupported key type (RSA or EC only)"),
            Reason::CertExpired => (EINVAL, "만료된 인증서입니다", "the certificate has expired"),
            Reason::IdentityExpired => (EIO, "봉인 인증서가 만료되었습니다. 새로 만들어 주세요", "the sealer certificate has expired; make a new one"),
            Reason::NeedName => (EINVAL, "이름을 적어 주세요", "a name is required"),
            Reason::NeedPassword => (EINVAL, "비밀번호를 정해 주세요", "a password is required"),
            Reason::BadEmail => (EINVAL, "이메일 주소가 올바르지 않습니다", "not a valid e-mail address"),
            Reason::TooLong => (EINVAL, "입력이 너무 깁니다", "the text is too long"),
            Reason::BadText => (EINVAL, "입력이 올바르지 않습니다", "invalid input"),
            Reason::Key => (EIO, "봉인 키를 열 수 없습니다", "the sealer key can't be unlocked"),
            Reason::Io => (EIO, "봉인 정보를 저장하거나 읽지 못했습니다", "the sealer identity couldn't be saved or read"),
        }
    }
}

/// An error: the reason (which fixes the code and the user-facing message) and English specifics for logs.
#[derive(Debug, Clone)]
pub struct SealError {
    pub reason: Reason,
    pub detail: String,
}

impl SealError {
    pub fn new(reason: Reason, detail: impl Into<String>) -> Self {
        SealError { reason, detail: detail.into() }
    }
    pub fn code(&self) -> Code {
        self.reason.message().0
    }
    /// "CODE: message" in the given language, as seal.js `localize` rejects
    pub fn localized(&self, lang: &str) -> String {
        let (c, ko, en) = self.reason.message();
        format!("{}: {}", c.as_str(), if lang == "ko" { ko } else { en })
    }
}

impl fmt::Display for SealError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code().as_str(), self.detail)
    }
}
impl std::error::Error for SealError {}

impl From<crate::der::Asn1Error> for SealError {
    fn from(e: crate::der::Asn1Error) -> Self {
        SealError::new(Reason::BadCert, e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, SealError>;

pub(crate) fn err<T>(reason: Reason, detail: impl Into<String>) -> Result<T> {
    Err(SealError::new(reason, detail))
}
