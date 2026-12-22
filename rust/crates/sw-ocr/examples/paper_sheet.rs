//! `paper_sheet <manifest.csv> <fails.csv> <out.png> [skip]`: 16 misses from `paper_eval --fails` on a 4×4 sheet,
//! the true outline in green and the found one in red.
use image::{Rgba, RgbaImage};
use imageproc::drawing::draw_line_segment_mut;
fn quad(v: &[f32]) -> [[f32; 2]; 4] {
    [[v[0], v[1]], [v[2], v[3]], [v[4], v[5]], [v[6], v[7]]]
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let skip: usize = a.get(4).map(|s| s.parse().unwrap()).unwrap_or(0);
    let truth: std::collections::HashMap<String, Vec<f32>> = std::fs::read_to_string(&a[1]).unwrap().lines().map(|l| {
        let f: Vec<&str> = l.split(',').collect();
        (f[0].to_string(), f[1..9].iter().map(|s| s.parse().unwrap()).collect())
    }).collect();
    let fails: Vec<String> = std::fs::read_to_string(&a[2]).unwrap().lines().filter(|l| truth.contains_key(l.split(',').next().unwrap())).skip(skip).take(16).map(String::from).collect();
    let (cw, ch) = (400u32, 300u32);
    let mut sheet = RgbaImage::from_pixel(cw * 4, ch * 4, Rgba([0, 0, 0, 255]));
    for (i, l) in fails.iter().enumerate() {
        let f: Vec<&str> = l.split(',').collect();
        let img = image::open(f[0]).unwrap().into_rgba8();
        let k = (cw as f32 / img.width() as f32).min(ch as f32 / img.height() as f32);
        let mut t = image::imageops::resize(&img, (img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32, image::imageops::FilterType::Triangle);
        let mut draw = |q: [[f32; 2]; 4], c: Rgba<u8>| {
            for j in 0..4 {
                let (p, r) = (q[j], q[(j + 1) % 4]);
                for d in [-1.0, 0.0, 1.0] {
                    draw_line_segment_mut(&mut t, (p[0] * k + d, p[1] * k), (r[0] * k + d, r[1] * k), c);
                }
            }
        };
        draw(quad(&truth[f[0]]), Rgba([0, 255, 0, 255]));
        if f[2] != "none" {
            let v: Vec<f32> = f[2..10].iter().map(|s| s.parse().unwrap()).collect();
            draw(quad(&v), Rgba([255, 0, 0, 255]));
        }
        image::imageops::overlay(&mut sheet, &t, ((i as u32 % 4) * cw) as i64, ((i as u32 / 4) * ch) as i64);
        eprintln!("{i}: {} iou {}", f[0].rsplit('/').next().unwrap(), f[1]);
    }
    sheet.save(&a[3]).unwrap();
}
