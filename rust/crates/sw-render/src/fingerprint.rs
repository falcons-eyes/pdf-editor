//! The forms fingerprint (`fp` in forms.json), a port of `docPrint` / `printMatches` in web/pdf-editor.html:
//! `{ text: SHA-256 hex of page 1's text (NFKC, whitespace removed, lower case) or null when under 8 characters,
//!    sizes: "WxH;WxH;..." (each page's displayed size in points, rounded) }`.

use crate::device::collect;
use crate::hidden::js_space;
use crate::RenderDoc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

/// A document's fingerprint as forms store it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageFingerprint {
    /// SHA-256 (hex) of the first page's normalised text, `None` (JSON null) for a page without text.
    pub text: Option<String>,
    /// Page sizes, `"595x842;595x842"`.
    pub sizes: String,
}

/// JS `Math.round` for the sizes (half rounds up).
fn js_round(v: f32) -> i64 {
    (v as f64 + 0.5).floor() as i64
}

pub(crate) fn normalise(text: &str) -> String {
    let nfkc: String = text.nfkc().collect();
    nfkc.chars().filter(|c| !js_space(*c)).collect::<String>().to_lowercase()
}

/// Does a saved form's fingerprint fit this document? (`printMatches`: same first-page text and first page
/// size; for a document without text, the same sizes of every page.)
pub fn prints_match(form: &PageFingerprint, doc: &PageFingerprint) -> bool {
    match &form.text {
        Some(t) => Some(t) == doc.text.as_ref() && form.sizes.split(';').next() == doc.sizes.split(';').next(),
        None => doc.text.is_none() && form.sizes == doc.sizes,
    }
}

impl RenderDoc {
    /// The fingerprint the app stores with a form made on this document.
    pub fn fingerprint(&self) -> PageFingerprint {
        let pages = self.hayro().pages();
        let text = pages.first().map(|p| collect(p).fp_text).unwrap_or_default();
        let norm = normalise(&text);
        let text = (norm.encode_utf16().count() >= 8).then(|| hex(&Sha256::digest(norm.as_bytes())));
        let sizes = self
            .page_sizes()
            .iter()
            .map(|(w, h)| format!("{}x{}", js_round(*w), js_round(*h)))
            .collect::<Vec<_>>()
            .join(";");
        PageFingerprint { text, sizes }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_like_js() {
        // NFKC (ﬁ -> fi, full-width -> ASCII), whitespace incl. U+3000 and U+FEFF removed, lower case
        assert_eq!(normalise("ﬁle Ａ\u{3000}B\u{feff} 계약서"), "fileab계약서");
        assert_eq!(js_round(841.5), 842);
        assert_eq!(js_round(595.28), 595);
    }

    #[test]
    fn match_rules() {
        let f = |t: Option<&str>, s: &str| PageFingerprint { text: t.map(Into::into), sizes: s.into() };
        assert!(prints_match(&f(Some("a"), "595x842;595x842"), &f(Some("a"), "595x842")));
        assert!(!prints_match(&f(Some("a"), "595x842"), &f(Some("b"), "595x842")));
        assert!(prints_match(&f(None, "595x842;842x595"), &f(None, "595x842;842x595")));
        assert!(!prints_match(&f(None, "595x842"), &f(Some("a"), "595x842")));
    }
}
