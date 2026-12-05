//! Number candidates from a free read, and re-read fields spliced back into the page text.

use sw_model::{CharQuad, PageText};
use sw_ocr::field::{spec, FieldRead};
use sw_ocr::numbers::{number_candidates, splice_fields};
use sw_ocr::pipeline::Candidate;
use sw_ocr::{CharBox, Quad};

/// One row of text, every char 10 px wide and 20 px tall, starting at x = 0 (spaces get boxes too).
fn row(s: &str) -> PageText {
    let mut t = PageText::default();
    for (i, c) in s.chars().enumerate() {
        let x = i as f32 * 10.0;
        t.push_char(c, Some(CharQuad { quad: [[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 20.0], [x, 20.0]], estimated: false }));
    }
    t
}

/// The region over chars `a..b` of `row`, a little larger than the chars.
fn region(a: usize, b: usize) -> Quad {
    let (x0, x1) = (a as f32 * 10.0 - 2.0, b as f32 * 10.0 + 2.0);
    [[x0, -3.0], [x1, -3.0], [x1, 23.0], [x0, 23.0]]
}

fn read(text: &str, x0: f32, margin: f32) -> FieldRead {
    let chars = (0..text.chars().count())
        .map(|i| {
            let x = x0 + i as f32 * 10.0;
            CharBox { quad: [[x, 1.0], [x + 9.0, 1.0], [x + 9.0, 19.0], [x, 19.0]], estimated: false }
        })
        .collect();
    FieldRead { text: Some(text.into()), margin, chars, checked: false, failed: false }
}

fn cand(name: &str, a: usize, b: usize) -> Candidate {
    Candidate { page: 0, region: region(a, b), spec: spec(name).unwrap() }
}

#[test]
fn thirteen_digits_make_one_rrn_candidate() {
    let c = number_candidates(&row("주민 900101-1234567"));
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].spec.name, "rrn");
}

/// Paddle merges a repeated digit now and then ("4111" read as "411"): a run one or two digits short of a card is
/// re-read as one.
#[test]
fn a_card_short_of_a_repeat_is_re_read_as_a_card() {
    for t in ["카드 411 1111 1111 1111", "카드 411 111 1111 1111"] {
        let c = number_candidates(&row(t));
        assert!(c.iter().any(|c| c.spec.name == "card"), "{t}");
    }
}

fn checked(r: FieldRead) -> FieldRead {
    FieldRead { checked: true, ..r }
}

#[test]
fn a_card_read_may_put_back_a_merged_repeat() {
    let t = row("카드 411 1111 1111 1111");
    let out = splice_fields(&t, &[(cand("card", 3, 21), checked(read("4111 1111 1111 1111", 30.0, 0.2)))]);
    assert_eq!(out.text, "카드 4111 1111 1111 1111");
}

/// A card read that passes Luhn by changing or adding any other digit is a guess, not what the page shows (the
/// number may be no card at all): it stays out.
#[test]
fn a_card_read_never_changes_or_invents_a_digit() {
    let t = row("번호 1234 5678 9012 3456");
    let out = splice_fields(&t, &[(cand("card", 3, 22), checked(read("1234 5678 9012 3452", 30.0, 0.9)))]);
    assert_eq!(out, t);
    let t = row("카드 411 1111 1111 1111");
    let out = splice_fields(&t, &[(cand("card", 3, 21), checked(read("7411 1111 1111 1111", 30.0, 0.9)))]);
    assert_eq!(out, t);
}

#[test]
fn a_field_read_replaces_the_chars_inside_its_region() {
    let t = row("전화 010-1234-5b78");
    let r = read("010-1234-5678", 30.0, 0.9);
    let want: Vec<Quad> = r.chars.iter().map(|c| c.quad).collect();
    let out = splice_fields(&t, &[(cand("phone", 3, 16), r)]);
    assert_eq!(out.text, "전화 010-1234-5678");
    let got: Vec<Quad> = out.boxes[3..16].iter().map(|b| b.unwrap().quad).collect();
    assert_eq!(got, want);
    assert_eq!(out.boxes.len(), out.text.chars().count());
}

#[test]
fn failed_or_empty_reads_leave_the_text_alone() {
    let t = row("전화 010-1234-5b78");
    let failed = FieldRead { failed: true, ..read("010-1234-5678", 30.0, 0.9) };
    assert_eq!(splice_fields(&t, &[(cand("phone", 3, 16), failed)]), t);
    let empty = FieldRead { text: None, ..read("010-1234-5678", 30.0, 0.9) };
    assert_eq!(splice_fields(&t, &[(cand("phone", 3, 16), empty)]), t);
}

#[test]
fn of_two_reads_for_one_region_the_higher_margin_wins() {
    let t = row("번호 110-l23-456789"); // the free read misread a digit, so neither field fits it
    let out = splice_fields(&t, &[(cand("phone", 3, 17), read("010-1234-5678", 30.0, 0.6)), (cand("account", 3, 17), read("110-123-456780", 30.0, 0.8))]);
    assert_eq!(out.text, "번호 110-123-456780");
}

#[test]
fn a_card_read_without_its_check_is_not_spliced() {
    let t = row("카드 4111 1111 1111 1112");
    let out = splice_fields(&t, &[(cand("card", 3, 22), read("4111 1111 1111 1111", 30.0, 0.9))]);
    assert_eq!(out, t);
}

