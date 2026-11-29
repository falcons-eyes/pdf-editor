//! `cargo run -p sw-ocr --example ocr -- <image> [--engine paddle|vision]`: read an image, print JSON lines.

use sw_ocr::{OcrEngine, OcrRequest};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.iter().find(|a| !a.starts_with("--") && !matches!(a.as_str(), "paddle" | "vision")) else {
        eprintln!("usage: ocr <image> [--engine paddle|vision]");
        std::process::exit(2);
    };
    let which = args.iter().position(|a| a == "--engine").and_then(|i| args.get(i + 1)).map(String::as_str).unwrap_or("paddle");
    let img = image::open(path).unwrap_or_else(|e| panic!("{path}: {e}")).to_rgba8();
    let engine: Box<dyn OcrEngine> = match which {
        #[cfg(feature = "paddle")]
        "paddle" => {
            let files = sw_ocr::paddle::models::ModelFiles::in_dir(&sw_ocr::paddle::models::ModelFiles::default_dir());
            Box::new(sw_ocr::paddle::PaddleEngine::load(&files, Default::default()).expect("paddle models"))
        }
        other => panic!("engine {other} is not built in"),
    };
    let t = std::time::Instant::now();
    let page = engine.read(&OcrRequest { image: &img, roi: None, words: &[] }).expect("read");
    let lines: Vec<_> = page.lines.iter().map(|l| serde_json::json!({ "text": l.text, "conf": l.conf, "quad": l.quad })).collect();
    let out = serde_json::json!({ "engine": page.engine, "ms": t.elapsed().as_millis() as u64, "lines": lines, "text": page.to_page_text(1.0).text });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
