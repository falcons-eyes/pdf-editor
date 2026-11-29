#![cfg(feature = "paddle")]
mod common;
use common::*;
use sw_ocr::paddle::models::ModelFiles;
use sw_ocr::paddle::{PaddleEngine, PaddleOptions};
use sw_ocr::OcrEngine;

fn engine() -> PaddleEngine {
    PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), PaddleOptions::default()).unwrap()
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn reads_a_page() {
    check_reads_a_page(&engine());
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn char_boxes_hit_glyphs() {
    check_char_boxes_hit_glyphs(&engine(), 0.0);
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn roi_limits_the_read() {
    check_roi_limits_the_read(&engine());
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn blank_page_reads_empty() {
    check_blank_page_reads_empty(&engine());
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn huge_image_maps_boxes_back() {
    let (img, d) = page(2480, 3508, 60.0);
    let p = engine().read(&req(&img, None)).unwrap();
    for t in &d {
        let best = p.lines.iter().map(|l| iou(&l.quad, &t.quad)).fold(0.0, f32::max);
        assert!(best >= 0.5, "{}: IoU {best}", t.text);
    }
}

#[test]
fn bad_models_fail_to_load() {
    let dir = std::env::temp_dir().join("sw-ocr-no-models");
    assert!(matches!(PaddleEngine::load(&ModelFiles::in_dir(&dir), PaddleOptions::default()), Err(sw_ocr::Error::ModelMismatch(_))));
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn plan_cache_stays_small() {
    let files = ModelFiles::in_dir(&ModelFiles::default_dir());
    let det = sw_ocr::paddle::det::Detector::load(&files.det).unwrap();
    for w in (300..2300).step_by(100) {
        det.detect(&white(w, 500), 960).unwrap();
    }
    assert!(det.cached_plans() <= sw_ocr::paddle::MAX_PLANS, "{}", det.cached_plans());
}
