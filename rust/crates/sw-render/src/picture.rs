//! Pages as pictures: the cover box burn-in and the text-free copy (`pagePicture` in web/pdf-editor.html).
//! The page as it looks (annotations included) at about 200 dpi, white background, with its cover boxes
//! painted on top, one pixel past their edges so nothing peeks out. sw-pdf places the image over the full page.

use crate::raster::render_with;
use crate::{fonts, Error, RenderDoc, Result};
use hayro::kurbo::{Affine, Rect};
use hayro::vello_cpu::color::palette::css::{BLACK, WHITE};
use hayro::{RenderCache, RenderSettings};
use image::RgbaImage;
use serde::{Deserialize, Serialize};

/// The app's `PICTURE_DPI`.
pub const PICTURE_DPI: f64 = 200.0;
/// The app's `MAX_CANVAS_PX`: a picture never has more pixels than this.
pub const MAX_CANVAS_PX: f64 = 16e6;

/// Colour of a cover box (`cover: "black" | "white"` on a placed item).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CoverColor {
    /// Black box.
    Black,
    /// White box.
    White,
}

/// A cover box in view space (points, origin top-left, as placed items are stored), turned by `rot` degrees
/// clockwise about its centre.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoverBox {
    /// Left, points.
    pub x: f64,
    /// Top, points.
    pub y: f64,
    /// Width, points.
    pub w: f64,
    /// Height, points.
    pub h: f64,
    /// Rotation in degrees (the item's `rot`).
    pub rot: f64,
    /// Colour.
    pub color: CoverColor,
}

/// The scale (pixels per point) for a picture of a `w` x `h` point page: 200/72, less for huge pages.
pub fn picture_scale(w: f64, h: f64) -> f64 {
    let mut s = PICTURE_DPI / 72.0;
    let px = w * h * s * s;
    if px > MAX_CANVAS_PX {
        s *= (MAX_CANVAS_PX / px).sqrt();
    }
    s
}

/// Encode as JPEG like the app (`canvas.toBlob(..., "image/jpeg", 0.9)`): the given quality (the app's page
/// pictures use 90), no alpha (dropped, as before), chroma subsampled 4:2:0 as Chrome's encoder does. A large
/// picture is encoded in bands on several threads (same pixels, joined with restart markers).
pub fn encode_jpeg(img: &RgbaImage, quality: u8) -> Result<Vec<u8>> {
    encode_jpeg_with(img, quality, in_page_threads() as usize)
}

pub(crate) fn encode_jpeg_with(img: &RgbaImage, quality: u8, threads: usize) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    let (Ok(w16), Ok(h16)) = (u16::try_from(w), u16::try_from(h)) else {
        // past what a baseline JPEG holds; let `image` report it
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
            .encode_image(&rgb)
            .map_err(|e| Error::Image(e.to_string()))?;
        return Ok(out);
    };
    crate::jpeg::encode(img.as_raw(), w16, h16, jpeg_encoder::ColorType::Rgba, quality, threads).map_err(Error::Image)
}

/// How many pages [`RenderDoc::page_pictures`] renders at once by default: the cores, at most 8 (every picture
/// is kept until the call returns anyway).
pub fn picture_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 8)
}

/// How many pages [`RenderDoc::page_pictures_jpeg`] and [`RenderDoc::text_free_jpegs`] have in flight by
/// default. Each holds a picture (about 15 MB at 200 dpi A4) and the rest of the cores split each page; on an
/// M2 Max, 20 A4 pages to JPEG: 1 at a time ~185 ms / ~65 MB peak, 2 at a time ~129 ms / ~90 MB, 8 at a time
/// ~105 ms / ~220 MB.
pub const JPEG_PAGES_AT_ONCE: usize = 2;

/// Threads for rasterizing one large page (vello_cpu's worker pool), used when pages are not already rendered
/// side by side: the cores but one, at most 8.
fn in_page_threads() -> u16 {
    (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).saturating_sub(1)).min(8) as u16
}

/// Runs `f` over `0..n` on up to `threads` scoped threads (work stealing by index), results in order.
fn par_map<'a, T: Send>(n: usize, threads: usize, f: impl Fn(usize, &RenderCache<'a>) -> T + Sync) -> Vec<T> {
    let threads = threads.clamp(1, n.max(1));
    if threads <= 1 {
        let cache = RenderCache::new();
        return (0..n).map(|k| f(k, &cache)).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut got: Vec<(usize, T)> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..threads)
            .map(|_| {
                let (next, f) = (&next, &f);
                s.spawn(move || {
                    // one cache per worker: fonts and images parsed once for all the pages it renders
                    let cache = RenderCache::new();
                    let mut mine = Vec::new();
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if k >= n {
                            break;
                        }
                        mine.push((k, f(k, &cache)));
                    }
                    mine
                })
            })
            .collect();
        hs.into_iter().flat_map(|h| h.join().expect("render worker panicked")).collect()
    });
    got.sort_by_key(|(k, _)| *k);
    got.into_iter().map(|(_, t)| t).collect()
}

