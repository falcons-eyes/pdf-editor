//! Library pictures: drawn signatures (the pad's strokes, as `strokePath` and `#pad-save` draw them), imported
//! images (`makeAssetFromSource`: at most 2400 px, transparency and light-border detection, PNG or JPEG).

use image::{DynamicImage, ImageEncoder, RgbaImage};

/// The page's `ASSET_MAX_SIDE`.
pub const ASSET_MAX_SIDE: u32 = 2400;

#[derive(Debug, Clone, Copy)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
    /// ms
    pub t: f64,
}

#[derive(Debug, Clone)]
pub struct Stroke {
    pub pts: Vec<Pt>,
    pub color: [u8; 3],
    /// base width in pad pixels (thin 1.6, medium 2.6, bold 4)
    pub width: f32,
}

pub const WEIGHTS: [f32; 3] = [1.6, 2.6, 4.0];
pub const INKS: [&str; 3] = ["#111318", "#1d3fb8", "#c62a22"];

pub struct NewImage {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub w: u32,
    pub h: u32,
    pub has_alpha: bool,
    pub auto_remove_bg: bool,
}

/// The pad's strokes as a transparent picture, 3× the pad's pixels with an 8 px margin (`#pad-save`).
pub fn raster_strokes(strokes: &[Stroke]) -> Option<RgbaImage> {
    let pts: Vec<&Pt> = strokes.iter().flat_map(|s| s.pts.iter()).collect();
    if pts.is_empty() {
        return None;
    }
    let (m, scale) = (8.0f32, 3.0f32);
    let min_x = pts.iter().map(|p| p.x).fold(f32::MAX, f32::min) - m;
    let min_y = pts.iter().map(|p| p.y).fold(f32::MAX, f32::min) - m;
    let max_x = pts.iter().map(|p| p.x).fold(f32::MIN, f32::max) + m;
    let max_y = pts.iter().map(|p| p.y).fold(f32::MIN, f32::max) + m;
    let (w, h) = (((max_x - min_x) * scale).ceil() as u32, ((max_y - min_y) * scale).ceil() as u32);
    let mut pm = tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    let tf = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, -min_x * scale, -min_y * scale);
    for s in strokes {
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(s.color[0], s.color[1], s.color[2], 255);
        paint.anti_alias = true;
        if s.pts.len() == 1 {
            let p = s.pts[0];
            if let Some(path) = tiny_skia::PathBuilder::from_circle(p.x, p.y, s.width * 0.6) {
                pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, tf, None);
            }
            continue;
        }
        for i in 1..s.pts.len() {
            let (a, b) = (s.pts[i - 1], s.pts[i]);
            let v = ((b.x - a.x).hypot(b.y - a.y) as f64 / (b.t - a.t).max(1.0)) as f32;
            let lw = s.width * (1.35 - v * 0.35).clamp(0.55, 1.35);
            let m0 = if i > 1 { ((s.pts[i - 2].x + a.x) / 2.0, (s.pts[i - 2].y + a.y) / 2.0) } else { (a.x, a.y) };
            let m1 = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.move_to(m0.0, m0.1);
            pb.quad_to(a.x, a.y, m1.0, m1.1);
            if let Some(path) = pb.finish() {
                let stroke = tiny_skia::Stroke { width: lw, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
                pm.stroke_path(&path, &paint, &stroke, tf, None);
            }
        }
    }
    // tiny-skia keeps premultiplied pixels
    let mut img = RgbaImage::new(pm.width(), pm.height());
    for (dst, src) in img.pixels_mut().zip(pm.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some(img)
}

/// SVG path commands for one stroke (the pad's live preview in Slint).
pub fn stroke_commands(s: &Stroke) -> String {
    let mut out = String::new();
    if s.pts.is_empty() {
        return out;
    }
    if s.pts.len() == 1 {
        let p = s.pts[0];
        return format!("M {} {} L {} {}", p.x, p.y, p.x + 0.1, p.y + 0.1);
    }
    out.push_str(&format!("M {} {}", s.pts[0].x, s.pts[0].y));
    for i in 1..s.pts.len() {
        let (a, b) = (s.pts[i - 1], s.pts[i]);
        out.push_str(&format!(" Q {} {} {} {}", a.x, a.y, (a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
    }
    let l = s.pts[s.pts.len() - 1];
    out.push_str(&format!(" L {} {}", l.x, l.y));
    out
}

/// Transparency and a light border, sampled as `makeAssetFromSource` does.
fn analyse(img: &RgbaImage) -> (bool, bool) {
    let (w, h) = img.dimensions();
    let step = ((w as f64 * h as f64 / 40000.0).sqrt().floor() as u32).max(1);
    let (mut transparent, mut samples, mut light, mut border) = (0u64, 0u64, 0u64, 0u64);
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = img.get_pixel(x, y).0;
            samples += 1;
            if p[3] < 250 {
                transparent += 1;
            }
            let (fx, fy) = (x as f64, y as f64);
            if fx < w as f64 * 0.06 || fx > w as f64 * 0.94 || fy < h as f64 * 0.06 || fy > h as f64 * 0.94 {
                border += 1;
                if p[0] > 200 && p[1] > 200 && p[2] > 200 {
                    light += 1;
                }
            }
            x += step;
        }
        y += step;
    }
    let has_alpha = transparent as f64 / samples.max(1) as f64 > 0.01;
    let auto = !has_alpha && border > 0 && light as f64 / border as f64 > 0.8;
    (has_alpha, auto)
}

/// A picture for the Library from RGBA pixels.
pub fn from_rgba(img: &RgbaImage) -> Result<NewImage, String> {
    let img = fit(DynamicImage::ImageRgba8(img.clone()));
    encode(&img)
}

/// A picture for the Library from a PNG or JPEG file's bytes.
pub fn from_encoded(bytes: &[u8]) -> Result<NewImage, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = fit(img);
    encode(&img)
}

fn fit(img: DynamicImage) -> RgbaImage {
    let (w, h) = (img.width(), img.height());
    let m = w.max(h);
    if m > ASSET_MAX_SIDE {
        let k = ASSET_MAX_SIDE as f64 / m as f64;
        let (nw, nh) = (((w as f64 * k).round() as u32).max(1), ((h as f64 * k).round() as u32).max(1));
        img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3).to_rgba8()
    } else {
        img.to_rgba8()
    }
}

fn encode(img: &RgbaImage) -> Result<NewImage, String> {
    let (has_alpha, auto_remove_bg) = analyse(img);
    let (w, h) = img.dimensions();
    let mut bytes = vec![];
    let mime = if has_alpha {
        image::codecs::png::PngEncoder::new(&mut bytes).write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
        "image/png"
    } else {
        let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 92).encode_image(&rgb).map_err(|e| e.to_string())?;
        "image/jpeg"
    };
    Ok(NewImage { bytes, mime, w, h, has_alpha, auto_remove_bg })
}
