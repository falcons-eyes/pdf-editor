//! Cases from the final review: each one could let a real edit read as "unchanged" or a personal number leak.
mod common;
use common::*;
use sw_index::pii::{pii_spans, PiiKind};

#[test]
fn pii_shapes_are_all_found() {
    let kinds = |s: &str| pii_spans(s).iter().map(|(_, k)| *k).collect::<Vec<_>>();
    assert_eq!(kinds("계좌 110 123 456789"), vec![PiiKind::Account], "space-grouped account");
    assert_eq!(kinds("주민번호920315—2345678"), vec![PiiKind::Rrn], "em dash");
    assert_eq!(kinds("주민번호 920315－2345678"), vec![PiiKind::Rrn], "fullwidth hyphen");
    assert_eq!(kinds("주민번호 920315-l234567"), vec![PiiKind::Rrn], "letter l read for 1");
    assert_eq!(kinds("주민번호 92O315-1234567"), vec![PiiKind::Rrn], "letter O read for 0");
    assert_eq!(kinds("여권 M123A4567"), vec![PiiKind::Passport], "new passport format");
    assert_eq!(kinds("카드 3782 822463 10005"), vec![PiiKind::Card], "15-digit Amex");
    assert_eq!(kinds("번호 12345678901"), vec![PiiKind::Account], "a long bare digit run is masked");
    assert!(kinds("합계 4,200,000원 2026년 11월 29일").is_empty());
}

#[test]
fn pii_found_after_letter_folding_and_other_separators() {
    let found = |s: &str| !pii_spans(s).is_empty();
    // a passport letter that folds to a digit (S→5, O→0) must still be caught
    assert!(found("여권 S123A4567"), "S passport");
    assert!(found("여권 O123A4567"), "O passport");
    assert!(found("여권번호S123A4567"), "S passport, no space");
    // other dashes and separators between the two halves of a resident number
    for sep in ["\u{2012}", "\u{2015}", "\u{FE58}", ".", "/", "_", "·"] {
        let t = format!("주민번호 920315{sep}1234567");
        assert_eq!(pii_spans(&t).iter().map(|(_, k)| *k).collect::<Vec<_>>(), vec![PiiKind::Rrn], "{t}");
    }
    assert!(found("카드 1234.5678.9012.3456"), "dotted card");
    assert!(found("계좌 110/123/456789"), "slashed account");
    // dates and decimals written with dots stay readable
    assert!(!found("계약일 2026.11.29 금리 3.5%"));
}

#[test]
fn pii_line_needs_the_rest_of_the_line_too() {
    use sw_match::roundtrip::pii_line_decision;
    use sw_match::diff::Decision;
    let h = std::env::temp_dir().join(format!("sw-match-rf-{}", std::process::id()));
    std::fs::create_dir_all(&h).unwrap();
    std::env::set_var("PDFE_HOME_OVERRIDE", &h);
    let k = sw_index::index_key(&h).unwrap();
    let orig = sw_index::pii::mask_pii("성명 김하늘 주민등록번호 920315-1234567", &k);
    assert_eq!(pii_line_decision(&orig, "성명 김하늘 주민등록번호920315-1234567", Some(&k)), Decision::Same);
    assert_eq!(pii_line_decision(&orig, "성명 이하늘 주민등록번호 920315-1234567", Some(&k)), Decision::NeedsCheck);
    assert_eq!(pii_line_decision(&orig, "성명 김하늘 주민등록번호 920315-2234567", Some(&k)), Decision::Changed);
    assert_eq!(pii_line_decision(&orig, "성명 김하늘 주민등록번호 920315-1234567", None), Decision::NeedsCheck);
}

#[cfg(feature = "paddle-rec")]
mod with_models {
    use super::*;
    use sw_match::diff::Decision;
    use sw_match::print::build_print;
    use sw_match::roundtrip::{check_returned, Original, Verdict};

