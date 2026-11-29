#![cfg(feature = "paddle")]
mod common;
use common::*;
use sw_ocr::paddle::rec::Logits;
use sw_ocr::paddle::score::{best_path_log_prob, ctc_log_prob};

/// dict "1".."9" (classes 1..=9), blank 0, space 10.
fn dict() -> Vec<String> {
    (1..=9).map(|i| i.to_string()).collect()
}

/// frames: '1' strong, blank, '2' strong (a little '7').
fn logits() -> Logits {
    let classes = 11;
    let mut data = Vec::new();
    for row in [[(1, 0.95)], [(0, 0.98)], [(2, 0.8)]] {
        let mut r = vec![0.001f32; classes];
        for (k, p) in row {
            r[k] = p;
        }
        if row[0].0 == 2 {
            r[7] = 0.18;
        }
        let s: f32 = r.iter().sum();
        data.extend(r.iter().map(|x| x / s));
    }
    Logits { frames: 3, classes, data }
}

#[test]
fn forward_prefers_the_true_string() {
    let l = logits();
    let t = ctc_log_prob(&l, &dict(), "12").unwrap();
    let f = ctc_log_prob(&l, &dict(), "17").unwrap();
    assert!(t > f + 1.0, "{t} vs {f}");
    assert!(t <= 0.0 && best_path_log_prob(&l) <= 0.0);
}

#[test]
fn unknown_char_is_none() {
    assert!(ctc_log_prob(&logits(), &dict(), "1A").is_none());
}

#[test]
fn too_long_is_impossible() {
    // 3 frames cannot emit "112" (needs a blank between the 1s): very low
    let v = ctc_log_prob(&logits(), &dict(), "1112").unwrap();
    assert!(v < -20.0, "{v}");
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn score_prefers_truth_on_a_rendered_crop() {
    use sw_ocr::paddle::models::ModelFiles;
    let e = sw_ocr::paddle::PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), Default::default()).unwrap();
    let mut img = white(500, 100);
    let d = draw(&mut img, &font(), "3,000,000", 30.0, 40.0, 30.0);
    let q = d.quad;
    let region = [[q[0][0] - 8.0, q[0][1] - 6.0], [q[1][0] + 8.0, q[1][1] - 6.0], [q[2][0] + 8.0, q[2][1] + 6.0], [q[3][0] - 8.0, q[3][1] + 6.0]];
    let a = e.score_text(&img, &region, "3,000,000").unwrap();
    let b = e.score_text(&img, &region, "3,800,000").unwrap();
    assert!(a.lp_text - b.lp_text > 6.0, "{} vs {}", a.lp_text, b.lp_text);
    // the free read may drop a repeated zero ("3,00,000"); the known-string check is what decides
    assert!(!a.best.is_empty());
}
