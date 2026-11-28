//! An item placed on a page (the page's `S.overlays` entries).

use crate::{Asset, Extra, Maybe};
use serde::{Deserialize, Serialize};

/// One placed item: a Library image (signature, stamp, text or date stamp, picture), a cover box,
/// a "sign here" slot, or half of a cross-page seal (간인).
///
/// JSON (`S.overlays`, `documents.json` → `overlays` / `exportedOverlays`, `forms.json` → `items`):
/// `{ id, assetId, page, x, y, w, h, rot, opacity, fx: { removeBg, ink }, gan?, sel? }`,
/// `{ id, cover: "black", page, … }`, `{ id, slot: { kind, label, required }, page, … }`.
///
/// # Units and origin
/// `x`, `y`, `w`, `h` are **PDF points** (1/72 inch), measured in the page **as displayed**: the
/// pdf.js viewport at scale 1 (`page.getViewport({ scale: 1 })`), i.e. after the page's `/Rotate`
/// and relative to its crop box. The origin is the **top-left** corner of the displayed page and
/// **y grows downwards**. `(x, y)` is the top-left corner of the item's unrotated box; `w`, `h` its
/// size. `page` is the 0-based page index.
///
/// `rot` is in degrees, **clockwise** as seen on screen, about the box centre. `opacity` is 0..1.
///
/// How `buildPdf` puts it on the page (pdf-lib, PDF user space, y up): the centre
/// `(x + w/2, y + h/2)` goes through `viewport.convertToPdfPoint` (for `/Rotate 0` and a crop box
/// `[x0 y0 x1 y1]`: `(x0 + cx, y1 - cy)`); with `θ = (page.rotate − rot)` in radians, the image is
/// drawn `w × h` at `(pcx − w/2·cosθ + h/2·sinθ, pcy − w/2·sinθ − h/2·cosθ)` with `rotate: θ`.
/// A page saved as a picture (text-free copy) is upright: centre `(cx, page_h − cy)`, `θ = −rot`.
///
/// A form item has no `id` (it is given a new one when the form is applied): `id` is then empty
/// and is not written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// the Library item drawn (absent for a cover box or a slot)
    #[serde(rename = "assetId", default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    /// an image carried inline instead of a Library id (1.3 sign here mode fills; includes `src`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<Box<Asset>>,
    /// a cover box (1.3 cover): its fill, `"black"` or `"white"`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// a place for someone else to sign, tick or add a photo (1.3 sign here mode)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<Slot>,
    pub page: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// degrees, clockwise on screen
    pub rot: f64,
    /// 0..1
    pub opacity: f64,
    #[serde(default)]
    pub fx: Fx,
    /// one half of a stamp laid across the edge of every page (간인)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gan: Option<Gan>,
    /// selected when a template (example) is placed
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sel: Option<bool>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Item {
    /// A Library item placed on a page, as `placeAsset` makes it.
    pub fn new(asset_id: impl Into<String>, page: u32, x: f64, y: f64, w: f64, h: f64) -> Self {
        Item {
            id: crate::uid(),
            asset_id: Some(asset_id.into()),
            asset: None,
            cover: None,
            slot: None,
            page,
            x,
            y,
            w,
            h,
            rot: 0.0,
            opacity: 1.0,
            fx: Fx { remove_bg: Some(false), ink: Maybe::Null, extra: Extra::new() },
            gan: None,
            sel: None,
            extra: Extra::new(),
        }
    }
    pub fn is_cover(&self) -> bool {
        self.cover.is_some()
    }
    pub fn is_slot(&self) -> bool {
        self.slot.is_some()
    }
    /// the half of a 간인 stamp this is: `Some("l")` (left half, laid at the right edge) or `Some("r")`
    pub fn gan_side(&self) -> Option<&str> {
        self.gan.as_ref().map(|g| g.side.as_str())
    }
}

/// Image effects: `{ removeBg, ink }` (`{}` for cover boxes and slots).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Fx {
    /// make near-white pixels transparent
    #[serde(rename = "removeBg", default, skip_serializing_if = "Option::is_none")]
    pub remove_bg: Option<bool>,
    /// recolour the image: `"#111318"` (black), `"#1d3fb8"` (blue), `"#c62a22"` (red), or `null`
    /// for the original colours
    #[serde(default, skip_serializing_if = "Maybe::is_absent")]
    pub ink: Maybe<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Fx {
    pub fn remove_bg(&self) -> bool {
        self.remove_bg.unwrap_or(false)
    }
    pub fn ink(&self) -> Option<&str> {
        self.ink.get().map(String::as_str)
    }
}

/// `gan: { g, side }`: the group (one per stamp laid across all pages) and which half this is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gan {
    pub g: String,
    /// `"l"`: the stamp's left half, against the page's right edge; `"r"`: right half, left edge
    pub side: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// `slot: { kind, label, required }` (1.3 sign here mode).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// `"sign"`, `"check"` or `"photo"`
    pub kind: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub required: bool,
    #[serde(flatten)]
    pub extra: Extra,
}
