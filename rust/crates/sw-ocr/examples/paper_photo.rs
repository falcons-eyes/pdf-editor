//! `cargo run -p sw-ocr --example paper_photo -- <out.jpg>`: the scan tests' sample photo, an A4 sheet of Korean
//! and English text at an angle on a wooden desk, 3000×4000 like a phone's, EXIF orientation 1. Prints the sheet's
//! true corners (clockwise from its top-left) as JSON.

#[path = "../tests/common/mod.rs"]
mod common;

use common::paper::{photo, place, sheet, Desk};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageEncoder};

/// EXIF (a little-endian TIFF block) with one tag: orientation 1 (upright).
fn exif_upright() -> Vec<u8> {
    let mut v = b"II*\0\x08\0\0\0".to_vec();
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&0x0112u16.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&1u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(&0u32.to_le_bytes());
    v
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("usage: paper_photo <out.jpg>");
        std::process::exit(2);
    });
    let a4 = 297.0 / 210.0;
    let dst = place(1530.0, 2040.0, 2050.0, 2050.0 * a4, -6.0, 0.07);
    let img = photo(&sheet(1680, 2376), dst, 3000, 4000, Desk::Wood, 2026);
    let rgb = DynamicImage::ImageRgba8(img).to_rgb8();
    let mut bytes = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut bytes, 72);
    enc.set_exif_metadata(exif_upright()).unwrap();
    enc.write_image(&rgb, rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8).unwrap();
    std::fs::write(&out, &bytes).unwrap();
    let corners: Vec<String> = dst.iter().map(|p| format!("[{:.1},{:.1}]", p[0], p[1])).collect();
    println!("{{\"file\":\"{out}\",\"bytes\":{},\"width\":3000,\"height\":4000,\"quad\":[{}]}}", bytes.len(), corners.join(","));
}
