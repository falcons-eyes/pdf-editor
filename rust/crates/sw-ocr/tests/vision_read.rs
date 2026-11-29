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
