//! What the apps' native OCR bridges call (spec `docs/superpowers/specs/2026-11-30-native-ocr-find-design.md` §4.2):
//! a PNG of a page in, the page's text with one box per char out, as JSON for the page's find code.
//!
//! The read is the one the bench measures: [`Pipeline::run_photo`] with the number candidates of
//! [`sw_ocr::numbers`], then the confirmed re-reads spliced into the text. Vision on Apple platforms, PaddleOCR
//! elsewhere; the engine is made on first use and kept.
//!
//! Scanning with the camera (spec `docs/superpowers/specs/2026-12-16-scan-camera-design.md`) needs no engine:
//! [`find_paper_bytes`] finds the paper's corners in a photo and [`flatten_bytes`] warps it flat to a JPEG.

use image::RgbaImage;
pub use sw_ocr::live;
pub use sw_ocr::look::Look;
pub use sw_ocr::progress::now as read_progress;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use sw_model::PageText;
use sw_ocr::numbers::{number_candidates, splice_fields};
use sw_ocr::pipeline::{PageResult, Pipeline, PipelineOptions};
use sw_ocr::OcrEngine;

/// The three ways a read can fail. The page shows every one of them as unread, never as clean.
#[derive(Clone, Debug, PartialEq)]
pub enum BridgeError {
    /// No engine here (Vision without Korean, an OS call failed).
    Unavailable(String),
    /// A model file is missing or not the pinned one.
    Models(String),
    /// This page could not be read (not an image, the engine failed on it).
    Failed(String),
}

impl BridgeError {
    pub fn code(&self) -> &'static str {
        match self {
            BridgeError::Unavailable(_) => "unavailable",
            BridgeError::Models(_) => "models",
            BridgeError::Failed(_) => "failed",
        }
    }
    fn message(&self) -> &str {
        match self {
            BridgeError::Unavailable(m) | BridgeError::Models(m) | BridgeError::Failed(m) => m,
        }
    }
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}

impl std::error::Error for BridgeError {}

impl From<sw_ocr::Error> for BridgeError {
    fn from(e: sw_ocr::Error) -> Self {
        match e {
            sw_ocr::Error::EngineUnavailable(m) => BridgeError::Unavailable(m),
            sw_ocr::Error::ModelMismatch(m) => BridgeError::Models(m),
            other => BridgeError::Failed(other.to_string()),
        }
    }
}

type Engine = Arc<Result<Box<dyn OcrEngine>, BridgeError>>;

/// The models folder `init` named (None: the default) and the engine made for it.
static STATE: Mutex<(Option<PathBuf>, Option<Engine>)> = Mutex::new((None, None));

/// Where PaddleOCR's model files are (the app's resources; None: `SW_OCR_MODELS` or the crate's `models/`).
/// Ignored on Apple platforms, which read with Vision. A different folder, or an engine that failed to start
/// (the files were then put right), makes a new engine on the next read.
pub fn init(models_dir: Option<PathBuf>) {
    let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    let failed = s.1.as_ref().is_some_and(|e| e.is_err());
    if s.0 != models_dir || failed {
        *s = (models_dir, None);
    }
}

fn engine() -> Engine {
    let mut s = STATE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(e) = &s.1 {
        return e.clone();
    }
    let e: Engine = Arc::new(make_engine(s.0.clone()));
    s.1 = Some(e.clone());
    e
}

#[cfg(target_vendor = "apple")]
fn make_engine(_models_dir: Option<PathBuf>) -> Result<Box<dyn OcrEngine>, BridgeError> {
    Ok(Box::new(sw_ocr::vision::VisionEngine::new()?))
}

#[cfg(not(target_vendor = "apple"))]
fn make_engine(models_dir: Option<PathBuf>) -> Result<Box<dyn OcrEngine>, BridgeError> {
    use sw_ocr::paddle::models::ModelFiles;
    let dir = models_dir.unwrap_or_else(ModelFiles::default_dir);
    Ok(Box::new(sw_ocr::paddle::PaddleEngine::load(&ModelFiles::in_dir(&dir), Default::default())?))
}

