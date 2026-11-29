#![cfg(feature = "ocr")]
use std::collections::HashMap;
use sw_bench::ocr::fixtures::{clean_set, Fixture};
use sw_bench::ocr::score::{report, score, Targets};
use sw_ocr::{CharBox, FieldRead, FieldRequest, OcrEngine, OcrLine, OcrPage, OcrRequest, Result};

/// An engine that "reads" each fixture's true lines, optionally dropping every third digit.
struct Oracle {
    truth: HashMap<u64, Vec<OcrLine>>,
    drop_digits: bool,
}

fn key(img: &image::RgbaImage) -> u64 {
    img.as_raw().iter().step_by(97).fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3))
}

impl Oracle {
    fn new(set: &[Fixture], drop_digits: bool) -> Self {
        let truth = set
            .iter()
            .map(|f| {
                let lines = f
                    .lines
                    .iter()
                    .map(|l| OcrLine {
                        text: l.text.clone(),
                        quad: l.quad,
                        conf: 1.0,
                        chars: l.glyphs.iter().map(|q| CharBox { quad: *q, estimated: false }).collect(),
                        alternatives: vec![],
                    })
                    .collect();
                (key(&f.image), lines)
            })
            .collect();
        Oracle { truth, drop_digits }
    }
}

impl OcrEngine for Oracle {
    fn read(&self, req: &OcrRequest) -> Result<OcrPage> {
        let mut lines = self.truth[&key(req.image)].clone();
        if self.drop_digits {
            for l in &mut lines {
                let mut n = 0;
                let keep: Vec<bool> = l.text.chars().map(|c| !(c.is_ascii_digit() && { n += 1; n % 3 == 0 })).collect();
                l.text = l.text.chars().zip(&keep).filter(|(_, k)| **k).map(|(c, _)| c).collect();
                l.chars = l.chars.iter().zip(&keep).filter(|(_, k)| **k).map(|(c, _)| *c).collect();
            }
        }
        Ok(OcrPage { width: req.image.width(), height: req.image.height(), lines, engine: "oracle" })
    }
    fn read_field(&self, _: &FieldRequest) -> Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "oracle"
    }
}

#[test]
fn perfect_reads_pass() {
    let set = clean_set(1);
    let s = score(&Oracle::new(&set, false), &set);
    for (what, (found, total)) in &s.found {
        assert_eq!(found, total, "{what}");
    }
    assert!(s.covered_min >= 0.98, "{}", s.covered_min);
    assert!(s.cer < 1e-6, "{}", s.cer);
    let r = report(&[("oracle", Targets::CLEAN, s)]);
    assert!(r.contains("PASS") && !r.contains("FAIL"), "{r}");
}

#[test]
fn dropped_digits_fail() {
    let set = clean_set(1);
    let s = score(&Oracle::new(&set, true), &set);
    assert!(s.found.values().any(|(f, t)| f < t));
    assert!(report(&[("oracle", Targets::CLEAN, s)]).contains("FAIL"));
}
