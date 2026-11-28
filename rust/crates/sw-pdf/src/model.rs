//! The placed item and the asset picture as sw-pdf needs them.
//!
//! sw-pdf works on a small typed view of an item (no JSON, enums for the cover fill and the seal half); the
//! store's item is `sw_model::Item`. `From<&sw_model::Item>` ([`items_from_model`]), [`update_model`] and
//! [`model_item`] go between the two, and [`crate::build_model`] takes sw-model items directly. The fields mirror
//! `S.overlays` in `web/pdf-editor.html` (`{ id, assetId, page, x, y, w, h, rot, opacity, fx: { removeBg, ink },
//! gan?: { g, side }, cover?: "black" | "white", slot? }`).
//!
//! Units: PDF points; `x`, `y` are the top-left corner of the item's box in the page's displayed space (origin at
//! the top left of the page as shown, after `/Rotate`, y down); `rot` is degrees clockwise as shown.

use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fx {
    /// white-background removal (luminance soft key)
    pub remove_bg: bool,
    /// ink colour `#rrggbb`, or None for the picture's own colours
    pub ink: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GanSide {
    /// the stamp's left half, against the right edge of the page before the break
    L,
    /// the stamp's right half, against the left edge of the page after it
    R,
}

/// 간인 (seal across pages): this item is one half of a stamp across a page break.
#[derive(Debug, Clone, PartialEq)]
pub struct Gan {
    pub g: String,
    pub side: GanSide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverFill {
    Black,
    White,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: String,
    pub asset_id: Option<String>,
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    pub opacity: f64,
    pub fx: Fx,
    pub gan: Option<Gan>,
    /// a cover box (가리기): no picture; its page is saved as a picture with the box burned in
    pub cover: Option<CoverFill>,
    /// a sign-here slot (1.3 sign here mode): never in the file
    pub slot: bool,
}

impl Default for Item {
    fn default() -> Self {
        Item {
            id: String::new(),
            asset_id: None,
            page: 0,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            rot: 0.0,
            opacity: 1.0,
            fx: Fx::default(),
            gan: None,
            cover: None,
            slot: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
}

/// An asset's picture as stored in the Library (`library/<id>.png|jpg`, or the data URL's bytes).
#[derive(Debug, Clone)]
pub struct AssetImage {
    /// cache key: the asset id (the same picture with the same fx is embedded once)
    pub id: String,
    pub kind: ImageKind,
    pub bytes: std::sync::Arc<[u8]>,
}

/// Where a picture is drawn: output page `page` (1-based) of `pages`, for stamps with fields
/// (page numbers) that the caller renders per page with [`crate::stamp`].
#[derive(Debug, Clone, Copy)]
pub struct DrawCtx {
    pub page: usize,
    pub pages: usize,
}

/// Gives build() the picture for an item. The usual implementation is a map from asset id ([`AssetMap`]); an
/// item with its own inline asset (sign here mode) or a stamp with fields can be answered per item.
pub trait AssetSource {
    fn image(&self, item: &Item, ctx: DrawCtx) -> Option<AssetImage>;
}

/// Asset pictures by asset id.
#[derive(Debug, Clone, Default)]
pub struct AssetMap(pub HashMap<String, AssetImage>);

impl AssetMap {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, id: &str, kind: ImageKind, bytes: Vec<u8>) {
        self.0.insert(id.to_string(), AssetImage { id: id.to_string(), kind, bytes: bytes.into() });
    }
}

impl AssetSource for AssetMap {
    fn image(&self, item: &Item, _ctx: DrawCtx) -> Option<AssetImage> {
        self.0.get(item.asset_id.as_deref()?).cloned()
    }
}

// ---------- sw-model bridge ----------

impl From<&sw_model::Item> for Item {
    fn from(m: &sw_model::Item) -> Self {
        Item {
            id: m.id.clone(),
            asset_id: m.asset_id.clone().or_else(|| m.asset.as_ref().map(|a| a.id.clone())),
            page: m.page as usize,
            x: m.x,
            y: m.y,
            w: m.w,
            h: m.h,
            rot: m.rot,
            opacity: m.opacity,
            fx: Fx { remove_bg: m.fx.remove_bg(), ink: m.fx.ink().map(str::to_string) },
            gan: m.gan.as_ref().map(|g| Gan { g: g.g.clone(), side: if g.side == "r" { GanSide::R } else { GanSide::L } }),
            cover: m.cover.as_deref().map(|c| if c == "white" { CoverFill::White } else { CoverFill::Black }),
            slot: m.slot.is_some(),
        }
    }
}

/// sw-model items as sw-pdf items.
pub fn items_from_model(items: &[sw_model::Item]) -> Vec<Item> {
    items.iter().map(Item::from).collect()
}

/// Writes a moved / turned item back into its sw-model entry (unknown fields kept).
pub fn update_model(m: &mut sw_model::Item, it: &Item) {
    m.page = it.page as u32;
    m.x = it.x;
    m.y = it.y;
    m.w = it.w;
    m.h = it.h;
    m.rot = it.rot;
}

/// A new sw-model item for a seal-across-pages piece made by [`crate::pages::gan_pieces`].
pub fn model_item(it: &Item) -> sw_model::Item {
    let mut m = sw_model::Item::new(it.asset_id.clone().unwrap_or_default(), it.page as u32, it.x, it.y, it.w, it.h);
    m.id = it.id.clone();
    m.rot = it.rot;
    m.opacity = it.opacity;
    m.fx.remove_bg = Some(it.fx.remove_bg);
    m.fx.ink = match &it.fx.ink {
        Some(c) => sw_model::Maybe::Some(c.clone()),
        None => sw_model::Maybe::Null,
    };
    m.gan = it.gan.as_ref().map(|g| sw_model::Gan {
        g: g.g.clone(),
        side: if g.side == GanSide::R { "r".into() } else { "l".into() },
        extra: Default::default(),
    });
    m
}

impl AssetImage {
    /// A Library entry's picture: `bytes` are `library/<id>.png|jpg`; None when its `mime` is neither.
    pub fn from_model(a: &sw_model::Asset, bytes: Vec<u8>) -> Option<Self> {
        let kind = match a.mime.as_str() {
            "image/png" => ImageKind::Png,
            "image/jpeg" => ImageKind::Jpeg,
            _ => return None,
        };
        Some(AssetImage { id: a.id.clone(), kind, bytes: bytes.into() })
    }

    /// The picture of a `data:image/png|jpeg;base64,…` URL (an inline asset in sign here mode).
    pub fn from_data_url(id: &str, url: &str) -> Option<Self> {
        let (head, data) = url.strip_prefix("data:")?.split_once(',')?;
        let kind = if head.starts_with("image/jpeg") {
            ImageKind::Jpeg
        } else if head.starts_with("image/png") {
            ImageKind::Png
        } else {
            return None;
        };
        if !head.ends_with(";base64") {
            return None;
        }
        Some(AssetImage { id: id.to_string(), kind, bytes: base64(data)?.into() })
    }
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Pictures for sw-model items: Library pictures by asset id, and inline assets (sign here mode) from their
/// `src` data URL.
#[derive(Debug, Clone, Default)]
pub struct ModelAssets {
    pub library: AssetMap,
    /// inline assets by the item's id
    pub inline: HashMap<String, AssetImage>,
}

impl ModelAssets {
    /// Collects the inline assets of `items` (`item.asset.src`).
    pub fn with_inline(library: AssetMap, items: &[sw_model::Item]) -> Self {
        let mut inline = HashMap::new();
        for it in items {
            if let Some(a) = &it.asset {
                if let Some(img) = a.src.as_deref().and_then(|s| AssetImage::from_data_url(&format!("inline:{}", a.id), s)) {
                    inline.insert(it.id.clone(), img);
                }
            }
        }
        ModelAssets { library, inline }
    }
}

impl AssetSource for ModelAssets {
    fn image(&self, item: &Item, ctx: DrawCtx) -> Option<AssetImage> {
        self.inline.get(&item.id).cloned().or_else(|| self.library.image(item, ctx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_sw_model_json() {
        let j = r##"{"id":"a1","assetId":"s","page":2,"x":1.5,"y":2,"w":30,"h":10,"rot":90,"opacity":0.5,
            "fx":{"removeBg":true,"ink":"#1d3fb8"},"gan":{"g":"g1","side":"r"},"future":1}"##;
        let m: sw_model::Item = serde_json::from_str(j).unwrap();
        let it = Item::from(&m);
        assert_eq!((it.page, it.x, it.rot, it.opacity), (2, 1.5, 90.0, 0.5));
        assert_eq!(it.fx, Fx { remove_bg: true, ink: Some("#1d3fb8".into()) });
        assert_eq!(it.gan.unwrap().side, GanSide::R);
        let c: sw_model::Item = serde_json::from_str(r#"{"id":"c","cover":"white","page":0,"x":0,"y":0,"w":1,"h":1,"rot":0,"opacity":1,"fx":{}}"#).unwrap();
        assert_eq!(Item::from(&c).cover, Some(CoverFill::White));
    }

    #[test]
    fn data_urls() {
        let a = AssetImage::from_data_url("x", "data:image/png;base64,iVBORw0KGgo=").unwrap();
        assert_eq!(&a.bytes[..], &[0x89, b'P', b'N', b'G', 13, 10, 26, 10]);
        assert_eq!(a.kind, ImageKind::Png);
        assert!(AssetImage::from_data_url("x", "data:image/gif;base64,AAAA").is_none());
    }
}
