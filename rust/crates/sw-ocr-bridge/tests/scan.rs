//! Scanning with the camera: the paper's corners in a photo, and the photo flattened, as the apps call them
//! (JPEG or PNG bytes, EXIF orientation applied first). No OCR models needed.

#[path = "../../sw-ocr/tests/common/mod.rs"]
mod common;

use common::paper::{desk, photo, place, sheet, Desk};
use common::Quad;
use image::codecs::jpeg::JpegEncoder;
use image::{imageops, DynamicImage, ImageEncoder, Rgba, RgbaImage};
use serde_json::Value;
use sw_ocr::look::Look;
use sw_ocr_bridge::{find_paper_bytes, flatten_bytes, flatten_look_bytes};

const A4: f32 = 297.0 / 210.0;

/// EXIF (a little-endian TIFF block) with one tag: orientation `o`.
fn exif(o: u16) -> Vec<u8> {
    let mut v = b"II*\0\x08\0\0\0".to_vec();
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&0x0112u16.to_le_bytes());
    v.extend_from_slice(&3u16.to_le_bytes());
    v.extend_from_slice(&1u32.to_le_bytes());
    v.extend_from_slice(&o.to_le_bytes());
    v.extend_from_slice(&[0, 0]);
    v.extend_from_slice(&0u32.to_le_bytes());
    v
}

fn jpeg(img: &RgbaImage, orientation: Option<u16>) -> Vec<u8> {
    let rgb = DynamicImage::ImageRgba8(img.clone()).to_rgb8();
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, 90);
    if let Some(o) = orientation {
        enc.set_exif_metadata(exif(o)).unwrap();
    }
    enc.write_image(&rgb, rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8).unwrap();
    out
}

