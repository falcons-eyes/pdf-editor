//! What the apps' native OCR bridges call (spec `docs/superpowers/specs/2026-11-30-native-ocr-find-design.md` §4.2):
//! a PNG of a page in, the page's text with one box per char out, as JSON for the page's find code.
//!
//! The read is the one the bench measures: [`Pipeline::run_photo`] with the number candidates of
//! [`sw_ocr::numbers`], then the confirmed re-reads spliced into the text. Vision on Apple platforms, PaddleOCR
//! elsewhere; the engine is made on first use and kept.

use image::RgbaImage;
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
    guard(|| read_png_inner(png, words))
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