#[test]
fn a_free_read_that_already_fits_the_field_is_kept() {
    // the re-read crop took in the char before the number and read it as a digit
    let t = row("은행901-484-613699");
    let out = splice_fields(&t, &[(cand("account", 2, 16), read("1901-484-613699", 10.0, 1.0))]);
    assert_eq!(out, t);
}

#[test]
fn the_space_before_a_number_stays() {
    // the region's padding reaches the space before the number
    let t = row("전화 010-1234-5b78");
    let out = splice_fields(&t, &[(cand("phone", 2, 16), read("010-1234-5678", 30.0, 0.9))]);
    assert_eq!(out.text, "전화 010-1234-5678");
}

#[test]
fn a_free_read_that_fits_any_field_of_its_region_is_kept() {
    // 10 digits: phone, account or business number; the business re-read wins on margin, but the free read is a
    // well-formed phone number (and not a business number's 3-2-5 shape)
    let t = row("전화 031-123-4567");
    let bizno = FieldRead { checked: true, ..read("031-12-34567", 30.0, 1.0) };
    let out = splice_fields(&t, &[(cand("phone", 3, 15), read("031-123-4567", 30.0, 0.2)), (cand("bizno", 3, 15), bizno)]);
    assert_eq!(out, t);
}

#[test]
fn a_re_read_with_the_same_digits_replaces_the_free_read() {
    // the free read lost a dash; the re-read can't change the number, only its shape
    let t = row("전화 02-9490264");
    let out = splice_fields(&t, &[(cand("phone", 3, 13), read("02-949-0264", 30.0, 1.0))]);
    assert_eq!(out.text, "전화 02-949-0264");
}

#[test]
fn a_re_read_that_drops_a_dash_is_not_taken() {
    let t = row("계좌 466-321-584393");
    let out = splice_fields(&t, &[(cand("account", 3, 17), read("466-321584393", 30.0, 1.0))]);
    assert_eq!(out, t);
}

#[test]
fn neighbouring_chars_inside_the_padding_are_not_taken() {
    // the region's padding reaches the "t" before and the "평" after the number
    let t = row("call at 010-2394-4344평일");
    let out = splice_fields(&t, &[(cand("phone", 6, 22), read("010239434", 60.0, 0.9))]);
    assert_eq!(out, t);
}

/// One char's box turned 90° clockwise inside an image `h` px tall: upright (x, y) lands on (h - y, x).
fn turned(x: f32, w: f32, gh: f32, h: f32) -> CharQuad {
    let t = |p: [f32; 2]| [h - p[1], p[0]];
    CharQuad { quad: [t([x, 0.0]), t([x + w, 0.0]), t([x + w, gh]), t([x, gh])], estimated: false }
}

#[test]
fn padding_follows_the_glyph_height_not_the_run_length() {
    // a sideways number: 14 chars 10 px wide, 20 px tall, running down the image
    let mut t = PageText::default();
    for (i, c) in "900101-1234567".chars().enumerate() {
        t.push_char(c, Some(turned(i as f32 * 10.0, 10.0, 20.0, 600.0)));
    }
    let c = number_candidates(&t);
    assert_eq!(c.len(), 1);
    let (xs, ys): (Vec<f32>, Vec<f32>) = c[0].region.iter().map(|p| (p[0], p[1])).unzip();
    let w = xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
    let h = ys.iter().cloned().fold(f32::MIN, f32::max) - ys.iter().cloned().fold(f32::MAX, f32::min);
    // the run is 20 px across and 140 px long; padding is 0.15 of the glyph height (3 px) on each side
    assert!((w - 26.0).abs() < 0.5 && (h - 146.0).abs() < 0.5, "region {w} x {h}");
}

#[test]
fn a_region_reaching_the_next_line_takes_only_its_own_line() {
    // two lines 1.5 line heights apart; the region (as a sideways scan's padding made it) covers both
    let mut t = PageText::default();
    for (i, c) in "주민 900101-12345b7".chars().enumerate() {
        let x = i as f32 * 10.0;
        t.push_char(c, Some(CharQuad { quad: [[x, 0.0], [x + 10.0, 0.0], [x + 10.0, 20.0], [x, 20.0]], estimated: false }));
    }
    t.push_char('\n', None);
    for (i, c) in "휴대 010-1234-5678".chars().enumerate() {
        let x = i as f32 * 10.0;
        t.push_char(c, Some(CharQuad { quad: [[x, 30.0], [x + 10.0, 30.0], [x + 10.0, 50.0], [x, 50.0]], estimated: false }));
    }
    let region = [[25.0, -6.0], [175.0, -6.0], [175.0, 44.0], [25.0, 44.0]];
    let c = Candidate { page: 0, region, spec: spec("rrn").unwrap() };
    let out = splice_fields(&t, &[(c, read("900101-1234567", 30.0, 1.0))]);
    assert_eq!(out.text, "주민 900101-1234567\n휴대 010-1234-5678");
}

/// A re-read that only loses digits the free read had ("+82 10-4991-4444" re-read as an account "10-4991-4444")
/// changes nothing worth having and drops part of the number: the free read stays.
#[test]
fn a_read_that_only_drops_digits_is_not_spliced() {
    let t = row("Mobile\t+82 10-4991-4444");
    let out = splice_fields(&t, &[(cand("account", 8, 23), read("10-4991-4444", 110.0, 0.9))]);
    assert_eq!(out.text, "Mobile\t+82 10-4991-4444");
    let t = row("번호 821049914444");
    let out = splice_fields(&t, &[(cand("account", 3, 15), read("1049914444", 50.0, 0.9))]);
    assert_eq!(out, t);
}
