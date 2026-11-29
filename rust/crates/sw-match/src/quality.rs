//! How good a photo is to read: blur (variance of the Laplacian on a 1000 px copy), glare (share of blown-out
//! pixels), and whether the paper runs off the frame on one to three sides (all four means a flat scan).

use image::RgbaImage;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Quality {
    pub blur: f32,
    pub glare: f32,
    pub cut: bool,
    /// "다시 찍으면 더 정확해요"
    pub retake: bool,
}

pub const BLUR_MIN: f32 = 60.0;
pub const GLARE_MAX: f32 = 0.08;

pub fn assess(img: &RgbaImage) -> Quality {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Quality { retake: true, ..Quality::default() };
    }
    let k = 1000.0 / w.max(h) as f32;
    let small = if k < 1.0 { image::imageops::resize(img, (w as f32 * k) as u32, (h as f32 * k) as u32, image::imageops::FilterType::Triangle) } else { img.clone() };
    let g = image::imageops::grayscale(&small);
    let lap = imageproc::filter::laplacian_filter(&g);
    let n = lap.pixels().len().max(1) as f32;
    let mean = lap.pixels().map(|p| p[0] as f32).sum::<f32>() / n;
    let blur = lap.pixels().map(|p| (p[0] as f32 - mean).powi(2)).sum::<f32>() / n;
    // blown-out pixels, measured only when the paper itself is not pure white (on a clean scan every
    // background pixel is 255 and glare cannot be told apart)
    let mut hist = [0usize; 256];
    for p in g.pixels() {
        hist[p[0] as usize] += 1;
    }
    let total = g.pixels().len().max(1);
    let (mut acc, mut p90) = (0, 255);
    for (v, c) in hist.iter().enumerate() {
        acc += c;
        if acc as f32 >= 0.9 * total as f32 {
            p90 = v;
            break;
        }
    }
    let glare = if p90 >= 250 { 0.0 } else { img.pixels().filter(|p| p[0] >= 250 && p[1] >= 250 && p[2] >= 250).count() as f32 / (w * h) as f32 };
    // paper along an edge: more than 30% of that edge's pixels bright
    let (gw, gh) = g.dimensions();
    let bright = |pts: &mut dyn Iterator<Item = (u32, u32)>| {
        let v: Vec<bool> = pts.map(|(x, y)| g.get_pixel(x, y)[0] > 200).collect();
        v.iter().filter(|b| **b).count() as f32 > 0.3 * v.len() as f32
    };
    let edges = [
        bright(&mut (0..gw).map(|x| (x, 0))),
        bright(&mut (0..gw).map(|x| (x, gh - 1))),
        bright(&mut (0..gh).map(|y| (0, y))),
        bright(&mut (0..gh).map(|y| (gw - 1, y))),
    ];
    let n_edges = edges.iter().filter(|b| **b).count();
    let cut = (1..=3).contains(&n_edges);
    Quality { blur, glare, cut, retake: blur < BLUR_MIN || glare > GLARE_MAX || cut }
}
