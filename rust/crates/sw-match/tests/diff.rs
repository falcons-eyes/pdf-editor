mod common;
use common::*;
use sw_match::diff::{decide, kind_of, Decision, Kind, ScoreOut};

#[test]
fn kinds() {
    assert_eq!(kind_of("보증금 30,000,000원"), Kind::Amount);
    assert_eq!(kind_of("계약일 2026년 11월 29일"), Kind::Date);
    assert_eq!(kind_of("지급계좌 110-234-567890"), Kind::Account);
    assert_eq!(kind_of("임대인 김하늘"), Kind::Name);
    assert_eq!(kind_of("관리비는 임차인이 부담한다"), Kind::Other);
}

#[test]
fn decide_table() {
    let d = |o: &str, s: &str, k, lr| decide(o, s, k, ScoreOut::Lr(lr), None);
    assert_eq!(d("특약 없음", "특약 없음.", Kind::Other, 1.0), Decision::Same);
    assert_eq!(d("보증금 30,000,000원", "보증금 38,000,000원", Kind::Amount, 9.0), Decision::Changed);
    assert_eq!(d("보증금 30,000,000원", "보증금 38,000,000원", Kind::Amount, 1.5), Decision::NeedsCheck);
    assert_eq!(d("보증금 30,000,000원", "보증금 3O,000,000원", Kind::Amount, 4.0), Decision::NeedsCheck);
    assert_eq!(d("보증금 30,000,000원", "보증금 30,000,O00원", Kind::Amount, 0.5), Decision::Same);
    assert_eq!(d("계약일 2026년 11월 29일", "계약일 2026년 13월 29일", Kind::Date, 9.0), Decision::NeedsCheck);
    assert_eq!(d("해지할 수 있다", "해지할 수 없다", Kind::Other, 7.0), Decision::Changed);
    assert_eq!(d("관리비는 임차인", "관리비는 임대인", Kind::Other, 7.0), Decision::NeedsCheck);
}

#[test]
fn a_misread_word_beside_unchanged_numbers_is_not_changed() {
    // seed 3, the heaviest blur: the label's last consonant misread, every digit the same
    let d = |o: &str, s: &str, lr| decide(o, s, kind_of(o), ScoreOut::Lr(lr), None);
    assert_eq!(d("납기 2026년12월 20일", "남기 2026년 12월20일", 4.28), Decision::NeedsCheck);
    assert_eq!(d("공급자 새벽상점 사업자등록번호123-45-67891", "공급자 새벽상정 사업자등록번호 123-45-67891", 3.17), Decision::NeedsCheck);
    // a changed digit still reads as changed, and a changed name is still strict
    assert_eq!(d("납기 2026년 12월 20일", "납기 2026년 12월 28일", 4.28), Decision::Changed);
    assert_eq!(decide("임대인 김하늘", "임대인 박하늘", Kind::Name, ScoreOut::Lr(4.0), None), Decision::Changed);
}

#[test]
fn same_digits_with_another_unit_or_grouping_are_still_strict() {
    // the digits alone are the same, the value is not: these keep the strict bands, so an LR of 1.2 (under the
    // plain "same" bound of 1.5, over the strict one of 1.0) is never "same", and a clear one is never let off
    let d = |o: &str, s: &str, lr| decide(o, s, kind_of(o), ScoreOut::Lr(lr), None);
    for (o, s) in [
        ("보증금 3000만원", "보증금 3000억원"),
        ("보증금 30,000,000원", "보증금 3,000,0000원"),
        ("금리 3.5%", "금리 35%"),
        ("계약일 2026년 11월 29일", "계약일 2026년 1월 129일"),
        ("기간 24개월", "기간 12개월"),
    ] {
        assert_ne!(d(o, s, 1.2), Decision::Same, "{o} → {s}");
        assert!(matches!(d(o, s, 6.0), Decision::Changed | Decision::NeedsCheck), "{o} → {s}");
    }
    // a misread label beside the same numbers still relaxes
    assert_eq!(d("납기 2026년12월 20일", "남기 2026년 12월20일", 1.2), Decision::Same);
}

