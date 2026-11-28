//! Page rasters: full renders, thumbnails, and a small page cache for the UI.

use crate::{fonts, Error, RenderDoc, Result};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::Affine;
use hayro::vello_cpu::{self, color::palette::css::WHITE, peniko::ImageAlphaType, Pixmap, RenderContext};
use hayro::{RenderCache, RenderSettings};
use image::RgbaImage;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// Largest side hayro can draw (its pixmaps are u16-sized).
const MAX_SIDE: f64 = 65_535.0;
/// Largest image we make at all (about 256 MB of RGBA).
const MAX_PIXELS: f64 = 64e6;

pub(crate) fn render_with<'a>(
    page: &'a Page<'a>,
    cache: &RenderCache<'a>,
    settings: &InterpreterSettings,
    render_settings: &RenderSettings,
    sx: f64,
    sy: f64,
    post: Option<&dyn Fn(&mut RenderContext)>,
    threads: u16,
) -> Result<RgbaImage> {
    let (w, h) = page.render_dimensions();
    // ceil like the canvas size in the app, ignoring float noise (208.00000001 -> 208)
    let (pw, ph) = ((w as f64 * sx - 1e-4).ceil().max(1.0), (h as f64 * sy - 1e-4).ceil().max(1.0));
    if !(pw.is_finite() && ph.is_finite()) || pw > MAX_SIDE || ph > MAX_SIDE || pw * ph > MAX_PIXELS {
        return Err(Error::TooLarge { w: pw as u64, h: ph as u64 });
    }
    let (pw, ph) = (pw as u16, ph as u16);
    // explicit thread count: with vello_cpu's multithreading feature on, `RenderContext::new` would start a thread
    // pool for every render (thumbnails included); 0 = render on this thread
    let mut ctx = RenderContext::new_with(pw, ph, vello_cpu::RenderSettings { num_threads: threads, ..Default::default() });
    let transform = Affine::scale_non_uniform(sx, sy) * page.initial_transform(true).to_kurbo();
    hayro::render_into(page, cache, settings, render_settings, &mut ctx, transform);
    if let Some(post) = post {
        ctx.take_current_state();
        post(&mut ctx);
    }
    ctx.flush();
    let mut pixmap = Pixmap::new(pw, ph);
    ctx.render_with(
        &mut pixmap,
        &mut vello_cpu::Resources::default(),
        vello_cpu::RasterizerSettings { target_init: vello_cpu::TargetInit::Clear(WHITE), ..Default::default() },
    );
    // opaque white background: premultiplied and straight alpha are the same bytes
    let data = pixmap.take_rgba8(ImageAlphaType::AlphaPremultiplied);
    RgbaImage::from_raw(pw as u32, ph as u32, data).ok_or(Error::Invalid)
}

impl RenderDoc {
    /// Render page `i` at `scale` (1.0 = 72 dpi) with annotations, white background.
    pub fn render(&self, i: usize, scale: f32) -> Result<RgbaImage> {
        let page = self.page(i)?;
        let cache = RenderCache::new();
        render_with(page, &cache, &fonts::settings(true), &RenderSettings::default(), scale as f64, scale as f64, None, 0)
    }

    /// Render so the image is `width_px` wide (height follows the page's shape). For the page strip and
    /// the Library: the app makes thumbnails 104 css px wide (x device pixel ratio, at most 2).
    pub fn thumbnail(&self, i: usize, width_px: u32) -> Result<RgbaImage> {
        let (w, _) = self.page_size(i)?;
        self.render(i, width_px.max(1) as f32 / w.max(1.0))
    }

    /// Thumbnails for several pages in one go, sharing fonts and images between pages (faster than one by one).
    pub fn thumbnails(&self, pages: &[usize], width_px: u32) -> Vec<Result<RgbaImage>> {
        let s = self.session();
        pages.iter().map(|&i| s.thumbnail(i, width_px)).collect()
    }

    /// A render session: renders pages of this document reusing parsed fonts, decoded images and rasterized
    /// glyphs between calls. Make one per batch of work on the render thread (it is not `Send`).
    pub fn session(&self) -> RenderSession<'_> {
        RenderSession { doc: self, cache: RenderCache::new(), settings: fonts::settings(true), hinting: true }
    }
}

/// See [`RenderDoc::session`].
pub struct RenderSession<'d> {
    doc: &'d RenderDoc,
    cache: RenderCache<'d>,
    settings: InterpreterSettings,
    hinting: bool,
}

impl RenderSession<'_> {
    /// Leave annotation appearances out (default: drawn, as the app's thumbnails and page pictures do).
    pub fn without_annotations(mut self) -> Self {
        self.settings = fonts::settings(false);
        self
    }

    /// Turn glyph hinting off (default on; pdf.js does not hint, so off is closer to the current app at small sizes).
    pub fn hinting(mut self, on: bool) -> Self {
        self.hinting = on;
        self
    }

    /// Render page `i` at `scale` (1.0 = 72 dpi).
    pub fn render(&self, i: usize, scale: f32) -> Result<RgbaImage> {
        let page = self.doc.page(i)?;
        let rs = RenderSettings { hinting: self.hinting, ..RenderSettings::default() };
        render_with(page, &self.cache, &self.settings, &rs, scale as f64, scale as f64, None, 0)
    }

    /// Render page `i` `width_px` wide.
    pub fn thumbnail(&self, i: usize, width_px: u32) -> Result<RgbaImage> {
        let (w, _) = self.doc.page_size(i)?;
        self.render(i, width_px.max(1) as f32 / w.max(1.0))
    }
}

