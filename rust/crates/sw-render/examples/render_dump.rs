//! Render every page of a PDF to PNG and print its text runs, hidden text findings and fingerprint.
//!
//!   cargo run -p sw-render --release --example render_dump -- <file.pdf> <out dir> [scale] [--quiet]

use std::time::Instant;
use sw_render::RenderDoc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (Some(file), Some(out)) = (args.get(1), args.get(2)) else {
        eprintln!("usage: render_dump <file.pdf> <out dir> [scale] [--quiet]");
        std::process::exit(2);
    };
    let scale: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let quiet = args.iter().any(|a| a == "--quiet");
    let bytes = std::fs::read(file).unwrap();
    let stem = std::path::Path::new(file).file_stem().unwrap().to_string_lossy().to_string();
    std::fs::create_dir_all(out).unwrap();
    let t = Instant::now();
    let doc = RenderDoc::open(bytes).unwrap();
    println!("{stem}: {} pages, opened in {:?}", doc.page_count(), t.elapsed());
    for i in 0..doc.page_count() {
        let t = Instant::now();
        let img = doc.render(i, scale).unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let path = format!("{out}/{stem}-p{}.png", i + 1);
        img.save(&path).unwrap();
        println!("  page {} {}x{} px in {ms:.1} ms -> {path}", i + 1, img.width(), img.height());
        if !quiet {
            for r in doc.text_runs(i).unwrap() {
                println!(
                    "    [{:>6.1} {:>6.1} {:>6.1} {:>6.1}] view [{:>6.1} {:>6.1}] size {:.1} mode {} fill {:?} a {:.2} {:?}",
                    r.bbox[0], r.bbox[1], r.bbox[2], r.bbox[3], r.view_bbox[0], r.view_bbox[1], r.size, r.mode, r.fill, r.fill_alpha, r.text
                );
            }
        }
    }
    println!("  hidden: {}", serde_json::to_string(&doc.hidden_text()).unwrap());
    println!("  fp: {}", serde_json::to_string(&doc.fingerprint()).unwrap());
}
