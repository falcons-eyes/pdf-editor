use sw_ocr::split::split_word;

#[test]
fn widths_follow_advance_units() {
    let q = [[0.0, 0.0], [100.0, 0.0], [100.0, 20.0], [0.0, 20.0]];
    let b = split_word(&q, "12가");
    assert_eq!(b.len(), 3);
    let w: Vec<f32> = b.iter().map(|c| c.quad[1][0] - c.quad[0][0]).collect();
    assert!((w[0] - 100.0 * 0.6 / 2.2).abs() < 0.01 && (w[1] - w[0]).abs() < 0.01, "{w:?}");
    assert!((w[2] - 100.0 / 2.2).abs() < 0.01, "{w:?}");
    assert!(b.iter().all(|c| c.estimated));
    assert_eq!(b[2].quad[1][0], 100.0);
}

#[test]
fn tilted_quads_split_along_their_edges() {
    let q = [[0.0, 0.0], [100.0, 10.0], [98.0, 30.0], [-2.0, 20.0]];
    let b = split_word(&q, "가나");
    assert_eq!(b[0].quad[1], [50.0, 5.0]);
    assert_eq!(b[1].quad[2], [98.0, 30.0]);
}
