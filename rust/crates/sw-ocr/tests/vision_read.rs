#![cfg(all(target_vendor = "apple", feature = "vision"))]
mod common;
use common::*;
use sw_ocr::vision::VisionEngine;

#[test]
fn reads_a_page() {
    check_reads_a_page(&VisionEngine::new().unwrap());
}

#[test]
fn char_boxes_hit_glyphs() {
    check_char_boxes_hit_glyphs(&VisionEngine::new().unwrap(), 0.2);
}

#[test]
fn roi_limits_the_read() {
    check_roi_limits_the_read(&VisionEngine::new().unwrap());
}

#[test]
fn blank_page_reads_empty() {
    check_blank_page_reads_empty(&VisionEngine::new().unwrap());
}

#[test]
fn huge_photo_is_read_scaled_and_mapped_back() {
    let (img, d) = page(6000, 8000, 140.0);
    let p = sw_ocr::OcrEngine::read(&VisionEngine::new().unwrap(), &req(&img, None)).unwrap();
    for t in &d {
        let best = p.lines.iter().map(|l| iou(&l.quad, &t.quad)).fold(0.0, f32::max);
        assert!(best >= 0.5, "{}: IoU {best}", t.text);
    }
    assert!(sw_ocr::vision::MAX_SIDE <= 4096);
}

/// A page turned a quarter either way: Vision reads the text in the turned image too, its lines running down (or
/// up) the page; the page text still comes out line by line, top to bottom.
#[test]
fn sideways_page_reads_in_order() {
    use sw_ocr::pipeline::{PageResult, Pipeline, PipelineOptions};
    let (img, _) = page(1400, 900, 36.0);
    let e = VisionEngine::new().unwrap();
    for img in [imageproc::geometric_transformations::rotate90(&img), imageproc::geometric_transformations::rotate270(&img)] {
        let p = Pipeline::new(&e, PipelineOptions::default());
        let PageResult::Read { text, .. } = p.run_photo(&img, &|_, _| vec![]).unwrap() else { panic!() };
        let c = cer(&PAGE_LINES.join("\n"), &text.text);
        assert!(c <= 0.05, "CER {c}: {}", text.text);
    }
}

/// A fax-like scan, made the way the app sees one: an A4 page at 150 dpi with 9 pt text (22 px: the bundled font is lighter than a fax's), light grain and 0.08% dark
/// specks, saved as JPEG (quality 70), then drawn at 300 dpi. Vision's accurate level reads nothing on it as it is (the grain does it).
fn fax_like() -> image::RgbaImage {
    const LINES: [&str; 4] = ["주민등록번호 900101-1234567", "휴대폰 010-1234-5678", "입금 계좌번호 110-123-456789", "메모 다음 주 화요일까지 회신 부탁드립니다."];
    let f = font();
    let (w, h) = (1240u32, 1754u32);
    let mut img = white(w, h);
    for (i, t) in LINES.iter().enumerate() {
        draw(&mut img, &f, t, 22.0, 149.0, 300.0 + 48.0 * i as f32);
    }
    let mut seed: u64 = 7;
    let mut rnd = move || {
        seed = (seed * 1103515245 + 12345) & 0x7fff_ffff;
        seed as f32 / 0x7fff_ffff as f32
    };
    for p in img.pixels_mut() {
        let n = (rnd() - 0.5) * 20.0;
        for c in 0..3 {
            p[c] = (p[c] as f32 + n).clamp(0.0, 255.0) as u8;
        }
    }
    for _ in 0..(w as f32 * h as f32 * 0.0008) as u32 {
        let k = (rnd() * (w * h) as f32) as u32 % (w * h);
        img.put_pixel(k % w, k / w, image::Rgba([40, 40, 40, 255]));
    }
    let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 70).encode_image(&rgb).unwrap();
    let back = image::load_from_memory(&jpg).unwrap().to_rgba8();
    image::imageops::resize(&back, w * 2, h * 2, image::imageops::FilterType::Triangle)
}

#[test]
fn fax_like_page_is_read() {
    use sw_ocr::pipeline::{PageResult, Pipeline, PipelineOptions};
    let img = fax_like();
    let e = VisionEngine::new().unwrap();
    let raw = sw_ocr::OcrEngine::read(&e, &req(&img, None)).unwrap();
    eprintln!("as it is: {} lines", raw.lines.len());
    let t = std::time::Instant::now();
    let p = Pipeline::new(&e, PipelineOptions::default());
    let PageResult::Read { text, .. } = p.run_photo(&img, &|_, t| sw_ocr::numbers::number_candidates(t)).unwrap() else { panic!() };
    eprintln!("pipeline: {} ms", t.elapsed().as_millis());
    for n in ["900101-1234567", "010-1234-5678", "110-123-456789"] {
        assert!(text.text.contains(n), "{n} not read: {:?}", text.text);
    }
}