/// A key in the [`PageCache`]: which document (any id the caller picks, e.g. [`doc_key`] of the bytes or the
/// Library record id hashed), which page, and the image width in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CacheKey {
    /// Document id.
    pub doc: u64,
    /// 0-based page.
    pub page: usize,
    /// Image width in pixels.
    pub width: u32,
}

/// A hash of the document bytes, usable as [`CacheKey::doc`].
pub fn doc_key(bytes: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.len().hash(&mut h);
    bytes.hash(&mut h);
    h.finish()
}

struct Entry {
    img: Arc<RgbaImage>,
    tick: u64,
}

struct Inner {
    map: HashMap<CacheKey, Entry>,
    bytes: usize,
    tick: u64,
}

/// Rendered pages kept in memory up to a byte budget, least recently used dropped first. Thread-safe.
///
/// The UI asks for a page at the width it shows it ([`PageCache::render`]); while a sharper render is being
/// made it can show the closest one it already has ([`PageCache::closest`]), as the current app keeps the old
/// canvas until the new one is ready.
pub struct PageCache {
    inner: Mutex<Inner>,
    budget: usize,
}

impl PageCache {
    /// A cache holding at most `budget_bytes` of RGBA pixels (e.g. 256 << 20).
    pub fn new(budget_bytes: usize) -> Self {
        Self { inner: Mutex::new(Inner { map: HashMap::new(), bytes: 0, tick: 0 }), budget: budget_bytes }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The cached image for exactly this key.
    pub fn get(&self, key: CacheKey) -> Option<Arc<RgbaImage>> {
        let mut g = self.lock();
        g.tick += 1;
        let t = g.tick;
        g.map.get_mut(&key).map(|e| {
            e.tick = t;
            e.img.clone()
        })
    }

    /// The cached image of this page whose width is closest to `width` (preferring larger ones), if any.
    pub fn closest(&self, doc: u64, page: usize, width: u32) -> Option<Arc<RgbaImage>> {
        let g = self.lock();
        g.map
            .iter()
            .filter(|(k, _)| k.doc == doc && k.page == page)
            .min_by_key(|(k, _)| if k.width >= width { (0, k.width - width) } else { (1, width - k.width) })
            .map(|(_, e)| e.img.clone())
    }

    /// Put an image in the cache.
    pub fn insert(&self, key: CacheKey, img: Arc<RgbaImage>) {
        let size = img.as_raw().len();
        let mut g = self.lock();
        g.tick += 1;
        let t = g.tick;
        if let Some(old) = g.map.insert(key, Entry { img, tick: t }) {
            g.bytes -= old.img.as_raw().len();
        }
        g.bytes += size;
        while g.bytes > self.budget && g.map.len() > 1 {
            let Some((&k, _)) = g.map.iter().filter(|(k, _)| **k != key).min_by_key(|(_, e)| e.tick) else { break };
            if let Some(e) = g.map.remove(&k) {
                g.bytes -= e.img.as_raw().len();
            }
        }
    }

    /// Page `page` of `doc` (id `doc_id`) `width_px` wide, from the cache or rendered now (outside the lock).
    pub fn render(&self, doc: &RenderDoc, doc_id: u64, page: usize, width_px: u32) -> Result<Arc<RgbaImage>> {
        let key = CacheKey { doc: doc_id, page, width: width_px };
        if let Some(img) = self.get(key) {
            return Ok(img);
        }
        let img = Arc::new(doc.thumbnail(page, width_px)?);
        self.insert(key, img.clone());
        Ok(img)
    }

    /// Drop every image of one document (after a page edit, or when it closes).
    pub fn forget_doc(&self, doc_id: u64) {
        let mut g = self.lock();
        let gone: Vec<CacheKey> = g.map.keys().filter(|k| k.doc == doc_id).copied().collect();
        for k in gone {
            if let Some(e) = g.map.remove(&k) {
                g.bytes -= e.img.as_raw().len();
            }
        }
    }

    /// Drop everything.
    pub fn clear(&self) {
        let mut g = self.lock();
        g.map.clear();
        g.bytes = 0;
    }

    /// Bytes of pixels held now.
    pub fn bytes(&self) -> usize {
        self.lock().bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_evicts_least_recent() {
        let c = PageCache::new(3 * 400);
        let img = || Arc::new(RgbaImage::new(10, 10)); // 400 bytes
        for p in 0..3 {
            c.insert(CacheKey { doc: 1, page: p, width: 10 }, img());
        }
        assert!(c.get(CacheKey { doc: 1, page: 0, width: 10 }).is_some()); // page 0 now most recent
        c.insert(CacheKey { doc: 1, page: 3, width: 10 }, img());
        assert!(c.get(CacheKey { doc: 1, page: 1, width: 10 }).is_none());
        assert!(c.get(CacheKey { doc: 1, page: 0, width: 10 }).is_some());
        assert_eq!(c.bytes(), 1200);
        c.insert(CacheKey { doc: 2, page: 0, width: 20 }, Arc::new(RgbaImage::new(20, 10)));
        assert!(c.closest(2, 0, 100).is_some());
        c.forget_doc(2);
        assert!(c.closest(2, 0, 100).is_none());
    }
}
