//! A form (서식): a saved layout of items, apart from any document (`forms.json`).

use crate::{Extra, Item, Maybe};
use serde::{Deserialize, Serialize};

/// JSON (`saveFormFromDoc`): `{ v: 1, id, name, created, updated, docId, docName, pages: [{ w, h }],
/// fp: { text, sizes }, items, fields, kiosk? }`.
///
/// `items` are [`Item`]s without `id`; `fields` the `{field}` names their text stamps use;
/// `docId` the Library record holding the base PDF (`null` when none).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Form {
    /// format version, 1
    #[serde(default = "one")]
    pub v: u32,
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<i64>,
    #[serde(rename = "docId", default, skip_serializing_if = "Maybe::is_absent")]
    pub doc_id: Maybe<String>,
    #[serde(rename = "docName", default, skip_serializing_if = "Maybe::is_absent")]
    pub doc_name: Maybe<String>,
    /// page sizes in points, as displayed
    #[serde(default)]
    pub pages: Vec<PageSize>,
    /// what identifies the document (see [`FormPrint`])
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fp: Option<FormPrint>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub fields: Vec<String>,
    /// 1.3 sign here mode: the kiosk settings kept with the form
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kiosk: Option<Kiosk>,
    #[serde(flatten)]
    pub extra: Extra,
}

fn one() -> u32 {
    1
}

/// `{ w, h }`: a page's displayed size in points (after `/Rotate`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PageSize {
    pub w: f64,
    pub h: f64,
}

/// `fp: { text, sizes }` (`docPrint`):
/// - `text`: SHA-256 (lower-case hex, 64 characters) of the first page's text, joined from pdf.js
///   text items, NFKC-normalised, all white space removed, lower-cased; `null` when that is shorter
///   than 8 characters (a scan);
/// - `sizes`: `"WxH;WxH;…"`, each page's displayed size rounded to whole points.
///
/// A form matches a document when the text hashes are equal and the first page sizes are equal,
/// or, for a form without text, when there is no text and all sizes are equal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FormPrint {
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub text: Maybe<String>,
    #[serde(default)]
    pub sizes: String,
    #[serde(flatten)]
    pub extra: Extra,
}

impl FormPrint {
    /// the page's `printMatches(form, fp)`
    pub fn matches(&self, doc: &FormPrint) -> bool {
        match self.text.get() {
            Some(t) => doc.text.get() == Some(t) && self.sizes.split(';').next() == doc.sizes.split(';').next(),
            None => doc.text.is_none() && self.sizes == doc.sizes,
        }
    }
}

/// `kiosk: { pattern, ask, fixed }`: the file name pattern, the fields the signer types, and the
/// fields set in advance (`{ field: value }`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kiosk {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<Extra>,
    #[serde(flatten)]
    pub extra: Extra,
}
