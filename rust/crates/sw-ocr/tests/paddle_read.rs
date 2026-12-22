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

/// A 300 dpi A4 page with `lines` drawn at `px`.
fn a4(lines: &[&str], px: f32) -> (image::RgbaImage, Vec<Drawn>) {
    let (mut img, f) = (white(2480, 3508), font());
    let d = lines.iter().enumerate().map(|(i, t)| draw(&mut img, &f, t, px, 200.0, 300.0 + i as f32 * px * 1.7)).collect();
    (img, d)
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn small_print_is_found() {
    let lines = ["계약의 해지는 서면으로 통지한다", "담당자 홍길동 010-1234-5678", "Northwind Cafe, Seoul", "납부 기한은 매월 말일로 한다", "등록번호 123-45-67890"];
    let (img, d) = a4(&lines, 15.0);
    let found = |side: u32| {
        let e = PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), PaddleOptions { det_long_side: side }).unwrap();
        let p = e.read(&req(&img, None)).unwrap();
        d.iter().filter(|t| p.lines.iter().any(|l| iou(&l.quad, &t.quad) >= 0.4 && squash(&l.text).chars().count() * 10 >= squash(&t.text).chars().count() * 8)).count()
    };
    assert_eq!(found(PaddleOptions::default().det_long_side), lines.len());
    assert!(found(960) < lines.len(), "960 finds it all: draw it smaller");
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn numbers_and_addresses_stay_in_one_piece() {
    let lines = ["주민등록번호 900101-1234567", "사업자등록번호 123-45-67890", "이메일 hong.kim@example.com", "계좌 110-123-456789", "금액 3,000,000원", "카드 4111-1111-1111-1111", "전화 02-1234-5678"];
    for px in [30.0, 42.0, 60.0] {
        let (img, _) = a4(&lines, px);
        let text = engine().read(&req(&img, None)).unwrap().to_page_text(1.0).text;
        for t in lines {
            let token = t.split(' ').nth(1).unwrap();
            assert!(text.contains(token), "{px} px: {token} not in {text}");
        }
    }
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn spaces_come_with_a_box_between_their_letters() {
    let lines = ["이 계약은 두 사람이 서명한 날부터 효력이 있다", "갑 과 을 은 다음 과 같이 계약 을 맺는다", "제 3 조 대금은 매월 말일에 지급 한다"];
    let (img, _) = a4(&lines, 40.0);
    let p = engine().read(&req(&img, None)).unwrap();
    let read = p.to_page_text(1.0).text;
    let (want, got) = (lines.join(" ").matches(' ').count(), read.matches([' ', '\n']).count());
    assert!(got * 10 >= want * 9 && got <= want + 1, "{got} of {want} spaces: {read}");
    for l in &p.lines {
        assert_eq!(l.chars.len(), l.text.chars().count());
        for w in l.chars.windows(2) {
            // in order along the line, none empty, none over the next
            assert!(w[0].quad[1][0] > w[0].quad[0][0] && w[0].quad[1][0] <= w[1].quad[0][0] + 0.5, "{}", l.text);
        }
    }
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn a_read_of_a_part_does_not_depend_on_the_page_size_for_the_detector() {
    let (img, _) = a4(&["주민등록번호 확인서", "Northwind Cafe, Seoul", "900101-1234567"], 60.0);
    let roi = Some([150, 250, 1200, 420]);
    let read = |side: u32| PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), PaddleOptions { det_long_side: side }).unwrap().read(&req(&img, roi)).unwrap();
    assert_eq!(read(1600), read(960));
}
