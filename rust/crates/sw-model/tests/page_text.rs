use sw_model::{CharQuad, PageText};

fn q(x: f32) -> CharQuad {
    CharQuad { quad: [[x, 0.0], [x + 1.0, 0.0], [x + 1.0, 1.0], [x, 1.0]], estimated: false }
}

#[test]
fn boxes_match_chars() {
    let mut p = PageText::default();
    for c in "가1\n".chars() {
        p.push_char(c, if c == '\n' { None } else { Some(q(0.0)) });
    }
    assert_eq!(p.text.chars().count(), p.boxes.len());
    assert!(p.boxes[2].is_none());
}

#[test]
fn byte_offsets_map_to_chars() {
    let mut p = PageText::default();
    for c in "주민 900101".chars() {
        p.push_char(c, None);
    }
    let b = p.text.find('9').unwrap();
    assert_eq!(b, 7);
    assert_eq!(p.char_index(b), 3);
    assert_eq!(p.char_index(p.text.len()), p.boxes.len());
}

#[test]
fn quads_skip_separators() {
    let mut p = PageText::default();
    for (i, c) in "12\t34".chars().enumerate() {
        p.push_char(c, if c == '\t' { None } else { Some(q(i as f32)) });
    }
    let qs = p.quads(0..5);
    assert_eq!(qs.len(), 4);
    assert_eq!(qs[2].quad[0][0], 3.0);
}
