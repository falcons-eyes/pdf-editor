#![cfg(feature = "paddle")]
mod common;
use common::*;
use sw_ocr::paddle::models::{load_dictionary, ModelFiles};
use sw_ocr::paddle::rec::{greedy, warp_line, Logits, Recognizer};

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
