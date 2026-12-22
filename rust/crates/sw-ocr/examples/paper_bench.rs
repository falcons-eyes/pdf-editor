//! `paper_bench <photos.txt> <threads> [--stored]`: the paper finder on photos, one path a line, as the
//! apps call it. One JSON line a photo, in order: `still` is the answer for a photo (as `sw_ocr_bridge::find_paper_bytes`:
//! the copy at its work size, turned upright by EXIF, then `find_paper_in_work`), `live` the answer for a camera frame of
//! the same picture (long side 1280, 4:2:0, `sw_ocr::live::look`); corners in shares of the upright photo. `ms` is the
//! still answer without decoding (`copy_ms` of it is the small copy), `live_ms` the live one. `sure` and `share` are the
//! mean certainty and the size of the largest area the network marked, before the finder's own limits, `areas` the
//! sizes of all of them (over 0.5 % of the photo), `reordered` the still answer with [`types::order`] below, `corners` how sure the network is of the corner nearest each found one.
//! `--stored` leaves the EXIF turn out, for labels made on the stored pixels.
use image::{metadata::Orientation, DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;
use sw_ocr::{live, rectify, Quad};
use tract_onnx::prelude::*;

/// The finder's own source once more, with another way to put the corners in order: what the answer would be if
/// `types::order`, which can name one corner twice on a sheet turned by about 45 degrees, went round the middle instead.
#[path = "../src/paper.rs"]
#[allow(dead_code)]
mod paper;
mod types {
    pub fn order(q: crate::Quad) -> crate::Quad {
        let m = [0, 1].map(|k| q.iter().map(|p| p[k]).sum::<f32>() / 4.0);
        let mut q = q;
        q.sort_by(|a, b| (a[1] - m[1]).atan2(a[0] - m[0]).total_cmp(&(b[1] - m[1]).atan2(b[0] - m[0])));
        let first = (0..4).min_by(|&a, &b| (q[a][0] + q[a][1]).total_cmp(&(q[b][0] + q[b][1]))).unwrap();
        q.rotate_left(first);
        q
    }
}

const IN: usize = 256;
const OUT: usize = 128;
type Net = Arc<TypedRunnableModel>;

fn net() -> Net {
    let m = tract_onnx::onnx().model_for_read(&mut &include_bytes!("../assets/paper.onnx")[..]).unwrap();
    m.with_input_fact(0, f32::fact([1, 3, IN, IN]).into()).unwrap().into_optimized().unwrap().into_runnable().unwrap()
}

/// The largest area's mean certainty, all areas' shares (largest first), and the corner map.
fn maps(net: &Net, work: &RgbaImage) -> (f32, Vec<f32>, Vec<f32>) {
    let small = image::imageops::resize(work, IN as u32, IN as u32, image::imageops::FilterType::Triangle);
    let mut x = vec![0f32; 3 * IN * IN];
    for (i, p) in small.pixels().enumerate() {
        for c in 0..3 {
            x[c * IN * IN + i] = p[c] as f32 / 255.0;
        }
    }
    let out = net.run(tvec!(Tensor::from_shape(&[1, 3, IN, IN], &x).unwrap().into())).unwrap();
    let v: Vec<f32> = out[0].to_plain_array_view::<f32>().unwrap().iter().copied().collect();
    let (area, corner) = v.split_at(OUT * OUT);
    let mut seen = vec![false; area.len()];
    let mut all: Vec<(usize, f32)> = Vec::new();
    for s in 0..area.len() {
        if seen[s] || area[s] <= 0.5 {
            continue;
        }
        seen[s] = true;
        let (mut cells, mut i) = (vec![s], 0);
        while i < cells.len() {
            let c = cells[i];
            i += 1;
            let (x, y) = (c % OUT, c / OUT);
            for (ok, n) in [(x > 0, c.wrapping_sub(1)), (x + 1 < OUT, c + 1), (y > 0, c.wrapping_sub(OUT)), (y + 1 < OUT, c + OUT)] {
                if ok && !seen[n] && area[n] > 0.5 {
                    seen[n] = true;
                    cells.push(n);
                }
            }
        }
        all.push((cells.len(), cells.iter().map(|&c| area[c]).sum::<f32>() / cells.len() as f32));
    }
    all.sort_by_key(|a| std::cmp::Reverse(a.0));
    let shares = all.iter().map(|a| a.0 as f32 / (OUT * OUT) as f32).filter(|&s| s > 0.005).collect();
    (all.first().map_or(0.0, |a| a.1), shares, corner.to_vec())
}

fn frame(img: &RgbaImage) -> Option<live::Seen> {
    let (w, h) = (img.width() as usize & !1, img.height() as usize & !1);
    let (mut y, mut uv) = (vec![0u8; w * h], vec![128u8; w * h / 2]);
    for (px, py, p) in img.enumerate_pixels() {
        let (px, py) = (px as usize, py as usize);
        if px >= w || py >= h {
            continue;
        }
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        y[py * w + px] = (0.299 * r + 0.587 * g + 0.114 * b) as u8;
        if px % 2 == 0 && py % 2 == 0 {
            uv[py / 2 * w + px] = (128.0 - 0.169 * r - 0.331 * g + 0.5 * b) as u8;
            uv[py / 2 * w + px + 1] = (128.0 + 0.5 * r - 0.419 * g - 0.081 * b) as u8;
        }
    }
    live::look(&live::Frame { y: &y, u: &uv, v: &uv[1..], w, h, y_stride: w, uv_stride: w, uv_step: 2, turns: 0 })
}

fn one(net: &Net, path: &str, stored: bool) -> Option<serde_json::Value> {
    let mut dec = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let turn = if stored { Orientation::NoTransforms } else { dec.orientation().unwrap_or(Orientation::NoTransforms) };
    let img = DynamicImage::from_decoder(dec).ok()?;
    let turns = matches!(turn, Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH);
    let (w, h) = if turns { (img.height(), img.width()) } else { (img.width(), img.height()) };
    let t = Instant::now();
    let (_, sw, sh) = rectify::work_size(w, h);
    let (tw, th) = if turns { (sh, sw) } else { (sw, sh) };
    let mut small = img.resize_exact(tw, th, image::imageops::FilterType::Triangle);
    small.apply_orientation(turn);
    let small = small.into_rgba8();
    let copy_ms = t.elapsed().as_secs_f64() * 1e3;
    let still = rectify::find_paper_in_work(&small).map(|q| q.map(|p| [p[0] / sw as f32, p[1] / sh as f32]));
    let ms = t.elapsed().as_secs_f64() * 1e3;
    let mut view = img.resize(1280, 1280, image::imageops::FilterType::Triangle);
    view.apply_orientation(turn);
    let view = view.into_rgba8();
    let t = Instant::now();
    let seen = frame(&view)?;
    let live_ms = t.elapsed().as_secs_f64() * 1e3;
    let (sure, areas, corner) = maps(net, &small);
    let near = |q: Quad| q.map(|p| {
        (0..OUT * OUT).filter(|i| {
            let (x, y) = ((i % OUT) as f32 + 0.5 - p[0] * OUT as f32, (i / OUT) as f32 + 0.5 - p[1] * OUT as f32);
            x * x + y * y < 9.0
        }).map(|i| corner[i]).fold(0.0, f32::max)
    });
    let turned_right = paper::find(&small).map(|q| q.map(|p| [p[0] / sw as f32, p[1] / sh as f32]));
    Some(serde_json::json!({"w": w, "h": h, "turned": turn != Orientation::NoTransforms, "still": still, "live": seen.quad, "reordered": turned_right, "light": seen.light, "ms": ms,
        "copy_ms": copy_ms, "live_ms": live_ms, "sure": sure, "share": areas.first().copied().unwrap_or(0.0), "areas": areas, "corners": still.map(near)}))
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let stored = a.iter().any(|a| a == "--stored");
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let paths: Vec<&str> = text.lines().collect();
    let net = net();
    // the finder loads its own network on first use: not part of a photo's time
    let _ = rectify::find_paper(&RgbaImage::new(64, 64));
    let next = AtomicUsize::new(0);
    let out = std::sync::Mutex::new(vec![serde_json::Value::Null; paths.len()]);
    std::thread::scope(|s| {
        for _ in 0..a[2].parse::<usize>().unwrap() {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(p) = paths.get(i) else { break };
                if let Some(v) = one(&net, p, stored) {
                    out.lock().unwrap()[i] = v;
                }
            });
        }
    });
    for v in out.into_inner().unwrap() {
        println!("{v}");
    }
}
