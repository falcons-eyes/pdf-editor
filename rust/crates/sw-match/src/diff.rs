//! Deciding whether a line changed: the recognizer is asked how likely the photo's crop is to read the
//! original line and how likely it reads what was seen (LR = log P(seen) − log P(original)). OCR wobble
//! gives a small LR; a real edit a large one. Money, dates, accounts and names need a wider margin either
//! way, and a read that is not a valid value is never "changed" (it goes to "needs a look").

use crate::validate;
use image::RgbaImage;
use sw_ocr::Quad;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Kind {
    Amount,
    Date,
    Account,
    Name,
    Other,
}

/// What a line's text is mostly about (account, then date, amount, name).
pub fn kind_of(text: &str) -> Kind {
    if validate::account_re().find_iter(text).any(|m| (10..=14).contains(&m.as_str().chars().filter(|c| c.is_ascii_digit()).count())) {
        Kind::Account
    } else if validate::date_re().is_match(text) {
        Kind::Date
    } else if validate::amount_re().is_match(text) {
        Kind::Amount
    } else if validate::name_re().is_match(text) {
        Kind::Name
    } else {
        Kind::Other
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Decision {
    Same,
    Changed,
    NeedsCheck,
    /// The line is outside the photo.
    Unseen,
}

/// What a scorer could say about a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ScoreOut {
    /// log P(seen) − log P(original) from CTC.
    Lr(f32),
    /// No probabilities (Vision): whether the original string is among the engine's readings.
    Alternatives(bool),
}

pub trait Scorer {
    fn score(&self, img: &RgbaImage, region: &Quad, orig: &str, seen: &str, alternatives: &[String]) -> ScoreOut;
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

#[cfg(feature = "paddle-rec")]
impl Scorer for sw_ocr::paddle::PaddleEngine {
    fn score(&self, img: &RgbaImage, region: &Quad, orig: &str, seen: &str, _alternatives: &[String]) -> ScoreOut {
        match (self.score_text(img, region, orig), self.score_text(img, region, seen)) {
            (Ok(o), Ok(s)) if o.lp_text.is_finite() && s.lp_text.is_finite() => ScoreOut::Lr(s.lp_text - o.lp_text),
            // the crop cannot even hold the original string (cut off, unreadable): not evidence of an edit
            _ => ScoreOut::Alternatives(false),
        }
    }
}

/// The scorer when the Paddle recognizer is not built in (Mac App Store without it): never "changed".
pub struct VisionAlternatives;

impl Scorer for VisionAlternatives {
    fn score(&self, _img: &RgbaImage, _region: &Quad, orig: &str, seen: &str, alternatives: &[String]) -> ScoreOut {
        let o = squash(orig);
        ScoreOut::Alternatives(squash(seen) == o || alternatives.iter().any(|a| squash(a) == o))
    }
}

/// LR bands, tuned on seed-1 photos: a single changed character scores about ln(p/(1−p)) ≈ 2.5–4 on a phone
/// photo, OCR wobble stays under 1.5.
pub const STRICT_SAME: f32 = 1.0;
pub const STRICT_CHANGED: f32 = 2.5;
pub const PLAIN_SAME: f32 = 1.5;
pub const PLAIN_CHANGED: f32 = 3.0;

const NEGATIONS: [&str; 10] = ["안", "못", "없", "아니", "不", "not", "no", "may", "shall", "할 수"];

fn negation_flip(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    NEGATIONS.iter().any(|w| a.matches(w).count() != b.matches(w).count())
}

pub(crate) fn edit(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = d[0];
        d[0] = i;
        for j in 1..=b.len() {
            let cur = d[j];
            d[j] = (d[j] + 1).min(d[j - 1] + 1).min(prev + usize::from(a[i - 1] != b[j - 1]));
            prev = cur;
        }
    }
    d[b.len()]
}

/// The decision for one line. `pii`: for a line whose personal number is stored only as a hash, whether the
/// seen number hashes the same.
pub fn decide(orig: &str, seen: &str, kind: Kind, score: ScoreOut, pii: Option<bool>) -> Decision {
    if let Some(eq) = pii {
        return if eq {
            Decision::Same
        } else if !sw_index::pii::pii_spans(seen).is_empty() {
            Decision::Changed
        } else {
            Decision::NeedsCheck
        };
    }
    if squash(orig) == squash(seen) {
        return Decision::Same;
    }
    match score {
        ScoreOut::Alternatives(true) => Decision::Same,
        ScoreOut::Alternatives(false) => Decision::NeedsCheck,
        ScoreOut::Lr(lr) => {
            // the strict bands guard numbers: on an amount, date or account line whose digits all read the same,
            // the difference is in the words around them and the plain bands judge it (a heavy blur turns 납기
            // into 남기; that is no edit to the date)
            let digits = |t: &str| t.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
            let numbers_same = matches!(kind, Kind::Amount | Kind::Date | Kind::Account) && digits(orig) == digits(seen);
            let strict = kind != Kind::Other && !numbers_same;
            if strict {
                if lr < STRICT_SAME {
                    Decision::Same
                } else if lr > STRICT_CHANGED && validate::passes(kind, seen) {
                    Decision::Changed
                } else {
                    Decision::NeedsCheck
                }
            } else if lr < PLAIN_SAME {
                Decision::Same
            } else if lr > PLAIN_CHANGED && (edit(&squash(orig), &squash(seen)) >= 3 || negation_flip(orig, seen)) {
                Decision::Changed
            } else {
                Decision::NeedsCheck
            }
        }
    }
}