#[test]
fn vision_alternatives_never_changed() {
    assert_eq!(decide("보증금 30,000,000원", "보증금 38,000,000원", Kind::Amount, ScoreOut::Alternatives(false), None), Decision::NeedsCheck);
    assert_eq!(decide("보증금 30,000,000원", "보증금 3O,000,000원", Kind::Amount, ScoreOut::Alternatives(true), None), Decision::Same);
}

#[test]
fn pii_compares_hashes() {
    assert_eq!(decide("#ab", "900101-2234567", Kind::Other, ScoreOut::Lr(0.0), Some(false)), Decision::Changed);
    assert_eq!(decide("#ab", "900101-1234567", Kind::Other, ScoreOut::Lr(0.0), Some(true)), Decision::Same);
}

#[cfg(feature = "paddle-rec")]
mod with_models {
    use super::*;
    use sw_match::print::build_print;
    use sw_match::roundtrip::{check_returned, Original, Verdict};

    fn original() -> Original {
        let e = paddle();
        let pdf = image_pdf(&page(LEASE));
        Original { print: build_print(&pdf, &e).unwrap(), pdf: Some(pdf) }
    }

    fn changed(i: usize, to: &str) -> image::RgbaImage {
        let mut l = LEASE.to_vec();
        l[i] = to;
        page(&l)
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn changed_deposit_is_changed() {
        let e = paddle();
        let rt = check_returned(&e, &e, &[original()], &[photo(&changed(3, "보증금 38,000,000원"), 2.0, 0.6, 80)], None).unwrap();
        assert_eq!(rt.verdict, Verdict::Changed, "{rt:?}");
        let c: Vec<_> = rt.pages[0].changes.iter().filter(|c| c.decision == Decision::Changed).collect();
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0].kind, Kind::Amount);
        assert!(c[0].seen_text.contains("38,000,000"));
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn blur_is_not_change() {
        let e = paddle();
        let rt = check_returned(&e, &e, &[original()], &[photo(&page(LEASE), 3.0, 1.4, 50)], None).unwrap();
        eprintln!("blur changes: {:?}", rt.pages[0].changes.iter().map(|c| (&c.orig_text, &c.seen_text, c.lr, c.decision)).collect::<Vec<_>>());
        assert!(rt.pages[0].changes.iter().all(|c| c.decision != Decision::Changed), "{:?}", rt.pages[0].changes);
        assert!(matches!(rt.verdict, Verdict::Same | Verdict::InkOnly | Verdict::NeedsCheck), "{:?}", rt.verdict);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn negation_is_changed() {
        let e = paddle();
        let rt = check_returned(&e, &e, &[original()], &[photo(&changed(5, "임차인은 계약 기간 중 해지할 수 없다"), 1.0, 0.5, 85)], None).unwrap();
        assert!(rt.pages[0].changes.iter().any(|c| c.decision == Decision::Changed && c.seen_text.contains("없다")), "{:?}", rt.pages[0].changes);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn cropped_photo_marks_missing_lines_unseen() {
        let e = paddle();
        let full = page(LEASE);
        let top = image::imageops::crop_imm(&full, 0, 0, W, 560).to_image();
        let rt = check_returned(&e, &e, &[original()], &[photo(&top, 1.0, 0.5, 85)], None).unwrap();
        let ch = &rt.pages[0].changes;
        assert!(ch.iter().all(|c| c.decision != Decision::Changed), "{ch:?}");
        assert!(ch.iter().any(|c| c.decision == Decision::Unseen && c.orig_text.contains("계약일")), "{ch:?}");
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn repeated_amount_changed_once() {
        let e = paddle();
        let mut l = LEASE.to_vec();
        l.push("보증금 30,000,000원은 계약일에 지급한다");
        let pdf = image_pdf(&page(&l));
        let orig = Original { print: build_print(&pdf, &e).unwrap(), pdf: Some(pdf) };
        let mut r = l.clone();
        r[3] = "보증금 38,000,000원";
        let rt = check_returned(&e, &e, &[orig], &[photo(&page(&r), 1.5, 0.5, 85)], None).unwrap();
        let n = rt.pages[0].changes.iter().filter(|c| c.decision == Decision::Changed).count();
        assert_eq!(n, 1, "{:?}", rt.pages[0].changes);
    }
}