fn png(img: &RgbaImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// An A4 sheet on wood, upright, 1200×1600.
fn paper_photo() -> (RgbaImage, Quad) {
    let dst = place(600.0, 800.0, 800.0, 800.0 * A4, 6.0, 0.06);
    (photo(&sheet(600, 848), dst, 1200, 1600, Desk::Wood, 11), dst)
}

fn parse(json: &str) -> (u64, u64, Option<Quad>) {
    let v: Value = serde_json::from_str(json).unwrap();
    let quad = v["quad"].as_array().map(|a| {
        assert_eq!(a.len(), 4, "{json}");
        let mut q = [[0f32; 2]; 4];
        for (i, p) in a.iter().enumerate() {
            q[i] = [p[0].as_f64().unwrap() as f32, p[1].as_f64().unwrap() as f32];
        }
        q
    });
    (v["width"].as_u64().unwrap(), v["height"].as_u64().unwrap(), quad)
}

fn near(q: &Quad, truth: &Quad, tol: f32) {
    for (a, b) in q.iter().zip(truth) {
        assert!((a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol, "{q:?} vs {truth:?} (tol {tol})");
    }
}

fn flat8(q: &Quad) -> [f32; 8] {
    [q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1], q[3][0], q[3][1]]
}

#[test]
fn finds_the_paper_in_a_jpeg() {
    let (img, truth) = paper_photo();
    let (w, h, q) = parse(&find_paper_bytes(&jpeg(&img, None)).unwrap());
    assert_eq!((w, h), (1200, 1600));
    near(&q.expect("a quad"), &truth, 0.02 * 800.0);
}

#[test]
fn finds_the_paper_in_a_png() {
    let (img, truth) = paper_photo();
    let (_, _, q) = parse(&find_paper_bytes(&png(&img)).unwrap());
    near(&q.expect("a quad"), &truth, 0.02 * 800.0);
}

#[test]
fn exif_orientation_is_applied_first() {
    let (img, truth) = paper_photo();
    // stored sideways, as a phone held upright writes it: orientation 6 turns it a quarter clockwise to show
    let stored = imageops::rotate270(&img);
    let (w, h, q) = parse(&find_paper_bytes(&jpeg(&stored, Some(6))).unwrap());
    assert_eq!((w, h), (1200, 1600));
    near(&q.expect("a quad"), &truth, 0.02 * 800.0);
    // without the tag the same pixels are a landscape photo
    let (w, h, _) = parse(&find_paper_bytes(&jpeg(&stored, None)).unwrap());
    assert_eq!((w, h), (1600, 1200));
}

#[test]
fn flatten_is_upright_too() {
    // upright: 20 wide, 40 tall, dark on top
    let upright = RgbaImage::from_fn(20, 40, |_, y| if y < 20 { Rgba([20, 20, 20, 255]) } else { Rgba([240, 240, 240, 255]) });
    let bytes = jpeg(&imageops::rotate270(&upright), Some(6));
    let out = flatten_bytes(&bytes, &[0.0, 0.0, 20.0, 0.0, 20.0, 40.0, 0.0, 40.0], false, 2400).unwrap();
    let flat = image::load_from_memory(&out).unwrap().to_rgba8();
    assert_eq!(flat.dimensions(), (20, 40));
    assert!(flat.get_pixel(10, 5)[0] < 80, "{:?}", flat.get_pixel(10, 5));
    assert!(flat.get_pixel(10, 35)[0] > 180, "{:?}", flat.get_pixel(10, 35));
}

#[test]
fn flatten_gives_a_jpeg_of_the_sheet() {
    let (img, truth) = paper_photo();
    let out = flatten_bytes(&jpeg(&img, None), &flat8(&truth), false, 600).unwrap();
    assert_eq!(&out[..3], &[0xFF, 0xD8, 0xFF], "a JPEG");
    let flat = image::load_from_memory(&out).unwrap().to_rgba8();
    let (w, h) = flat.dimensions();
    assert_eq!(h, 600);
    assert!(w > 380 && w < 460, "{w}×{h}");
    // colour kept: the paper is off-white, not pure
    assert!(flat.pixels().any(|p| p[0] != p[2]));
}

#[test]
fn clean_gives_black_and_white() {
    let (img, truth) = paper_photo();
    let out = flatten_bytes(&jpeg(&img, None), &flat8(&truth), true, 600).unwrap();
    let flat = image::load_from_memory(&out).unwrap().to_luma8();
    let mid = flat.pixels().filter(|p| p[0] > 40 && p[0] < 215).count();
    assert!((mid as f32) < 0.05 * flat.len() as f32, "{mid} of {} pixels are grey", flat.len());
    assert!(flat.pixels().filter(|p| p[0] >= 215).count() as f32 > 0.6 * flat.len() as f32, "mostly paper");
}

#[test]
fn a_counter_clockwise_quad_is_not_mirrored() {
    let upright = RgbaImage::from_fn(40, 40, |x, _| if x < 20 { Rgba([20, 20, 20, 255]) } else { Rgba([240, 240, 240, 255]) });
    // top-left, bottom-left, bottom-right, top-right
    let out = flatten_bytes(&png(&upright), &[0.0, 0.0, 0.0, 40.0, 40.0, 40.0, 40.0, 0.0], false, 2400).unwrap();
    let flat = image::load_from_memory(&out).unwrap().to_rgba8();
    assert!(flat.get_pixel(5, 20)[0] < 80 && flat.get_pixel(35, 20)[0] > 180);
}

#[test]
fn no_paper_is_null() {
    let (w, h, q) = parse(&find_paper_bytes(&jpeg(&desk(800, 600, Desk::Grey, 12), None)).unwrap());
    assert_eq!((w, h), (800, 600));
    assert!(q.is_none());
}

/// A PNG that says it is `w`×`h` (then an empty data chunk): enough for the header, nothing to decode.
fn png_header(w: u32, h: u32) -> Vec<u8> {
    png_header_as(w, h, 8, 2)
}

/// [`png_header`] with its bit depth and colour type (2: RGB, 6: RGBA).
fn png_header_as(w: u32, h: u32, depth: u8, colour: u8) -> Vec<u8> {
    fn crc(data: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[depth, colour, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &[]);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[test]
fn absurd_inputs_fail_cleanly() {
    let small = png(&RgbaImage::from_pixel(40, 40, Rgba([255, 255, 255, 255])));
    let whole = [0.0, 0.0, 40.0, 0.0, 40.0, 40.0, 0.0, 40.0];
    let failed = |r: Result<Vec<u8>, sw_ocr_bridge::BridgeError>| {
        let e = r.unwrap_err();
        assert_eq!(e.code(), "failed", "{e}");
        assert!(e.to_string().starts_with("failed: "), "{e}");
        e.to_string()
    };
    assert_eq!(find_paper_bytes(&[]).unwrap_err().code(), "failed");
    assert_eq!(find_paper_bytes(b"not an image at all").unwrap_err().code(), "failed");
    failed(flatten_bytes(&[], &whole, false, 2400));
    failed(flatten_bytes(b"GIF89a", &whole, false, 2400));
    let mut nan = whole;
    nan[3] = f32::NAN;
    failed(flatten_bytes(&small, &nan, false, 2400));
    let mut inf = whole;
    inf[0] = f32::INFINITY;
    failed(flatten_bytes(&small, &inf, false, 2400));
    failed(flatten_bytes(&small, &whole, false, 0));
    failed(flatten_bytes(&small, &whole, false, 8001));
    // corners crossed (a bow tie), all in one spot, or far outside the photo
    failed(flatten_bytes(&small, &[0.0, 0.0, 40.0, 40.0, 40.0, 0.0, 0.0, 40.0], false, 2400));
    failed(flatten_bytes(&small, &[5.0; 8], false, 2400));
    failed(flatten_bytes(&small, &[0.0, 0.0, 1e7, 0.0, 1e7, 1e7, 0.0, 1e7], false, 2400));
    // 60 MP: refused from the header, before any pixels are decoded
    let huge = png_header(10_000, 6_000);
    let e = find_paper_bytes(&huge).unwrap_err().to_string();
    assert!(e.contains("too large"), "{e}");
    assert!(failed(flatten_bytes(&huge, &whole, false, 2400)).contains("too large"));
    // the largest side allowed still works
    assert!(flatten_bytes(&small, &whole, false, 8000).is_ok());
}

/// Corners set a little outside the sheet (a hurried drag, or found on the shadow) leave a strip of desk along the
/// edges. In the document look that strip must not become a thick black frame round the page; the text stays.
#[test]
fn clean_drops_the_desk_left_at_the_edges() {
    let (img, truth) = paper_photo();
    let c = [truth.iter().map(|p| p[0]).sum::<f32>() / 4.0, truth.iter().map(|p| p[1]).sum::<f32>() / 4.0];
    let wide = truth.map(|p| [c[0] + (p[0] - c[0]) * 1.04, c[1] + (p[1] - c[1]) * 1.04]);
    let out = flatten_bytes(&jpeg(&img, None), &flat8(&wide), true, 800).unwrap();
    let flat = image::load_from_memory(&out).unwrap().to_luma8();
    let (w, h) = flat.dimensions();
    let band = (w.min(h) as f32 * 0.012).ceil() as u32;
    let edge = |x: u32, y: u32| x < band || y < band || x >= w - band || y >= h - band;
    let (mut n, mut dark) = (0, 0);
    for (x, y, p) in flat.enumerate_pixels() {
        if edge(x, y) {
            n += 1;
            if p[0] < 128 {
                dark += 1;
            }
        }
    }
    assert!((dark as f32) < 0.02 * n as f32, "{dark} of {n} edge pixels are black: a frame round the page");
    let ink = flat.enumerate_pixels().filter(|(x, y, p)| !edge(*x, *y) && p[0] < 128).count();
    assert!(ink > 500, "the text inside stays ({ink} ink pixels)");
}

/// A 16-bit RGBA PNG at the pixel cap would decode to 400 MB, and the copies after it (turned upright, made RGBA) to
/// about 1 GB, twice a page on Android (find, then flatten). It is refused from the header, before any pixels are
/// decoded. An 8-bit RGBA one at the cap (200 MB) is still let through to the decoder.
#[test]
fn a_deep_png_at_the_cap_is_refused_before_decoding() {
    let whole = [0.0, 0.0, 40.0, 0.0, 40.0, 40.0, 0.0, 40.0];
    let deep = png_header_as(8192, 6400, 16, 6);
    let e = find_paper_bytes(&deep).unwrap_err();
    assert_eq!(e.code(), "failed", "{e}");
    assert!(e.to_string().contains("memory"), "{e}");
    let e = flatten_bytes(&deep, &whole, false, 2400).unwrap_err().to_string();
    assert!(e.contains("memory"), "{e}");
    // this one has no pixels: it fails in the decoder, not before it
    let e = find_paper_bytes(&png_header_as(8192, 6400, 8, 6)).unwrap_err().to_string();
    assert!(!e.contains("memory") && !e.contains("too large"), "{e}");
}

/// How the bridge read a photo before it was made lighter on memory: all of it decoded, turned upright, made RGBA.
/// Finding and flattening must give the same results as on that (the work is now done on the stored pixels, with the
/// corners mapped, and the corners found on a small copy).
fn upright_the_old_way(bytes: &[u8]) -> RgbaImage {
    use image::{ImageDecoder, ImageReader};
    let mut dec = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().unwrap().into_decoder().unwrap();
    let o = dec.orientation().unwrap();
    let mut img = DynamicImage::from_decoder(dec).unwrap();
    img.apply_orientation(o);
    img.to_rgba8()
}

#[test]
fn every_exif_orientation_finds_and_flattens_as_before() {
    let (img, _) = paper_photo();
    for o in 1..=8u16 {
        let bytes = jpeg(&img, Some(o));
        let up = upright_the_old_way(&bytes);
        let (w, h, q) = parse(&find_paper_bytes(&bytes).unwrap());
        assert_eq!((w, h), (up.width() as u64, up.height() as u64), "orientation {o}");
        let old = sw_ocr::rectify::find_paper(&up).expect("the old way finds the paper");
        near(&q.expect("a quad"), &old, 0.11);
        // flattened with those corners: the same page
        let out = flatten_bytes(&bytes, &flat8(&old), false, 700).unwrap();
        let new = image::load_from_memory(&out).unwrap().to_rgb8();
        let want = image::load_from_memory(&jpeg(&sw_ocr::rectify::flatten(&up, &old, 700), None)).unwrap().to_rgb8();
        assert_eq!(new.dimensions(), want.dimensions(), "orientation {o}");
        let diff: u64 = new.as_raw().iter().zip(want.as_raw()).map(|(a, b)| a.abs_diff(*b) as u64).sum();
        let mean = diff as f64 / new.as_raw().len() as f64;
        assert!(mean < 0.6, "orientation {o}: mean difference {mean}");
    }
}

/// Android's turn button relies on the corner order: corner 0 of the list is the page's top-left, whichever corner of
/// the photo it is. A list starting from the photo's top-right corner gives the page turned a quarter to the left.
#[test]
fn corner_zero_is_the_pages_top_left() {
    let page = turned_left(&flatten_bytes(&png(&quarters()), &[60.0, 0.0, 60.0, 30.0, 0.0, 30.0, 0.0, 0.0], false, 2400).unwrap());
    assert!(page, "the photo's top-right corner is the page's top-left");
}

/// Counter-clockwise corners are put clockwise without moving corner 0: the page is turned the same way, not mirrored.
#[test]
fn counter_clockwise_corners_keep_corner_zero() {
    // top-right, top-left, bottom-left, bottom-right
    let page = turned_left(&flatten_bytes(&png(&quarters()), &[60.0, 0.0, 0.0, 0.0, 0.0, 30.0, 60.0, 30.0], false, 2400).unwrap());
    assert!(page, "corner 0 (the photo's top-right) is still the page's top-left");
}

/// 60 wide, 30 tall: dark in the top-left quarter only.
fn quarters() -> RgbaImage {
    RgbaImage::from_fn(60, 30, |x, y| if x < 30 && y < 15 { Rgba([20, 20, 20, 255]) } else { Rgba([240, 240, 240, 255]) })
}

/// The flattened [`quarters`] turned a quarter to the left: 30 wide, 60 tall, dark in the bottom-left quarter only.
fn turned_left(jpeg: &[u8]) -> bool {
    let flat = image::load_from_memory(jpeg).unwrap().to_rgba8();
    assert_eq!(flat.dimensions(), (30, 60));
    let dark = |x, y| flat.get_pixel(x, y)[0] < 80;
    dark(7, 52) && !dark(7, 7) && !dark(22, 7) && !dark(22, 52)
}

#[test]
fn flatten_look_gray_comes_out_gray() {
    let (img, truth) = paper_photo();
    let out = flatten_look_bytes(&jpeg(&img, None), &flat8(&truth), Look::Gray, 0, 0, 600).unwrap();
    let flat = image::load_from_memory(&out).unwrap().to_rgb8();
    for p in flat.pixels() {
        assert!(p[0].abs_diff(p[1]) <= 2 && p[1].abs_diff(p[2]) <= 2, "{p:?}");
    }
}

#[test]
fn flatten_look_orig_equals_flatten_without_clean() {
    let (img, truth) = paper_photo();
    let bytes = jpeg(&img, None);
    let a = flatten_look_bytes(&bytes, &flat8(&truth), Look::Orig, 0, 0, 600).unwrap();
    assert_eq!(a, flatten_bytes(&bytes, &flat8(&truth), false, 600).unwrap());
}

#[test]
fn flatten_look_bw_equals_flatten_with_clean() {
    let (img, truth) = paper_photo();
    let bytes = jpeg(&img, None);
    let a = flatten_look_bytes(&bytes, &flat8(&truth), Look::Bw, 0, 0, 600).unwrap();
    assert_eq!(a, flatten_bytes(&bytes, &flat8(&truth), true, 600).unwrap());
}

#[test]
fn flatten_look_brighter_is_brighter() {
    let (img, truth) = paper_photo();
    let bytes = jpeg(&img, None);
    let mean = |bright: i8| {
        let out = flatten_look_bytes(&bytes, &flat8(&truth), Look::Orig, bright, 0, 600).unwrap();
        let l = image::load_from_memory(&out).unwrap().to_luma8();
        l.pixels().map(|p| p[0] as f64).sum::<f64>() / l.len() as f64
    };
    assert!(mean(40) > mean(0), "{} vs {}", mean(40), mean(0));
}
