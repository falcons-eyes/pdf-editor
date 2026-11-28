//! A Library entry (`library.json`), and the image it points at.

use crate::{Extra, Maybe};
use serde::{Deserialize, Serialize};

/// A Library item (서명, 도장, text or date stamp, picture).
///
/// JSON (`makeAssetFromSource`, later `touchAsset` patches):
/// `{ id, kind, name, src, mime, w, h, hasAlpha, autoRemoveBg, created, sample, tpl?, lastW?,
/// lastUsed?, hidden?, logUse? }`.
///
/// `library.json` holds the entries **without `src`** (`metaOf`); the image is the file
/// `library/<id>.png` (`mime` `image/png`) or `library/<id>.jpg` (`image/jpeg`), see
/// [`Asset::file_name`]. In memory, and inline in an [`crate::Item::asset`], `src` is a
/// `data:<mime>;base64,…` URL.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    pub id: String,
    /// `"image"`, `"draw"` (drawn signature), `"text"`, `"mark"` (date or check mark), `"seal"`, …
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    /// `data:` URL of the image; never in `library.json`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    /// `"image/png"` or `"image/jpeg"`
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mime: String,
    /// image size in pixels (longest side at most the page's `ASSET_MAX_SIDE`)
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    #[serde(rename = "hasAlpha", default, skip_serializing_if = "Option::is_none")]
    pub has_alpha: Option<bool>,
    /// a light border was detected: background removal is on by default when placed
    #[serde(rename = "autoRemoveBg", default, skip_serializing_if = "Option::is_none")]
    pub auto_remove_bg: Option<bool>,
    /// ms since the epoch
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<i64>,
    /// an example item (rebuilt on every launch, never saved)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<bool>,
    /// 1.3 stamps: a text stamp template, filled in per page when saving
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tpl: Option<Tpl>,
    /// the last width (points) it was placed or resized to
    #[serde(rename = "lastW", default, skip_serializing_if = "Option::is_none")]
    pub last_w: Option<f64>,
    /// ms since the epoch
    #[serde(rename = "lastUsed", default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<i64>,
    /// removed from the Library list (kept on disk for documents that use it)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    /// 1.3 seal: every save using it goes into the seal log (직인 사용 대장)
    #[serde(rename = "logUse", default, skip_serializing_if = "Option::is_none")]
    pub log_use: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Asset {
    /// `"jpg"` for `image/jpeg`, `"png"` otherwise (the page's `ext(mime)`)
    pub fn ext(&self) -> &'static str {
        if self.mime == "image/jpeg" {
            "jpg"
        } else {
            "png"
        }
    }
    /// the image's file name inside `library/`
    pub fn file_name(&self) -> String {
        format!("{}.{}", self.id, self.ext())
    }
    /// this entry as `library.json` keeps it (no `src`)
    pub fn meta(&self) -> Asset {
        Asset { src: None, ..self.clone() }
    }
    pub fn is_hidden(&self) -> bool {
        self.hidden.unwrap_or(false)
    }
    pub fn is_sample(&self) -> bool {
        self.sample.unwrap_or(false)
    }
    pub fn logs_use(&self) -> bool {
        self.log_use.unwrap_or(false)
    }
    /// a 1.3 pattern (watermark) stamp: it covers whole pages
    pub fn is_pattern(&self) -> bool {
        self.tpl.as_ref().is_some_and(|t| t.look == "wm")
    }
}

/// `tpl: { look, text, sub, font, color }` (1.3 stamps). `{필드}` / `{field}` in `text` and `sub` are
/// filled in when saving (`{쪽}`/`{page}`, `{전체쪽}`/`{pages}`, `{날짜}`/`{date}`, others are fields).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tpl {
    /// `"plain"`, `"box"` or `"wm"` (pattern)
    #[serde(default)]
    pub look: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<String>,
    /// `"sans"`, `"serif"`, `"pen"`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// CSS colour, `"#rrggbb"`
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub color: Maybe<String>,
    #[serde(flatten)]
    pub extra: Extra,
}
