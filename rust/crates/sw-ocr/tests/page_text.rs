use sw_ocr::{CharBox, OcrLine, OcrPage, Quad};

fn rect(x: f32, y: f32, w: f32, h: f32) -> Quad {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// A line whose chars split its box evenly (measured, not estimated).
fn line(text: &str, x: f32, y: f32, w: f32, h: f32) -> OcrLine {
    let n = text.chars().count().max(1) as f32;
    let chars = (0..text.chars().count())
        .map(|i| CharBox { quad: rect(x + w * i as f32 / n, y, w / n, h), estimated: false })
        .collect();
    OcrLine { text: text.into(), quad: rect(x, y, w, h), conf: 0.9, chars, alternatives: vec![] }
}

fn page(lines: Vec<OcrLine>) -> OcrPage {
    OcrPage { width: 1000, height: 1000, lines, engine: "test" }
}

#[test]
fn lines_sort_top_to_bottom_then_left() {
    let p = page(vec![line("B", 10.0, 50.0, 100.0, 30.0), line("A", 200.0, 10.0, 100.0, 30.0), line("C", 5.0, 12.0, 145.0, 30.0)]);
    assert_eq!(p.to_page_text(1.0).text, "C A\nB");
}

#[test]
fn wide_gap_becomes_tab() {
    let p = page(vec![line("이름", 0.0, 0.0, 100.0, 20.0), line("홍길동", 300.0, 0.0, 100.0, 20.0)]);
    assert_eq!(p.to_page_text(1.0).text, "이름\t홍길동");
}

#[test]
fn split_line_joins_with_space() {
    let p = page(vec![line("900101-", 0.0, 0.0, 140.0, 20.0), line("1234567", 146.0, 1.0, 140.0, 20.0)]);
    assert_eq!(p.to_page_text(1.0).text, "900101- 1234567");
}

#[test]
fn hangul_is_nfc() {
    let mut l = line("\u{1100}\u{1161}A", 0.0, 0.0, 30.0, 10.0);
    l.chars[0].quad = rect(0.0, 0.0, 10.0, 10.0);
    l.chars[1].quad = rect(10.0, 0.0, 10.0, 10.0);
    let t = page(vec![l]).to_page_text(1.0);
    assert_eq!(t.text, "가A");
    assert_eq!(t.boxes.len(), 2);
    let q = t.boxes[0].unwrap().quad;
    assert_eq!((q[0][0], q[1][0]), (0.0, 20.0)); // the union of the two jamo boxes
}

#[test]
fn scale_converts_pixels_to_points() {
    let t = page(vec![line("1", 20.0, 40.0, 10.0, 20.0)]).to_page_text(2.0);
    assert_eq!(t.boxes[0].unwrap().quad, rect(10.0, 20.0, 5.0, 10.0));
}

#[test]
fn separators_have_no_box() {
    let p = page(vec![
        line("a", 0.0, 0.0, 10.0, 10.0),
        line("b", 12.0, 0.0, 10.0, 10.0),
        line("c", 100.0, 0.0, 10.0, 10.0),
        line("d", 0.0, 40.0, 10.0, 10.0),
    ]);
    let t = p.to_page_text(1.0);
    assert_eq!(t.text, "a b\tc\nd");
    for (c, b) in t.text.chars().zip(&t.boxes) {
        assert_eq!(b.is_none(), matches!(c, ' ' | '\t' | '\n'), "{c:?}");
    }
}

#[test]
fn missing_char_boxes_are_estimated_from_the_line() {
    let mut l = line("ab", 0.0, 0.0, 20.0, 10.0);
    l.chars.clear();
    let t = page(vec![l]).to_page_text(1.0);
    let b = t.boxes[1].unwrap();
    assert!(b.estimated);
    assert_eq!(b.quad[0][0], 10.0);
}
