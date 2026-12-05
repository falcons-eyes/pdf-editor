//! `cargo run -p sw-ocr --example ocr -- <image> [--engine paddle|vision]`: read an image, print JSON lines.
//! Vision needs `--features vision` on macOS; paddle is in the default features.

use sw_ocr::{OcrEngine, OcrRequest};

fn fail(code: i32, msg: impl std::fmt::Display) -> ! {
    eprintln!("ocr: {msg}");
    std::process::exit(code);
}

fn engine(which: &str) -> sw_ocr::Result<Box<dyn OcrEngine>> {
    match which {
        #[cfg(feature = "paddle")]
        "paddle" => {
            let files = sw_ocr::paddle::models::ModelFiles::in_dir(&sw_ocr::paddle::models::ModelFiles::default_dir());
            Ok(Box::new(sw_ocr::paddle::PaddleEngine::load(&files, Default::default())?))
        }
        #[cfg(all(target_vendor = "apple", feature = "vision"))]
        "vision" => Ok(Box::new(sw_ocr::vision::VisionEngine::new()?)),
        _ if matches!(which, "paddle" | "vision") => fail(2, format_args!("engine {which} is not in this build (cargo run --features {which})")),
        other => fail(2, format_args!("unknown engine {other} (paddle or vision)")),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let engine_at = args.iter().position(|a| a == "--engine");
    let Some(path) = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && Some(i.wrapping_sub(1)) != engine_at).map(|(_, a)| a) else {
        fail(2, "usage: ocr <image> [--engine paddle|vision]");
    };
    let which = engine_at.and_then(|i| args.get(i + 1)).map(String::as_str).unwrap_or("paddle");
    let img = image::open(path).unwrap_or_else(|e| fail(1, format_args!("{path}: {e}"))).to_rgba8();
    let engine = engine(which).unwrap_or_else(|e| fail(1, e));
    let t = std::time::Instant::now();
    let page = engine.read(&OcrRequest { image: &img, roi: None, words: &[] }).unwrap_or_else(|e| fail(1, e));
    let lines: Vec<_> = page.lines.iter().map(|l| serde_json::json!({ "text": l.text, "conf": l.conf, "quad": l.quad })).collect();
    let out = serde_json::json!({ "engine": page.engine, "ms": t.elapsed().as_millis() as u64, "lines": lines, "text": page.to_page_text(1.0).text });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