/// `img` read with `engine` as the bench reads it: the page text (the image's pixels) with the re-read
/// numbers spliced in.
pub fn read_image_with(engine: &dyn OcrEngine, img: &RgbaImage, words: &[String]) -> Result<PageText, BridgeError> {
    let p = Pipeline::new(engine, PipelineOptions { words: words.to_vec(), ..Default::default() });
    match p.run_photo(img, &|_, t| number_candidates(t))? {
        PageResult::Read { text, fields, .. } => Ok(splice_fields(&text, &fields)),
        PageResult::Failed(e) => Err(e.into()),
        PageResult::HasText { .. } => Err(BridgeError::Failed("a photo read as a text page".into())),
    }
}

#[derive(serde::Serialize)]
struct PageJson<'a> {
    engine: &'a str,
    width: u32,
    height: u32,
    text: &'a str,
    /// One per char of `text` (a Unicode scalar): the four corners, clockwise from the top-left, in pixels.
    boxes: Vec<Option<[f32; 8]>>,
}

/// A panic anywhere in a read (the image decoder, the engine, the index math) is a failed page, never a crash of
/// the app that called: the desktop addon runs reads from a libuv callback, where an unwinding panic aborts.
pub(crate) fn guard<T>(f: impl FnOnce() -> Result<T, BridgeError>) -> Result<T, BridgeError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let m = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_default();
        Err(BridgeError::Failed(format!("the reader stopped unexpectedly: {m}")))
    })
}

/// A PNG (or any image the `image` crate reads) to the JSON the page's find code takes:
/// `{"engine","width","height","text","boxes":[[x0,y0,..,x3,y3] | null, ..]}`.
pub fn read_png(png: &[u8], words: &[String]) -> Result<String, BridgeError> {
    let r = guard(|| read_png_inner(png, words));
    sw_ocr::progress::done();
    r
}

fn read_png_inner(png: &[u8], words: &[String]) -> Result<String, BridgeError> {
    let img = image::load_from_memory(png).map_err(|e| BridgeError::Failed(format!("not an image: {e}")))?.to_rgba8();
    let e = engine();
    let engine = e.as_ref().as_ref().map_err(Clone::clone)?;
    let text = read_image_with(engine.as_ref(), &img, words)?;
    let boxes = text.boxes.iter().map(|b| b.map(|q| [q.quad[0][0], q.quad[0][1], q.quad[1][0], q.quad[1][1], q.quad[2][0], q.quad[2][1], q.quad[3][0], q.quad[3][1]])).collect();
    let json = PageJson { engine: engine.name(), width: img.width(), height: img.height(), text: &text.text, boxes };
    serde_json::to_string(&json).map_err(|e| BridgeError::Failed(e.to_string()))
}

/// Photos with more pixels than this are refused (about 50 MP: the largest phone cameras).
const MAX_PIXELS: u64 = 50 * 1024 * 1024;
/// The most memory a photo's decoded pixels may take: a 50 MP photo at 8 bits a channel fits even as RGBA (200 MB);
/// one at 16 bits (a PNG) does not. Also the decoder's own limit.
const MAX_DECODED: u64 = 256 * 1024 * 1024;
/// The largest `max_side` a flattened page may ask for.
const MAX_FLAT_SIDE: u32 = 8000;

/// A camera photo (JPEG or PNG) as stored, with the EXIF orientation that turns it upright. Nothing is turned or
/// copied: finding and flattening map the upright photo's corners onto these pixels instead, so a 50 MP photo is held
/// once (about 150 MB as RGB), not three times over.
struct Photo {
    img: image::DynamicImage,
    orientation: image::metadata::Orientation,
}

