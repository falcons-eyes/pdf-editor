#![cfg(feature = "paddle")]
mod common;
use common::*;
use sw_ocr::paddle::det::{bands, Detector};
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

#[test]
fn bands_cover_the_map_once() {
    for (w, h) in [(704, 960), (960, 960), (1152, 1600), (1600, 1152), (1600, 1600), (32, 1600), (1600, 32), (1152, 1024)] {
        let b = bands(w, h);
        assert!(w * h > 1_000_000 || b.len() == 1, "{w}x{h}: {b:?}");
        let tall = b[0].len;
        let mut next = 0;
        for x in &b {
            assert_eq!(x.len, tall, "one plan for every band");
            assert!(x.top % 32 == 0 && x.len % 32 == 0 && x.top + x.len <= h, "{w}x{h}: {x:?}");
            assert_eq!(x.keep.start, next);
            assert!(x.keep.start >= x.top && x.keep.end <= x.top + x.len);
            // what is kept has seen the page around it
            assert!(x.keep.start == 0 || x.keep.start - x.top >= 48, "{w}x{h}: {x:?}");
            assert!(x.keep.end == h || x.top + x.len - x.keep.end >= 48, "{w}x{h}: {x:?}");
            next = x.keep.end;
        }
        assert_eq!(next, h);
        assert!(b.len() == 1 || w * tall <= 1_300_000, "{w}x{h}: {b:?}");
    }
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn a_line_on_the_seam_stays_whole() {
    // every height near the middle of the page, where two bands meet; small and large letters
    let (f, det) = (font(), detector());
    for px in [36.0, 160.0] {
        for y in (1500..1980).step_by(60) {
            let mut img = white(2480, 3508);
            let d = draw(&mut img, &f, "주민등록번호 확인서", px, 300.0, y as f32);
            let found = det.detect(&img, 1600).unwrap();
            assert_eq!(found.len(), 1, "{px} px at {y}: {found:?}");
            assert!(iou(&found[0].0, &d.quad) >= 0.55, "{px} px at {y}: {}", iou(&found[0].0, &d.quad));
        }
    }
}