    fn original(lines: &[&str]) -> Original {
        let pdf = image_pdf(&page(lines));
        Original { print: build_print(&pdf, &paddle()).unwrap(), pdf: Some(pdf) }
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn edit_outside_the_photo_is_never_same() {
        let e = paddle();
        let mut l = LEASE.to_vec();
        l[6] = "계약일 2026년 12월 29일";
        let top = image::imageops::crop_imm(&page(&l), 0, 0, W, 560).to_image();
        let rt = check_returned(&e, &e, &[original(LEASE)], &[photo(&top, 1.0, 0.5, 85)], None).unwrap();
        assert_eq!(rt.verdict, Verdict::NeedsCheck, "{rt:?}");
        let fonts = sw_pdf::stamp::FontSet::from_dir(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../desktop/app/fonts"))).unwrap();
        assert!(sw_match::restore::restore(&image_pdf(&page(LEASE)), &rt, &[], "2026-11-29", &fonts).is_err());
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn line_cut_by_the_photo_edge_is_not_changed() {
        let e = paddle();
        let full = page(LEASE);
        // the right edge runs through the deposit line ("보증금 30,000,0")
        let cut = image::imageops::crop_imm(&full, 0, 0, 330, H).to_image();
        let rt = check_returned(&e, &e, &[original(LEASE)], &[photo(&cut, 0.5, 0.5, 85)], None).unwrap();
        assert!(rt.pages.iter().flat_map(|p| &p.changes).all(|c| c.decision != Decision::Changed), "{:?}", rt.pages[0].changes);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn ink_over_print_needs_a_look() {
        let e = paddle();
        let mut img = page(LEASE);
        // a pen line struck through the deposit amount (line 3 at y 150 + 270 px, text from x 120)
        for x in 200..470 {
            for dy in -2i32..=2 {
                img.put_pixel(x, (150 + 270 + 22 + dy) as u32, image::Rgba([30, 40, 110, 255]));
            }
        }
        let rt = check_returned(&e, &e, &[original(LEASE)], &[photo(&img, 1.0, 0.5, 85)], None).unwrap();
        assert!(matches!(rt.verdict, Verdict::NeedsCheck | Verdict::Changed), "{rt:?}");
        assert!(rt.pages[0].changes.iter().any(|c| c.orig_text.contains("30,000,000") && c.decision != Decision::Same), "{:?}", rt.pages[0].changes);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn added_typed_text_needs_a_look() {
        let e = paddle();
        let mut l = LEASE.to_vec();
        l.push("특약 보증금은 반환하지 않는다");
        let ph = photo(&page(&l), 1.0, 0.5, 85);
        let rt = check_returned(&e, &e, &[original(LEASE)], &[ph], None).unwrap();
        assert!(rt.pages[0].changes.iter().any(|c| c.orig_text.is_empty() && c.seen_text.contains("반환") && c.decision == Decision::NeedsCheck), "{:?}", rt.pages[0].changes);
        assert_ne!(rt.verdict, Verdict::InkOnly);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn added_text_squeezed_against_a_line_needs_a_look() {
        let e = paddle();
        let mut img = page(LEASE);
        // small typed words tucked right under the deposit line (line 3 at y 420 px, 32 px tall)
        draw(&mut img, &font(), "단 보증금은 돌려주지 않음", 20.0, 300.0, 452.0, [20, 20, 20]);
        let rt = check_returned(&e, &e, &[original(LEASE)], &[photo(&img, 1.0, 0.5, 85)], None).unwrap();
        assert_ne!(rt.verdict, Verdict::Same, "{rt:?}");
        assert_ne!(rt.verdict, Verdict::InkOnly, "{rt:?}");
        assert!(rt.pages[0].changes.iter().any(|c| c.decision != Decision::Same && (c.seen_text.contains("돌려") || c.seen_text.contains("않음"))), "{:?}", rt.pages[0].changes);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn ink_not_checked_when_the_original_cannot_be_drawn() {
        // the print is good but the kept PDF is unreadable: the signature can't be looked for, so ink is not
        // "none found" but "not checked" (as when the PDF is gone, S-C7)
        let e = paddle();
        let o = Original { print: build_print(&image_pdf(&page(LEASE)), &e).unwrap(), pdf: Some(b"%PDF-1.7 broken".to_vec()) };
        let mut signed = page(LEASE);
        pen(&mut signed, 700.0, 1500.0);
        let rt = check_returned(&e, &e, &[o], &[photo(&signed, 1.0, 0.5, 85)], None).unwrap();
        assert!(!rt.ink_checked, "{rt:?}");
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn identical_lines_report_the_edited_one() {
        let e = paddle();
        let lines: &[&str] = &["견적서", "품목 A", "금액 1,000,000원", "품목 B", "금액 1,000,000원", "합계 2,000,000원"];
        let mut r = lines.to_vec();
        r[2] = "금액 1,800,000원";
        let rt = check_returned(&e, &e, &[original(lines)], &[photo(&page(&r), 1.0, 0.5, 85)], None).unwrap();
        let ch: Vec<_> = rt.pages[0].changes.iter().filter(|c| c.decision == Decision::Changed).collect();
        assert_eq!(ch.len(), 1, "{:?}", rt.pages[0].changes);
        // line 2 is at y 150 + 2·90 = 330 px at 150 dpi → about 158 pt; line 4 would be about 245 pt
        assert!(ch[0].box_orig[1] < 200.0, "{:?}", ch[0].box_orig);
    }
}