impl Photo {
    /// Its size and the memory its pixels need are checked from the header, before any pixels are decoded.
    fn decode(bytes: &[u8]) -> Result<Photo, BridgeError> {
        use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
        if bytes.is_empty() {
            return Err(BridgeError::Failed("no image (0 bytes)".into()));
        }
        let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| BridgeError::Failed(format!("not an image: {e}")))?;
        if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
            return Err(BridgeError::Failed("not a JPEG or PNG".into()));
        }
        let mut limits = Limits::default();
        limits.max_alloc = Some(MAX_DECODED);
        reader.limits(limits);
        let mut dec = reader.into_decoder().map_err(|e| BridgeError::Failed(format!("not an image: {e}")))?;
        let (w, h) = dec.dimensions();
        if w == 0 || h == 0 {
            return Err(BridgeError::Failed("an empty image".into()));
        }
        if w as u64 * h as u64 > MAX_PIXELS {
            return Err(BridgeError::Failed(format!("the photo is too large ({w}×{h}; at most 50 MP)")));
        }
        if dec.total_bytes() > MAX_DECODED {
            return Err(BridgeError::Failed(format!("the photo needs too much memory to open ({w}×{h} at {} bytes a pixel)", dec.color_type().bytes_per_pixel())));
        }
        let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
        let img = DynamicImage::from_decoder(dec).map_err(|e| BridgeError::Failed(format!("not an image: {e}")))?;
        Ok(Photo { img, orientation })
    }

    /// Whether turning it upright swaps width and height.
    fn turns(&self) -> bool {
        use image::metadata::Orientation::*;
        matches!(self.orientation, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
    }

    fn upright_size(&self) -> (u32, u32) {
        let (w, h) = (self.img.width(), self.img.height());
        if self.turns() { (h, w) } else { (w, h) }
    }

    /// A point of the upright photo in the stored pixels: the inverse of what `apply_orientation` does to a pixel
    /// (pixel `i` at coordinate `i`, as the warp samples them), so a warp from here gives what one from the turned
    /// photo would.
    fn to_stored(&self, [u, v]: [f32; 2]) -> [f32; 2] {
        use image::metadata::Orientation::*;
        let (w, h) = (self.img.width() as f32 - 1.0, self.img.height() as f32 - 1.0);
        match self.orientation {
            NoTransforms => [u, v],
            Rotate90 => [v, h - u],
            Rotate180 => [w - u, h - v],
            Rotate270 => [w - v, u],
            FlipHorizontal => [w - u, v],
            FlipVertical => [u, h - v],
            Rotate90FlipH => [v, u],
            Rotate270FlipH => [w - v, h - u],
        }
    }
}

#[derive(serde::Serialize)]
struct PaperJson {
    width: u32,
    height: u32,
    quad: Option<[[f32; 2]; 4]>,
}

/// The paper in a photo (JPEG or PNG, EXIF orientation applied first) as JSON:
/// `{"width","height","quad":[[x,y] × 4] | null}`, corners clockwise from the top-left, in the upright photo's
/// pixels ([`sw_ocr::rectify::find_paper`]). The search needs only a small copy ([`sw_ocr::rectify::work_size`]): it
/// is made from the stored pixels and turned upright after, so the full photo is never turned or copied.
pub fn find_paper_bytes(img: &[u8]) -> Result<String, BridgeError> {
    guard(|| {
        let photo = Photo::decode(img)?;
        let (width, height) = photo.upright_size();
        let (k, sw, sh) = sw_ocr::rectify::work_size(width, height);
        let (tw, th) = if photo.turns() { (sh, sw) } else { (sw, sh) };
        let mut small = photo.img.resize_exact(tw, th, image::imageops::FilterType::Triangle);
        drop(photo.img);
        small.apply_orientation(photo.orientation);
        let quad = sw_ocr::rectify::find_paper_in_work(&small.into_rgba8()).map(|q| q.map(|p| p.map(|v| (v / k * 10.0).round() / 10.0)));
        serde_json::to_string(&PaperJson { width, height, quad }).map_err(|e| BridgeError::Failed(e.to_string()))
    })
}

/// The corners as a quad the warp can take: finite, within the photo grown by its own size on every side, convex
/// and not tiny. Counter-clockwise corners (top-left, bottom-left, ..) are turned clockwise, so the page is
/// never mirrored.
fn checked_quad(quad: &[f32; 8], w: u32, h: u32) -> Result<sw_ocr::Quad, BridgeError> {
    if quad.iter().any(|v| !v.is_finite()) {
        return Err(BridgeError::Failed("the corners are not numbers".into()));
    }
    let (wf, hf) = (w as f32, h as f32);
    let mut q = [[quad[0], quad[1]], [quad[2], quad[3]], [quad[4], quad[5]], [quad[6], quad[7]]];
    if q.iter().any(|p| p[0] < -wf || p[0] > 2.0 * wf || p[1] < -hf || p[1] > 2.0 * hf) {
        return Err(BridgeError::Failed("the corners are far outside the photo".into()));
    }
    let turns: Vec<f32> = (0..4)
        .map(|i| {
            let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
        })
        .collect();
    let area: f32 = (0..4).map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1]).sum::<f32>() / 2.0;
    if !(turns.iter().all(|&z| z > 0.0) || turns.iter().all(|&z| z < 0.0)) || area.abs() < 16.0 {
        return Err(BridgeError::Failed("the corners do not make a four-sided shape".into()));
    }
    // y runs down: clockwise on screen is a positive area
    if area < 0.0 {
        q.swap(1, 3);
    }
    Ok(q)
}

