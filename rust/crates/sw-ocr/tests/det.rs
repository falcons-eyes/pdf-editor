#![cfg(feature = "paddle")]
mod common;
use common::*;
use sw_ocr::paddle::det::Detector;
use sw_ocr::paddle::models::ModelFiles;

fn detector() -> Detector {
    Detector::load(&ModelFiles::in_dir(&ModelFiles::default_dir()).det).unwrap()
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn finds_three_lines() {
    let f = font();
    let mut img = white(1200, 800);
    let lines = [
        draw(&mut img, &f, "주민등록번호 확인서", 40.0, 80.0, 100.0),
        draw(&mut img, &f, "Northwind Cafe, Seoul", 40.0, 80.0, 300.0),
        draw(&mut img, &f, "900101-1234567", 40.0, 80.0, 500.0),
    ];
    let found = detector().detect(&img, 960).unwrap();
    assert_eq!(found.len(), 3, "{found:?}");
    for l in &lines {
        let best = found.iter().map(|(q, _)| iou(q, &l.quad)).fold(0.0, f32::max);
        assert!(best >= 0.6, "{}: IoU {best}", l.text);
    }
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn blank_is_empty() {
    assert!(detector().detect(&white(800, 600), 960).unwrap().is_empty());
}
