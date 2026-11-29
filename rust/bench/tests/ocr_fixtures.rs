#![cfg(feature = "ocr")]
use sw_bench::ocr::fixtures::{clean_set, luhn_ok, photo_set, Kind};

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn hash(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

#[test]
fn clean_set_covers_every_kind() {
    let set = clean_set(1);
    assert!(set.len() >= 30, "{}", set.len());
    for k in [Kind::IdCard, Kind::License, Kind::BankBook, Kind::BizReg, Kind::Payslip, Kind::Letter] {
        assert!(set.iter().any(|f| f.kind == k), "{k:?}");
    }
    assert!(set.iter().all(|f| !f.targets.is_empty()));
}

#[test]
fn targets_have_valid_formats() {
    for f in clean_set(1) {
        for t in &f.targets {
            let d = digits(&t.text);
            match t.what {
                "rrn" => assert!(t.text.len() == 14 && t.text.as_bytes()[6] == b'-' && d.len() == 13, "{}", t.text),
                "phone" => assert!(d.starts_with('0') && (9..=11).contains(&d.len()), "{}", t.text),
                "account" => assert!((10..=14).contains(&d.len()), "{}", t.text),
                "card" => assert!(d.len() == 16 && luhn_ok(&d), "{}", t.text),
                other => panic!("unknown target kind {other}"),
            }
            // the target's text is on one of the fixture's lines
            assert!(f.lines.iter().any(|l| l.text.contains(&t.text)), "{}: {}", f.name, t.text);
        }
    }
}

#[test]
fn same_seed_same_images() {
    let (a, b) = (clean_set(7), clean_set(7));
    for (x, y) in a.iter().zip(&b) {
        assert_eq!(hash(x.image.as_raw()), hash(y.image.as_raw()), "{}", x.name);
    }
    let (p, q) = (photo_set(7), photo_set(7));
    assert_eq!(hash(p[0].image.as_raw()), hash(q[0].image.as_raw()));
}

#[test]
fn photo_targets_stay_inside() {
    for f in photo_set(3) {
        let (w, h) = (f.image.width() as f32, f.image.height() as f32);
        for t in &f.targets {
            for p in t.quad {
                assert!(p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= w && p[1] <= h, "{}: {:?}", f.name, t.quad);
            }
        }
    }
}