/// The photo (JPEG or PNG, EXIF orientation applied first) inside `quad` (x0, y0, .. x3, y3: clockwise from the
/// top-left, upright pixels) warped flat, its long side at most `max_side` (1..=8000), as a JPEG (quality 90).
/// Corner 0 of the list becomes the page's top-left, whichever corner of the photo it is (a list starting from another
/// corner turns the page). `clean` gives the black-and-white document look ([`sw_ocr::pipeline::clean_scan`]).
/// The warp reads the stored pixels through the corners mapped onto them ([`Photo::to_stored`]): nothing the size of
/// the photo is made besides its decoded pixels (RGB for a JPEG).
pub fn flatten_bytes(img: &[u8], quad: &[f32; 8], clean: bool, max_side: u32) -> Result<Vec<u8>, BridgeError> {
    flatten_look_bytes(img, quad, if clean { sw_ocr::look::Look::Bw } else { sw_ocr::look::Look::Orig }, 0, 0, max_side)
}

/// [`flatten_bytes`] with a look: `Bw` is the document look of `flatten_bytes(.., true, ..)`; `Orig`, `Color` and `Gray`
/// are made by [`sw_ocr::look::apply`] on the flattened pixels, with `bright` and `contrast` (each -50..=50).
pub fn flatten_look_bytes(img: &[u8], quad: &[f32; 8], look: sw_ocr::look::Look, bright: i8, contrast: i8, max_side: u32) -> Result<Vec<u8>, BridgeError> {
    guard(|| {
        use image::DynamicImage;
        if max_side == 0 || max_side > MAX_FLAT_SIDE {
            return Err(BridgeError::Failed(format!("max side {max_side} is out of range (1 to {MAX_FLAT_SIDE})")));
        }
        let photo = Photo::decode(img)?;
        let (w, h) = photo.upright_size();
        let q = checked_quad(quad, w, h)?.map(|p| photo.to_stored(p));
        // RGBA (a PNG) is warped as it is, anything else as RGB (a JPEG's own pixels: no copy)
        let flat = match photo.img {
            DynamicImage::ImageRgba8(rgba) => DynamicImage::ImageRgba8(sw_ocr::rectify::flatten(&rgba, &q, max_side)),
            other => DynamicImage::ImageRgb8(sw_ocr::rectify::flatten(&other.into_rgb8(), &q, max_side)),
        };
        let mut rgb = if look == sw_ocr::look::Look::Bw {
            let mut page = sw_ocr::pipeline::clean_scan(&flat.into_rgba8());
            // a strip of desk inside the corners would be a thick black frame on the page
            sw_ocr::pipeline::clear_edges(&mut page, 0.06);
            DynamicImage::ImageRgba8(page).into_rgb8()
        } else {
            flat.into_rgb8()
        };
        sw_ocr::look::apply(&mut rgb, look, bright, contrast);
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90)
            .encode_image(&rgb)
            .map_err(|e| BridgeError::Failed(format!("could not write the JPEG: {e}")))?;
        Ok(out)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn init_drops_a_failed_engine() {
        let dir = Some(std::path::PathBuf::from("/nowhere"));
        *super::STATE.lock().unwrap() = (dir.clone(), Some(std::sync::Arc::new(Err(super::BridgeError::Models("rec.yml".into())))));
        super::init(dir.clone());
        let s = super::STATE.lock().unwrap();
        assert_eq!(s.0, dir);
        assert!(s.1.is_none(), "the failed engine is dropped, so the next read builds a new one");
    }

    #[test]
    fn a_panic_becomes_failed() {
        let r: Result<String, super::BridgeError> = super::guard(|| panic!("index out of bounds"));
        let e = r.unwrap_err();
        assert_eq!(e.code(), "failed");
        assert!(e.to_string().contains("index out of bounds"), "{e}");
    }
}
