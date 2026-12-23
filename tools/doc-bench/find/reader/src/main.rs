//! Pages read exactly as the app's bridge reads them (`read_image_with`: `run_photo`, number candidates, re-reads
//! spliced in), with the engine named on the command line: `doc-bench-reader vision|paddle`.
//! In: one image path a line. Out: one JSON line each, { text, boxes } or { error }.
use std::io::{BufRead, Write};
use sw_ocr::{paddle, vision, OcrEngine};

fn main() {
    let kind = std::env::args().nth(1).unwrap_or_default();
    let e: Box<dyn OcrEngine> = if kind == "paddle" {
        Box::new(paddle::PaddleEngine::load(&paddle::models::ModelFiles::in_dir(&paddle::models::ModelFiles::default_dir()), Default::default()).expect("models"))
    } else {
        Box::new(vision::VisionEngine::new().expect("vision"))
    };
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<serde_json::Value, String> {
            let img = image::open(line.trim()).map_err(|e| e.to_string())?.to_rgba8();
            let t = sw_ocr_bridge::read_image_with(e.as_ref(), &img, &[]).map_err(|e| e.to_string())?;
            let boxes: Vec<_> = t.boxes.iter().map(|b| b.map(|q| q.quad.iter().flatten().copied().collect::<Vec<f32>>())).collect();
            Ok(serde_json::json!({ "text": t.text, "boxes": boxes }))
        }));
        let v = match r { Ok(Ok(v)) => v, Ok(Err(e)) => serde_json::json!({ "error": e }), Err(_) => serde_json::json!({ "error": "panic" }) };
        writeln!(out, "{v}").and_then(|_| out.flush()).expect("stdout");
    }
}
