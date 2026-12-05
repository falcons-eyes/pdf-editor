mod common;
use common::*;
use sw_ocr::field::{specs, spec, Check};

#[cfg(feature = "paddle")]
mod decode {
    use sw_ocr::field::{constrained_decode, spec};
    use sw_ocr::paddle::rec::Logits;

    /// dict: "0".."9", "-", "O"; classes: 0 blank, 1..=12 the dict, 13 space.
    fn dict() -> Vec<String> {
        let mut d: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        d.push("-".into());
        d.push("O".into());
        d
    }
    fn class(c: char) -> usize {
        match c {
            '0'..='9' => c as usize - '0' as usize + 1,
            '-' => 11,
            'O' => 12,
            _ => 0,
        }
    }
    /// One frame per char with `blank` between; each frame puts `p` on its char and the rest on `alt` (or blank).
    fn logits(frames: &[(char, f32, char)]) -> Logits {
        let classes = 14;
        let mut data = Vec::new();
        for &(c, p, alt) in frames {
            let mut row = vec![0.0f32; classes];
            row[class(c)] = p;
            row[class(alt)] += 1.0 - p;
            data.extend(row);
            let mut b = vec![0.0f32; classes];
            b[0] = 1.0;
            data.extend(b);
        }
        Logits { frames: frames.len() * 2, classes, data }
    }

    #[test]
    fn pattern_turns_letter_o_into_zero() {
        let s = "9OO101-1234567";
        let l = logits(&s.chars().map(|c| if c == 'O' { ('O', 0.6, '0') } else { (c, 0.99, ' ') }).collect::<Vec<_>>());
        let (text, margin, spans) = constrained_decode(&l, &dict(), spec("rrn").unwrap()).expect("a read");
        assert_eq!(text, "900101-1234567");
        assert!(margin < 1.0 && margin > 0.0, "{margin}");
        assert_eq!(spans.len(), 14);
    }

    /// The likeliest 16 digits fail Luhn ("4111111121111111"); the read is the likeliest that passes.
    #[test]
    fn card_reads_pass_luhn() {
        let s = "4111111121111111";
        let l = logits(&s.chars().enumerate().map(|(i, c)| if i == 8 { (c, 0.6, '1') } else { (c, 0.99, ' ') }).collect::<Vec<_>>());
        let (text, margin, _) = constrained_decode(&l, &dict(), spec("card").unwrap()).expect("a read");
        assert_eq!(text, "4111111111111111");
        assert!(margin < 1.0 && margin > 0.0, "{margin}");
    }

    #[test]
    fn impossible_pattern_reads_nothing() {
        let l = logits(&"12-34".chars().map(|c| (c, 0.99, ' ')).collect::<Vec<_>>());
        assert!(constrained_decode(&l, &dict(), spec("rrn").unwrap()).is_none());
    }

    #[test]
    fn exact_read_has_full_margin() {
        let l = logits(&"010-1234-5678".chars().map(|c| (c, 1.0, ' ')).collect::<Vec<_>>());
        let (text, margin, _) = constrained_decode(&l, &dict(), spec("phone").unwrap()).unwrap();
        assert_eq!(text, "010-1234-5678");
        assert!((margin - 1.0).abs() < 1e-5, "{margin}");
    }
}

#[test]
fn checks_digits() {
    assert_eq!(spec("card").unwrap().check, Check::Luhn);
    assert!(spec("card").unwrap().passes("4111 1111 1111 1111"));
    assert!(!spec("card").unwrap().passes("4111 1111 1111 1112"));
    assert!(spec("bizno").unwrap().passes("123-45-67891") == sw_ocr::field::biz_ok("1234567891"));
    assert!(spec("account").unwrap().passes("110-234-567890"));
    assert!(!spec("account").unwrap().passes("110-234"));
    assert!(spec("rrn").unwrap().passes("900101-1234567"));
    assert_eq!(specs().len(), 5);
}

/// One separator all the way, as the page's card pattern wants: a read with a lost space doesn't count as a card
/// yet, so the re-read gets to put the shape right.
#[test]
fn card_groups_share_one_separator() {
    let card = spec("card").unwrap();
    for ok in ["4111 1111 1111 1111", "4111-1111-1111-1111", "4111111111111111"] {
        assert!(card.passes(ok), "{ok}");
    }
    for mixed in ["4111 1111 11111111", "41111111 11111111", "4111-1111 1111-1111", "411111111111 1111"] {
        assert!(!card.passes(mixed), "{mixed}");
    }
}

/// A registration number drawn at 30 px, saved as JPEG quality 40, and the crop around it.
fn noisy_number() -> (image::RgbaImage, Quad) {
    let mut img = white(600, 120);
    let d = draw(&mut img, &font(), "900101-1234567", 30.0, 40.0, 40.0);
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 40).encode_image(&image::DynamicImage::ImageRgba8(img).to_rgb8()).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().to_rgba8();
    let q = d.quad;
    (img, [[q[0][0] - 8.0, q[0][1] - 6.0], [q[1][0] + 8.0, q[1][1] - 6.0], [q[2][0] + 8.0, q[2][1] + 6.0], [q[3][0] - 8.0, q[3][1] + 6.0]])
}

#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn paddle_reads_a_noisy_number() {
    use sw_ocr::OcrEngine;
    let (img, region) = noisy_number();
    let e = sw_ocr::paddle::PaddleEngine::load(&sw_ocr::paddle::models::ModelFiles::in_dir(&sw_ocr::paddle::models::ModelFiles::default_dir()), Default::default()).unwrap();
    let r = e.read_field(&sw_ocr::FieldRequest { image: &img, region, spec: spec("rrn").unwrap() }).unwrap();
    assert_eq!(r.text.as_deref(), Some("900101-1234567"));
    assert_eq!(r.chars.len(), 14);
}

#[cfg(all(target_vendor = "apple", feature = "vision"))]
#[test]
fn vision_reads_a_noisy_number() {
    use sw_ocr::OcrEngine;
    let (img, region) = noisy_number();
    let e = sw_ocr::vision::VisionEngine::new().unwrap();
    let r = e.read_field(&sw_ocr::FieldRequest { image: &img, region, spec: spec("rrn").unwrap() }).unwrap();
    assert_eq!(r.text.as_deref(), Some("900101-1234567"));
}
