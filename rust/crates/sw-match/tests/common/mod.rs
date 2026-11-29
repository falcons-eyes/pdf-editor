//! Made-up documents for the sw-match tests: pages drawn with IBM Plex Sans KR, PDFs made of those pages,
//! and phone-photo versions of them.
#![allow(dead_code)]

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};

pub fn font() -> FontVec {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/fonts/IBMPlexSansKR-Regular.ttf");
    FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap()
}

pub fn draw(img: &mut RgbaImage, f: &FontVec, text: &str, px: f32, x: f32, y: f32, ink: [u8; 3]) {
    let sf = f.as_scaled(PxScale::from(px));
    let base = y + sf.ascent();
    let mut cx = x;
    let mut prev = None;
    for c in text.chars() {
        let id = sf.glyph_id(c);
        if let Some(p) = prev {
            cx += sf.kern(p, id);
        }
        if let Some(o) = f.outline_glyph(id.with_scale_and_position(PxScale::from(px), point(cx, base))) {
            let b = o.px_bounds();
            o.draw(|gx, gy, v| {
                let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px_ >= 0 && py_ >= 0 && (px_ as u32) < img.width() && (py_ as u32) < img.height() {
                    let p = img.get_pixel_mut(px_ as u32, py_ as u32);
                    for k in 0..3 {
                        p[k] = (p[k] as f32 * (1.0 - v) + ink[k] as f32 * v) as u8;
                    }
                }
            });
        }
        cx += sf.h_advance(id);
        prev = Some(id);
    }
}

pub const W: u32 = 1240;
pub const H: u32 = 1754;

/// An A4 page at 150 dpi with `lines` from the top, 32 px text, 90 px apart.
pub fn page(lines: &[&str]) -> RgbaImage {
    let f = font();
    let mut img = RgbaImage::from_pixel(W, H, Rgba([255, 255, 255, 255]));
    for (i, t) in lines.iter().enumerate() {
        draw(&mut img, &f, t, 32.0, 120.0, 150.0 + 90.0 * i as f32, [20, 20, 20]);
    }
    img
}

/// A one-page A4 PDF whose page is `img`.
pub fn image_pdf(img: &RgbaImage) -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let rgb: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut doc = Document::with_version("1.7");
    let im = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => img.width() as i64, "Height" => img.height() as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        rgb,
    ));
    let c = doc.add_object(Stream::new(dictionary! {}, b"q 595 0 0 842 0 0 cm /Im1 Do Q".to_vec()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c,
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => im } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// A phone photo of `img`: on a desk, turned `deg`, blurred by `sigma`, saved as JPEG `q`.
pub fn photo(img: &RgbaImage, deg: f32, sigma: f32, q: u8) -> RgbaImage {
    let m = 80;
    let desk = Rgba([110, 92, 76, 255]);
    let mut big = RgbaImage::from_pixel(img.width() + 2 * m, img.height() + 2 * m, desk);
    image::imageops::overlay(&mut big, img, m as i64, m as i64);
    let rot = imageproc::geometric_transformations::rotate_about_center(&big, deg.to_radians(), imageproc::geometric_transformations::Interpolation::Bilinear, imageproc::geometric_transformations::Border::Constant(desk));
    let blurred = if sigma > 0.0 { imageproc::filter::gaussian_blur_f32(&rot, sigma) } else { rot };
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, q).encode_image(&image::DynamicImage::ImageRgba8(blurred).to_rgb8()).unwrap();
    image::load_from_memory(&jpeg).unwrap().to_rgba8()
}

#[cfg(feature = "paddle-rec")]
pub fn paddle() -> sw_ocr::paddle::PaddleEngine {
    use sw_ocr::paddle::models::ModelFiles;
    sw_ocr::paddle::PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), Default::default()).unwrap()
}

pub const LEASE: &[&str] = &[
    "부동산 임대차 계약서",
    "임대인 김하늘 임차인 이도윤",
    "소재지 서울특별시 종로구 세종대로 12",
    "보증금 30,000,000원",
    "월세 500,000원 매월 25일 지급",
    "임차인은 계약 기간 중 해지할 수 있다",
    "계약일 2026년 11월 29일",
];

/// A pen signature: a thick dark-blue scribble around (x, y).
pub fn pen(img: &mut RgbaImage, x: f32, y: f32) {
    for t in 0..400 {
        let a = t as f32 / 400.0 * std::f32::consts::TAU * 2.0;
        let (px, py) = (x + 140.0 * (t as f32 / 400.0) + 25.0 * a.sin(), y + 30.0 * (a * 1.5).cos());
        for dy in -2..=2 {
            for dx in -2..=2 {
                let (u, v) = ((px as i32 + dx) as u32, (py as i32 + dy) as u32);
                if u < img.width() && v < img.height() {
                    img.put_pixel(u, v, Rgba([30, 40, 110, 255]));
                }
            }
        }
    }
}

/// A red stamp: a ring with a filled centre mark at (cx, cy).
pub fn stamp(img: &mut RgbaImage, cx: f32, cy: f32) {
    for y in 0..img.height() {
        for x in 0..img.width() {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if (d > 48.0 && d < 58.0) || d < 14.0 {
                img.put_pixel(x, y, Rgba([210, 35, 40, 255]));
            }
        }
    }
}
