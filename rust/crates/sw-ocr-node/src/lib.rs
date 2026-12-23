//! `sw_ocr.node` for the desktop app (desktop/src/main.js, channel `pdfe:ocr`): `init(modelsDir?)` and
//! `readPage(png, words) -> Promise<string>` (the JSON of [`sw_ocr_bridge::read_png`]). The read runs on libuv's
//! thread pool, so Electron's main thread never waits on it; a failure rejects with `"<code>: <message>"`.
//!
//! Scanning (no models needed): `findPaper(img) -> Promise<string>` ([`sw_ocr_bridge::find_paper_bytes`]) and
//! `flatten(img, quad, clean, maxSide) -> Promise<Buffer>` ([`sw_ocr_bridge::flatten_bytes`]), on the same pool; `flattenLook(img, quad, look, bright, contrast, maxSide)`
//! ([`sw_ocr_bridge::flatten_look_bytes`]) adds a look.

mod defaultapp;

use napi::bindgen_prelude::{AsyncTask, Buffer};
use napi::{Env, Error, Result, Task};
use napi_derive::napi;

/// Where PaddleOCR's model files are (Windows: the app's `resources/ocr-models`); omitted on a Mac (Vision).
#[napi]
pub fn init(models_dir: Option<String>) {
    sw_ocr_bridge::init(models_dir.map(Into::into));
}

pub struct ReadPage {
    png: Vec<u8>,
    words: Vec<String>,
}

impl Task for ReadPage {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<String> {
        sw_ocr_bridge::read_png(&self.png, &self.words).map_err(|e| Error::from_reason(e.to_string()))
    }

    fn resolve(&mut self, _env: Env, out: String) -> Result<String> {
        Ok(out)
    }
}

/// The page text of a PNG as JSON: `{engine, width, height, text, boxes}` (pixels, a box per char).
#[napi(ts_return_type = "Promise<string>")]
pub fn read_page(png: Buffer, words: Vec<String>) -> AsyncTask<ReadPage> {
    AsyncTask::new(ReadPage { png: png.to_vec(), words })
}

/// How far the read under way is: `[lines read, lines found]`, `[0, 0]` while they are looked for (and always with Vision).
#[napi]
pub fn read_progress() -> Vec<u32> {
    let (read, found) = sw_ocr_bridge::read_progress();
    vec![read, found]
}

pub struct FindPaper {
    img: Vec<u8>,
}

impl Task for FindPaper {
    type Output = String;
    type JsValue = String;

    fn compute(&mut self) -> Result<String> {
        sw_ocr_bridge::find_paper_bytes(&self.img).map_err(|e| Error::from_reason(e.to_string()))
    }

    fn resolve(&mut self, _env: Env, out: String) -> Result<String> {
        Ok(out)
    }
}

/// The paper's corners in a photo (JPEG or PNG, EXIF orientation applied) as JSON:
/// `{width, height, quad: [[x, y] × 4] | null}`, clockwise from the top-left, in the upright photo's pixels.
#[napi(ts_return_type = "Promise<string>")]
pub fn find_paper(img: Buffer) -> AsyncTask<FindPaper> {
    AsyncTask::new(FindPaper { img: img.to_vec() })
}

pub struct Flatten {
    img: Vec<u8>,
    quad: Vec<f64>,
    clean: bool,
    max_side: u32,
}

impl Task for Flatten {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Vec<u8>> {
        let q: [f32; 8] = self
            .quad
            .iter()
            .map(|&v| v as f32)
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| Error::from_reason(format!("failed: the corners are {} numbers, not 8", self.quad.len())))?;
        sw_ocr_bridge::flatten_bytes(&self.img, &q, self.clean, self.max_side).map_err(|e| Error::from_reason(e.to_string()))
    }

    fn resolve(&mut self, _env: Env, out: Vec<u8>) -> Result<Buffer> {
        Ok(out.into())
    }
}

/// The photo inside `quad` (x0, y0, .. x3, y3, clockwise from the top-left, upright pixels) warped flat, its long
/// side at most `maxSide`, as a JPEG; `clean` makes it black and white.
#[napi(ts_return_type = "Promise<Buffer>")]
pub fn flatten(img: Buffer, quad: Vec<f64>, clean: bool, max_side: u32) -> AsyncTask<Flatten> {
    AsyncTask::new(Flatten { img: img.to_vec(), quad, clean, max_side })
}

pub struct FlattenLook {
    img: Vec<u8>,
    quad: Vec<f64>,
    look: i32,
    bright: i32,
    contrast: i32,
    max_side: u32,
}

impl Task for FlattenLook {
    type Output = Vec<u8>;
    type JsValue = Buffer;

    fn compute(&mut self) -> Result<Vec<u8>> {
        let q: [f32; 8] = self
            .quad
            .iter()
            .map(|&v| v as f32)
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| Error::from_reason(format!("failed: the corners are {} numbers, not 8", self.quad.len())))?;
        let look = u8::try_from(self.look)
            .ok()
            .and_then(sw_ocr_bridge::Look::from_code)
            .ok_or_else(|| Error::from_reason(format!("failed: look {} is not 0 to 3", self.look)))?;
        let (bright, contrast) = (self.bright.clamp(-50, 50) as i8, self.contrast.clamp(-50, 50) as i8);
        sw_ocr_bridge::flatten_look_bytes(&self.img, &q, look, bright, contrast, self.max_side).map_err(|e| Error::from_reason(e.to_string()))
    }

    fn resolve(&mut self, _env: Env, out: Vec<u8>) -> Result<Buffer> {
        Ok(out.into())
    }
}

/// [`flatten`] with a look: 0 original, 1 colour, 2 grey, 3 black and white; `bright` and `contrast` are clamped to
/// -50..=50. A look outside 0..=3 rejects with `"failed: look N is not 0 to 3"`.
#[napi(ts_return_type = "Promise<Buffer>")]
pub fn flatten_look(img: Buffer, quad: Vec<f64>, look: i32, bright: i32, contrast: i32, max_side: u32) -> AsyncTask<FlattenLook> {
    AsyncTask::new(FlattenLook { img: img.to_vec(), quad, look, bright, contrast, max_side })
}
