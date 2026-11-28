//! Compare our renders with reference PNGs (e.g. pdf.js renders named <stem>-p<N>.png).
//!
//!   cargo run -p sw-render --example compare -- <ref dir> <scale> <file.pdf>...

use image::GrayImage;
use sw_render::RenderDoc;

fn shrink(g: &GrayImage, k: u32) -> GrayImage {
    GrayImage::from_fn(g.width() / k, g.height() / k, |x, y| {
        let s: u32 = (0..k * k).map(|i| g.get_pixel(x * k + i % k, y * k + i / k).0[0] as u32).sum();
        image::Luma([(s / (k * k)) as u8])
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (dir, scale) = (&args[1], args[2].parse::<f32>().unwrap());
    println!("{:<40} {:>10} {:>8} {:>8} {:>8}", "page", "size", "meanAbs", "px<=16", "4x<=16");
    for f in &args[3..] {
        let doc = RenderDoc::open(std::fs::read(f).unwrap()).unwrap();
        let stem = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().to_string();
        for i in 0..doc.page_count() {
            let Ok(r) = image::open(format!("{dir}/{stem}-p{}.png", i + 1)) else { continue };
            let r = r.to_luma8();
            let o = image::DynamicImage::ImageRgba8(doc.render(i, scale).unwrap()).to_luma8();
            let name = format!("{stem}-p{}", i + 1);
            if o.dimensions() != r.dimensions() {
                println!("{name:<40} size differs: ours {:?} ref {:?}", o.dimensions(), r.dimensions());
                continue;
            }
            let n = (o.width() * o.height()) as f64;
            let (mut sum, mut ok) = (0.0, 0.0);
            for (p, q) in o.pixels().zip(r.pixels()) {
                let d = (p.0[0] as f64 - q.0[0] as f64).abs();
                sum += d;
                if d <= 16.0 { ok += 1.0; }
            }
            let (a, b) = (shrink(&o, 4), shrink(&r, 4));
            let c = a.pixels().zip(b.pixels()).filter(|(p, q)| (p.0[0] as i32 - q.0[0] as i32).abs() <= 16).count() as f64 / (a.width() * a.height()) as f64;
            println!("{name:<40} {:>4}x{:<5} {:>8.2} {:>7.2}% {:>7.2}%", o.width(), o.height(), sum / n, ok / n * 100.0, c * 100.0);
        }
    }
}
