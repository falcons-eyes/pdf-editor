#![cfg(feature = "paddle")]
mod common;
use common::*;
use sw_ocr::paddle::models::{load_dictionary, ModelFiles};
use sw_ocr::paddle::rec::{greedy, missing_spaces, warp_line, Logits, Recognizer};

const LINE: &str = "홍길동 Hong 900101-1234567";

fn recognizer() -> Recognizer {
    let f = ModelFiles::in_dir(&ModelFiles::default_dir());
    Recognizer::load(&f.rec, load_dictionary(&f.rec_yml).unwrap()).unwrap()
}

/// The line drawn at 32 px, its quad grown a little like the detector's.
fn drawn() -> (image::RgbaImage, Drawn) {
    let mut img = white(700, 80);
    let d = draw(&mut img, &font(), LINE, 32.0, 20.0, 18.0);
    (img, d)
}

fn grown(q: &Quad, by: f32) -> Quad {
    [[q[0][0] - by, q[0][1] - by], [q[1][0] + by, q[1][1] - by], [q[2][0] + by, q[2][1] + by], [q[3][0] - by, q[3][1] + by]]
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn reads_mixed_line() {
    let (img, d) = drawn();
    let r = recognizer();
    let line = warp_line(&img, &grown(&d.quad, 4.0), 48).0;
    assert_eq!(line.height(), 48);
    assert_eq!(r.greedy(&r.logits(&line).unwrap()).text, LINE);
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn class_count_matches_dict() {
    let (img, d) = drawn();
    let r = recognizer();
    let l = r.logits(&warp_line(&img, &d.quad, 48).0).unwrap();
    assert_eq!(l.classes, 11_945 + 2);
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn spans_are_ordered() {
    let (img, d) = drawn();
    let r = recognizer();
    let out = r.greedy(&r.logits(&warp_line(&img, &grown(&d.quad, 4.0), 48).0).unwrap());
    assert_eq!(out.spans.len(), out.text.chars().count());
    for w in out.spans.windows(2) {
        assert!(w[0].1 < w[1].0, "{:?}", out.spans);
    }
}

#[test]
fn greedy_collapses_repeats_and_blanks() {
    // classes: 0 blank, 1 "a", 2 "b", 3 space; frames: a a _ a b b
    let frames = [1usize, 1, 0, 1, 2, 2];
    let mut data = vec![0.0f32; frames.len() * 4];
    for (t, &c) in frames.iter().enumerate() {
        data[t * 4 + c] = 1.0;
    }
    let l = Logits { frames: frames.len(), classes: 4, data };
    let d = greedy(&l, &["a".to_string(), "b".to_string()]);
    assert_eq!(d.text, "aab");
    assert_eq!(d.spans, vec![(0, 1), (3, 3), (4, 5)]);
    assert!((d.conf - 1.0).abs() < 1e-6);
}

/// Logits that read `text` (one frame a letter, a blank between two), with a space at probability `p` in each blank.
fn spelled(text: &str, p: f32) -> (Logits, Vec<String>) {
    let mut dict: Vec<String> = Vec::new();
    for c in text.chars().filter(|c| *c != ' ') {
        if !dict.contains(&c.to_string()) {
            dict.push(c.to_string());
        }
    }
    let classes = dict.len() + 2;
    let mut data = Vec::new();
    for c in text.chars() {
        let mut row = vec![0.0; classes];
        let k = if c == ' ' { classes - 1 } else { dict.iter().position(|d| *d == c.to_string()).unwrap() + 1 };
        row[k] = 1.0;
        data.extend(row);
        let mut gap = vec![0.0; classes];
        (gap[0], gap[classes - 1]) = (1.0 - p, p);
        data.extend(gap);
    }
    (Logits { frames: data.len() / classes, classes, data }, dict)
}

fn respaced(text: &str, p: f32) -> String {
    let (l, dict) = spelled(text, p);
    let d = greedy(&l, &dict);
    assert_eq!(d.text, text, "the space is below the best class");
    let at = missing_spaces(&l, &d);
    text.chars().enumerate().flat_map(|(i, c)| at.contains(&i).then_some(' ').into_iter().chain([c])).collect()
}

#[test]
fn a_likely_space_is_put_back() {
    assert_eq!(respaced("가나다", 0.3), "가 나 다");
    assert_eq!(respaced("가나다", 0.05), "가나다");
    assert_eq!(respaced("제3조", 0.3), "제 3 조");
    // one that is there already is not doubled
    assert_eq!(respaced("가 나", 0.3), "가 나");
}

#[test]
fn no_space_inside_numbers_addresses_and_words() {
    for t in ["900101-1234567", "123-45-67890", "010.1234.5678", "3,000,000", "2026/12/22", "12:30", "hong.kim@example.com", "a_b-c@mail.co.kr", "user12@ab.net", "Northwind", "AB12"] {
        assert_eq!(respaced(t, 0.45), t);
    }
}

#[test]
fn a_mark_with_a_space_on_one_side_gets_none_on_the_other() {
    for t in ["hong @example.com", "hong@ example.com", "010 -1234- 5678", "123- 45 -67890"] {
        assert_eq!(respaced(t, 0.45), t);
    }
}

#[test]
fn a_mark_between_words_still_takes_its_space() {
    assert_eq!(respaced("가,나", 0.3), "가 , 나");
    assert_eq!(respaced("다.The", 0.3), "다 . The");
}
