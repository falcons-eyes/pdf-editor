//! `paper_label_fix <in.csv> <out.csv>`: some datasets' corners were marked on the photo as the camera showed it (turned
//! by its EXIF orientation) while the file stores it unturned. For each photo try the corners as given and turned
//! 90° either way, and keep the reading whose outline lies on edges in the photo (Sobel on an 800 px copy).
//! Photos where no reading lies on edges well (under 0.5), or two readings do about as well, are left out.
use image::GrayImage;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut out = String::new();
    let (mut kept, mut turned, mut dropped) = (0, 0, 0);
    for l in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let f: Vec<&str> = l.split(',').collect();
        let img = image::open(f[0]).unwrap().into_luma8();
        let (w, h) = (img.width() as f32, img.height() as f32);
        let k = 800.0 / w.max(h);
        let small: GrayImage = image::imageops::resize(&img, (w * k) as u32, (h * k) as u32, image::imageops::FilterType::Triangle);
        let small = imageproc::filter::gaussian_blur_f32(&small, 1.0);
        let (gx, gy) = (imageproc::gradients::horizontal_sobel(&small), imageproc::gradients::vertical_sobel(&small));
        let v: Vec<f32> = f[1..9].iter().map(|s| s.parse().unwrap()).collect();
        let pts: Vec<[f32; 2]> = (0..4).map(|i| [v[2 * i], v[2 * i + 1]]).collect();
        let readings: [(&str, Vec<[f32; 2]>); 3] = [
            ("as given", pts.clone()),
            ("cw", pts.iter().map(|p| [p[1], h - p[0]]).collect()),
            ("ccw", pts.iter().map(|p| [w - p[1], p[0]]).collect()),
        ];
        let support = |q: &Vec<[f32; 2]>| -> f32 {
            let mut hits = 0;
            let mut n = 0;
            for i in 0..4 {
                let (p, r) = ([q[i][0] * k, q[i][1] * k], [q[(i + 1) % 4][0] * k, q[(i + 1) % 4][1] * k]);
                let len = ((r[0] - p[0]).powi(2) + (r[1] - p[1]).powi(2)).sqrt();
                if len < 4.0 {
                    return 0.0;
                }
                let (u, nn) = ([(r[0] - p[0]) / len, (r[1] - p[1]) / len], [-(r[1] - p[1]) / len, (r[0] - p[0]) / len]);
                let mut t = 0.1 * len;
                while t < 0.9 * len {
                    n += 1;
                    let mut best = 0.0f32;
                    for d in -4..=4 {
                        let (x, y) = ((p[0] + u[0] * t + nn[0] * d as f32).round() as i64, (p[1] + u[1] * t + nn[1] * d as f32).round() as i64);
                        if x < 1 || y < 1 || x >= small.width() as i64 - 1 || y >= small.height() as i64 - 1 {
                            continue;
                        }
                        let g = (gx.get_pixel(x as u32, y as u32)[0] as f32 * nn[0] + gy.get_pixel(x as u32, y as u32)[0] as f32 * nn[1]).abs();
                        best = best.max(g);
                    }
                    if best >= 36.0 {
                        hits += 1;
                    }
                    t += 2.0;
                }
            }
            hits as f32 / n.max(1) as f32
        };
        let mut s: Vec<(f32, &str, &Vec<[f32; 2]>)> = readings.iter().filter(|(_, q)| q.iter().all(|p| p[0] >= -0.02 * w && p[1] >= -0.02 * h && p[0] <= 1.02 * w && p[1] <= 1.02 * h)).map(|(n, q)| (support(q), *n, q)).collect();
        s.sort_by(|a, b| b.0.total_cmp(&a.0));
        let ok = !s.is_empty() && s[0].0 >= 0.5 && (s.len() == 1 || s[0].0 - s[1].0 >= 0.15);
        if !ok {
            dropped += 1;
            continue;
        }
        if s[0].1 != "as given" {
            turned += 1;
        }
        kept += 1;
        out.push_str(&format!("{},{}\n", f[0], s[0].2.iter().map(|p| format!("{:.1},{:.1}", p[0], p[1])).collect::<Vec<_>>().join(",")));
    }
    std::fs::write(&a[2], out).unwrap();
    eprintln!("kept {kept} (turned {turned}), left out {dropped}");
}
