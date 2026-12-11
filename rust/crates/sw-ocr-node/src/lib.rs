//! `sw_ocr.node` for the desktop app (desktop/src/main.js, channel `pdfe:ocr`): `init(modelsDir?)` and
//! `readPage(png, words) -> Promise<string>` (the JSON of [`sw_ocr_bridge::read_png`]). The read runs on libuv's
//! thread pool, so Electron's main thread never waits on it; a failure rejects with `"<code>: <message>"`.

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
