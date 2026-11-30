//! The bridge end to end on this platform's engine (Vision on a Mac, PaddleOCR elsewhere).

#[path = "../../sw-ocr/tests/common/mod.rs"]
mod common;

use common::{draw, font, white, Quad};
use image::RgbaImage;
use serde_json::Value;

const PHONE: &str = "010-1234-5678";
const RRN: &str = "900101-1234567";

/// Two lines on a white 1600×600 page; returns the image and the phone number's glyph boxes.
fn number_page() -> (RgbaImage, Vec<Quad>) {
    let f = font();
    let mut img = white(1600, 600);
    let phone = draw(&mut img, &f, &format!("휴대폰 {PHONE}"), 40.0, 80.0, 120.0);
    draw(&mut img, &f, &format!("주민등록번호 {RRN}"), 40.0, 80.0, 320.0);
    let skip = "휴대폰 ".chars().count();
    (img, phone.glyphs[skip..].to_vec())
}

fn png(img: &RgbaImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn bounds(qs: &[Quad]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for q in qs {
        for p in q {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
    }
    b
}

fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let i = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0) * (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let area = |r: [f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    i / (area(a) + area(b) - i)
}

/// The boxes over `needle` in the bridge's JSON (by char index), or a panic naming what was read.
fn boxes_over(v: &Value, needle: &str) -> Vec<Quad> {
    let text = v["text"].as_str().unwrap();
    let at = text.find(needle).unwrap_or_else(|| panic!("{needle:?} not in {text:?}"));
    let s = text[..at].chars().count();
    v["boxes"].as_array().unwrap()[s..s + needle.chars().count()]
        .iter()
        .map(|b| {
            let b: Vec<f32> = b.as_array().expect("a box on every char of a number").iter().map(|x| x.as_f64().unwrap() as f32).collect();
            [[b[0], b[1]], [b[2], b[3]], [b[4], b[5]], [b[6], b[7]]]
        })
        .collect()
}

#[test]
fn reads_a_drawn_number_page() {
    let (img, _) = number_page();
    let v: Value = serde_json::from_str(&sw_ocr_bridge::read_png(&png(&img), &[]).unwrap()).unwrap();
    let text = v["text"].as_str().unwrap();
    assert_eq!(v["boxes"].as_array().unwrap().len(), text.chars().count());
    assert_eq!(boxes_over(&v, PHONE).len(), PHONE.len());
    assert_eq!(boxes_over(&v, RRN).len(), RRN.len());
    assert_eq!((v["width"].as_u64(), v["height"].as_u64()), (Some(1600), Some(600)));
}

#[test]
fn sideways_number_boxes_land_on_the_drawn_number() {
    let (img, glyphs) = number_page();
    let turned = imageproc::geometric_transformations::rotate90(&img); // clockwise: (x, y) -> (h - 1 - y, x)
    let h = img.height() as f32;
    let want: Vec<Quad> = glyphs.iter().map(|q| q.map(|[x, y]| [h - 1.0 - y, x])).collect();
    let v: Value = serde_json::from_str(&sw_ocr_bridge::read_png(&png(&turned), &[]).unwrap()).unwrap();
    let got = boxes_over(&v, PHONE);
    let o = iou(bounds(&got), bounds(&want));
    assert!(o >= 0.5, "IoU {o}: got {:?}, drawn {:?}", bounds(&got), bounds(&want));
}

#[test]
fn not_a_png_is_failed() {
    let e = sw_ocr_bridge::read_png(b"nope", &[]).unwrap_err();
    assert_eq!(e.code(), "failed");
    assert!(e.to_string().starts_with("failed: "), "{e}");
}

#[test]
fn sideways_close_lines_keep_both_numbers() {
    // two number lines 1.5 line heights apart, the page turned 90°: neither number may swallow the other
    let f = font();
    let mut img = white(1600, 400);
    draw(&mut img, &f, &format!("주민등록번호 {RRN}"), 40.0, 80.0, 120.0);
    draw(&mut img, &f, &format!("휴대폰 {PHONE}"), 40.0, 80.0, 180.0);
    let turned = imageproc::geometric_transformations::rotate90(&img);
    let v: Value = serde_json::from_str(&sw_ocr_bridge::read_png(&png(&turned), &[]).unwrap()).unwrap();
    let text = v["text"].as_str().unwrap();
    assert!(text.contains(RRN) && text.contains(PHONE), "{text:?}");
}