impl RenderDoc {
    /// Page `i` as a picture at about 200 dpi with `covers` burned in. The image is
    /// `ceil(w * s) x ceil(h * s)` with `s = picture_scale(w, h)`; place it over the whole page (w x h points).
    /// One large page: rasterized on several threads.
    pub fn page_picture(&self, i: usize, covers: &[CoverBox]) -> Result<RgbaImage> {
        self.picture_in(i, covers, &RenderCache::new(), in_page_threads())
    }

    /// [`page_picture`](Self::page_picture) encoded as JPEG at `quality` (the app: 90); the pixels are dropped
    /// before this returns.
    pub fn page_picture_jpeg(&self, i: usize, covers: &[CoverBox], quality: u8) -> Result<Vec<u8>> {
        encode_jpeg_with(&self.page_picture(i, covers)?, quality, in_page_threads() as usize)
    }

    fn picture_in<'a>(&'a self, i: usize, covers: &[CoverBox], cache: &RenderCache<'a>, threads: u16) -> Result<RgbaImage> {
        let page = self.page(i)?;
        let (w, h) = page.render_dimensions();
        let s = picture_scale(w as f64, h as f64);
        let draw = |ctx: &mut hayro::vello_cpu::RenderContext| {
            for c in covers {
                let t = Affine::scale(s)
                    * Affine::translate((c.x + c.w / 2.0, c.y + c.h / 2.0))
                    * Affine::rotate(c.rot.to_radians());
                ctx.set_transform(t);
                ctx.set_paint(if c.color == CoverColor::White { WHITE } else { BLACK });
                // a pixel (in image space) past each edge
                let (px, py) = (1.0 / s, 1.0 / s);
                ctx.fill_rect(&Rect::new(-c.w / 2.0 - px, -c.h / 2.0 - py, c.w / 2.0 + px, c.h / 2.0 + py));
            }
        };
        render_with(page, cache, &fonts::settings(true), &RenderSettings::default(), s, s, Some(&draw), threads)
    }

    /// Pictures of several pages, each `(page, its cover boxes)`, rendered on up to `threads` threads at once
    /// (0 = [`picture_threads`]); results in the order of `jobs`. Every picture is held until this returns: for
    /// many pages use [`page_pictures_jpeg`](Self::page_pictures_jpeg).
    pub fn page_pictures(&self, jobs: &[(usize, &[CoverBox])], threads: usize) -> Vec<Result<RgbaImage>> {
        self.par_pictures(jobs, threads, |img, _| Ok(img))
    }

    /// Like [`page_pictures`](Self::page_pictures), each picture encoded as JPEG at `quality` (the app: 90) as
    /// soon as it is drawn and its pixels dropped, so at most `threads` pictures are in memory at once
    /// (0 = [`JPEG_PAGES_AT_ONCE`]). With `threads == 1` one page at a time, still drawn and encoded on several
    /// threads.
    pub fn page_pictures_jpeg(&self, jobs: &[(usize, &[CoverBox])], quality: u8, threads: usize) -> Vec<Result<Vec<u8>>> {
        let threads = if threads == 0 { JPEG_PAGES_AT_ONCE } else { threads };
        self.par_pictures(jobs, threads, |img, inner| encode_jpeg_with(&img, quality, inner as usize + 1))
    }

    fn par_pictures<T: Send>(&self, jobs: &[(usize, &[CoverBox])], threads: usize, then: impl Fn(RgbaImage, u16) -> Result<T> + Sync) -> Vec<Result<T>> {
        let threads = if threads == 0 { picture_threads() } else { threads }.clamp(1, jobs.len().max(1));
        // the cores are shared out: pages side by side, each page split over what is left (one page at a time:
        // the page itself on several threads). 0 = rasterize on the page's own thread.
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        let inner = if threads == 1 { in_page_threads() } else { (cores / threads).saturating_sub(1).min(8) as u16 };
        par_map(jobs.len(), threads, |k, cache| {
            let (i, covers) = jobs[k];
            self.picture_in(i, covers, cache, inner).and_then(|img| then(img, inner))
        })
    }

    /// The text-free copy: every page in `pages` as a picture (no covers), rendered on several threads.
    /// Holds every picture at once; [`text_free_jpegs`](Self::text_free_jpegs) holds only JPEGs.
    pub fn text_free_pictures(&self, pages: &[usize]) -> Vec<Result<RgbaImage>> {
        let jobs: Vec<(usize, &[CoverBox])> = pages.iter().map(|&i| (i, &[][..])).collect();
        self.page_pictures(&jobs, 0)
    }

    /// The text-free copy as JPEGs at `quality` (the app: 90), rendered on several threads, at most
    /// [`JPEG_PAGES_AT_ONCE`] pictures in memory at once. Hand them to sw-pdf as `BuildOptions::cover_jpegs`.
    pub fn text_free_jpegs(&self, pages: &[usize], quality: u8) -> Vec<Result<Vec<u8>>> {
        let jobs: Vec<(usize, &[CoverBox])> = pages.iter().map(|&i| (i, &[][..])).collect();
        self.page_pictures_jpeg(&jobs, quality, 0)
    }
}
