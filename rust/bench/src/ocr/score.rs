//! Scoring an engine on fixtures against the owner's targets (spec "Testing and measurement").
//!
//! "Found": a match of the target's kind in the page text whose digits equal the target's. The matcher mirrors
//! the shapes of `findInText` (web/pdf-editor.html) closely enough for these fixtures. "Covered": the share of
//! the target's ink box inside the cover box the app would draw (the matched characters' bounding box, padded as
//! `textBoxes` pads it).

use super::fixtures::Fixture;
use regex::Regex;
use std::collections::BTreeMap;
use std::time::Instant;
use sw_model::PageText;
use sw_ocr::pipeline::{PageResult, Pipeline, PipelineOptions};
use sw_ocr::{OcrEngine, OcrRequest, Quad};

#[derive(Clone, Debug, Default)]
pub struct Score {
    /// Per target kind: (found, total).
    pub found: BTreeMap<&'static str, (usize, usize)>,
    pub covered_mean: f32,
    pub covered_min: f32,
    pub cer: f32,
    pub ms_per_page_p50: f32,
    pub ms_per_page_max: f32,
    pub failed_reads: usize,
    /// `fixture: target` for every target not found, with the page text's line that came closest.
    pub misses: Vec<String>,
}

/// Pass marks for one fixture set.
#[derive(Clone, Copy, Debug)]
pub struct Targets {
    pub name: &'static str,
    pub found: f32,
    pub covered: f32,
    pub ms: f32,
}

impl Targets {
    pub const CLEAN: Targets = Targets { name: "clean", found: 0.99, covered: 0.98, ms: 1000.0 };
    pub const PHOTO: Targets = Targets { name: "photo", found: 0.95, covered: 0.98, ms: 1000.0 };
}

fn patterns() -> Vec<(&'static str, Regex)> {
    let re = |s: &str| Regex::new(s).unwrap();
    vec![
        ("rrn", re(r"\d{6} ?[-–]? ?[1-8]\d{6}")),
        ("card", re(r"\d{4}[ -]?\d{4}[ -]?\d{4}[ -]?\d{4}")),
        ("phone", re(r"(?:\+82[ -]?1|01)[016789][ .-]?\d{3,4}[ .-]?\d{4}|0(?:2|[3-6][1-5]|70)[ .-]?\d{3,4}[ .-]\d{4}")),
        ("account", re(r"\d{2,6}(?:-\d{2,7}){1,4}|\d{10,14}")),
    ]
}

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn bbox(qs: &[Quad]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for q in qs {
        for p in q {
            b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
        }
    }
    b
}

fn in_quad(q: &Quad, x: f32, y: f32) -> bool {
    let mut sign = 0.0f32;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let c = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        if c != 0.0 {
            if sign != 0.0 && c.signum() != sign {
                return false;
            }
            sign = c.signum();
        }
    }
    true
}

/// The cover box the app draws over matched characters: their bounding box grown by `max(1.5, 0.14 x height)`
/// on every side, as `textBoxes` in web/pdf-editor.html does for real text.
/// The cover box for characters found by OCR in a photo: their boxes are estimates (tilt, blur, the detector's
/// margin), so it grows by `max(2, 0.25 x height)`, not the text layer's 0.14. The app pads OCR finds the same way.
pub(crate) fn cover_box_ocr(qs: &[Quad]) -> [f32; 4] {
    let b = bbox(qs);
    let pad = (0.25 * (b[3] - b[1])).max(2.0);
    [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]
}

pub(crate) fn cover_box(qs: &[Quad]) -> [f32; 4] {
    let b = bbox(qs);
    let pad = (0.14 * (b[3] - b[1])).max(1.5);
    [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad]
}

/// Share of `target`'s pixels inside the rectangle `cover`.
pub(crate) fn coverage(target: &Quad, cover: [f32; 4]) -> f32 {
    let b = bbox(&[*target]);
    let (mut all, mut inside) = (0usize, 0usize);
    for y in b[1].floor() as i32..=b[3].ceil() as i32 {
        for x in b[0].floor() as i32..=b[2].ceil() as i32 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            if in_quad(target, fx, fy) {
                all += 1;
                if fx >= cover[0] && fx <= cover[2] && fy >= cover[1] && fy <= cover[3] {
                    inside += 1;
                }
            }
        }
    }
    if all == 0 { 1.0 } else { inside as f32 / all as f32 }
}

/// Best coverage of `target` by any match of its kind with the same digits; None if none matches.
fn find(text: &PageText, re: &Regex, target: &super::fixtures::Target) -> Option<f32> {
    find_by(text, re, target, cover_box)
}

/// [`find`] with the cover box drawn by `cover` (the page pads OCR matches more: [`cover_box_ocr`]).
fn find_by(text: &PageText, re: &Regex, target: &super::fixtures::Target, cover: fn(&[Quad]) -> [f32; 4]) -> Option<f32> {
    let want = digits(&target.text);
    re.find_iter(&text.text)
        .filter(|m| digits(m.as_str()) == want)
        .map(|m| {
            let (s, e) = (text.char_index(m.start()), text.char_index(m.end()));
            let qs: Vec<Quad> = text.quads(s..e).into_iter().map(|c| c.quad).collect();
            if qs.is_empty() { 0.0 } else { coverage(&target.quad, cover(&qs)) }
        })
        .reduce(f32::max)
}

fn cer(truth: &str, got: &str) -> f32 {
    let a: Vec<char> = truth.chars().collect();
    let b: Vec<char> = got.chars().collect();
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
    d[b.len()] as f32 / a.len().max(1) as f32
}

/// Field re-read candidates the way a find port would raise them: a run of 9 to 16 digits (with spaces, dots or
/// hyphens) that the strict patterns may have missed, re-read with every spec whose digit count fits.

/// [`score`] through the pipeline: free read, then re-reads of loose candidates; a target counts as found
/// from the page text or from a field read with the same digits.
pub fn score_with_priors(engine: &dyn OcrEngine, set: &[Fixture]) -> Score {
    let pats = patterns();
    let p = Pipeline::new(engine, PipelineOptions::default());
    let mut s = Score { covered_min: 1.0, ..Score::default() };
    let (mut covers, mut cers, mut times) = (Vec::new(), Vec::new(), Vec::new());
    for f in set {
        let t = Instant::now();
        let res = p.run_photo(&f.image, &|_, text| sw_ocr::numbers::number_candidates(text));
        times.push(t.elapsed().as_secs_f32() * 1000.0);
        let (text, fields) = match res {
            Ok(PageResult::Read { text, fields, .. }) => (text, fields),
            _ => {
                s.failed_reads += 1;
                (PageText::default(), vec![])
            }
        };
        let mut lines: Vec<_> = f.lines.iter().collect();
        lines.sort_by(|a, b| a.quad[0][1].total_cmp(&b.quad[0][1]));
        cers.push(cer(&lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"), &text.text));
        for target in &f.targets {
            let re = &pats.iter().find(|(k, _)| *k == target.what).expect("pattern").1;
            let e = s.found.entry(target.what).or_insert((0, 0));
            e.1 += 1;
            let want = digits(&target.text);
            let from_fields = fields
                .iter()
                .filter(|(_, r)| r.text.as_deref().map(digits).as_deref() == Some(want.as_str()) && !r.chars.is_empty())
                .map(|(_, r)| coverage(&target.quad, cover_box(&r.chars.iter().map(|c| c.quad).collect::<Vec<_>>())))
                .reduce(f32::max);
            match find(&text, re, target).into_iter().chain(from_fields).reduce(f32::max) {
                Some(c) => {
                    e.0 += 1;
                    covers.push(c);
                }
                None => s.misses.push(format!("{}: {} {}", f.name, target.what, target.text)),
            }
        }
    }
    s.cer = cers.iter().sum::<f32>() / cers.len().max(1) as f32;
    s.covered_mean = covers.iter().sum::<f32>() / covers.len().max(1) as f32;
    s.covered_min = covers.iter().copied().fold(1.0, f32::min);
    times.sort_by(f32::total_cmp);
    s.ms_per_page_p50 = times.get(times.len() / 2).copied().unwrap_or(0.0);
    s.ms_per_page_max = times.last().copied().unwrap_or(0.0);
    s
}

pub fn score(engine: &dyn OcrEngine, set: &[Fixture]) -> Score {
    let pats = patterns();
    let mut s = Score { covered_min: 1.0, ..Score::default() };
    let (mut covers, mut cers, mut times) = (Vec::new(), Vec::new(), Vec::new());
    for f in set {
        let t = Instant::now();
        let page = engine.read(&OcrRequest { image: &f.image, roi: None, words: &[] });
        times.push(t.elapsed().as_secs_f32() * 1000.0);
        let text = match page {
            Ok(p) => p.to_page_text(1.0),
            Err(_) => {
                s.failed_reads += 1;
                PageText::default()
            }
        };
        let mut lines: Vec<_> = f.lines.iter().collect();
        lines.sort_by(|a, b| a.quad[0][1].total_cmp(&b.quad[0][1]));
        let truth: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        cers.push(cer(&truth.join("\n"), &text.text));
        for target in &f.targets {
            let re = &pats.iter().find(|(k, _)| *k == target.what).expect("pattern").1;
            let e = s.found.entry(target.what).or_insert((0, 0));
            e.1 += 1;
            if let Some(c) = find(&text, re, target) {
                e.0 += 1;
                covers.push(c);
            } else {
                let tail: String = digits(&target.text).chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                let near = text.text.lines().find(|l| digits(l).contains(&tail)).unwrap_or("(no line)");
                s.misses.push(format!("{}: {} {} → {near:?}", f.name, target.what, target.text));
            }
        }
    }
    s.cer = cers.iter().sum::<f32>() / cers.len().max(1) as f32;
    s.covered_mean = covers.iter().sum::<f32>() / covers.len().max(1) as f32;
    s.covered_min = covers.iter().copied().fold(1.0, f32::min);
    times.sort_by(f32::total_cmp);
    s.ms_per_page_p50 = times.get(times.len() / 2).copied().unwrap_or(0.0);
    s.ms_per_page_max = times.last().copied().unwrap_or(0.0);
    s
}

/// What the apps get: [`sw_ocr_bridge::read_image_with`] (the pipeline's free read with the confirmed re-reads
/// spliced in), then the page's find over that text, covered with the page's OCR padding ([`cover_box_ocr`]).
pub fn score_bridge(engine: &dyn OcrEngine, set: &[Fixture]) -> Score {
    let pats = patterns();
    let mut s = Score { covered_min: 1.0, ..Score::default() };
    let (mut covers, mut cers, mut times) = (Vec::new(), Vec::new(), Vec::new());
    for f in set {
        let t = Instant::now();
        let text = sw_ocr_bridge::read_image_with(engine, &f.image, &[]).unwrap_or_else(|_| {
            s.failed_reads += 1;
            PageText::default()
        });
        times.push(t.elapsed().as_secs_f32() * 1000.0);
        let mut lines: Vec<_> = f.lines.iter().collect();
        lines.sort_by(|a, b| a.quad[0][1].total_cmp(&b.quad[0][1]));
        cers.push(cer(&lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n"), &text.text));
        for target in &f.targets {
            let re = &pats.iter().find(|(k, _)| *k == target.what).expect("pattern").1;
            let e = s.found.entry(target.what).or_insert((0, 0));
            e.1 += 1;
            match find_by(&text, re, target, cover_box_ocr) {
                Some(c) => {
                    e.0 += 1;
                    covers.push(c);
                }
                None => s.misses.push(format!("{}: {} {}", f.name, target.what, target.text)),
            }
        }
    }
    s.cer = cers.iter().sum::<f32>() / cers.len().max(1) as f32;
    s.covered_mean = covers.iter().sum::<f32>() / covers.len().max(1) as f32;
    s.covered_min = covers.iter().copied().fold(1.0, f32::min);
    times.sort_by(f32::total_cmp);
    s.ms_per_page_p50 = times.get(times.len() / 2).copied().unwrap_or(0.0);
    s.ms_per_page_max = times.last().copied().unwrap_or(0.0);
    s
}

/// One Markdown table: a row per (engine, set) with PASS or FAIL against that set's targets.
/// Found must reach the mark for every kind; every found target must be covered to the mark; p50 time under it.
pub fn report(rows: &[(&str, Targets, Score)]) -> String {
    let mut out = String::from("| engine | set | rrn | card | account | phone | covered (min / mean) | CER | ms/page p50 / max | result |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for (engine, t, s) in rows {
        let cell = |k: &str| match s.found.get(k) {
            Some((f, n)) => format!("{f}/{n}"),
            None => "-".into(),
        };
        let found_ok = s.found.values().all(|(f, n)| *n == 0 || *f as f32 / *n as f32 >= t.found);
        let pass = found_ok && s.covered_min >= t.covered && s.ms_per_page_p50 <= t.ms && s.failed_reads == 0;
        out.push_str(&format!(
            "| {engine} | {} | {} | {} | {} | {} | {:.3} / {:.3} | {:.3} | {:.0} / {:.0} | {} |\n",
            t.name,
            cell("rrn"),
            cell("card"),
            cell("account"),
            cell("phone"),
            s.covered_min,
            s.covered_mean,
            s.cer,
            s.ms_per_page_p50,
            s.ms_per_page_max,
            if pass { "PASS" } else { "FAIL" }
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_row_meets_the_bar() {
        let dir = sw_ocr::paddle::models::ModelFiles::default_dir();
        let e = sw_ocr::paddle::PaddleEngine::load(&sw_ocr::paddle::models::ModelFiles::in_dir(&dir), Default::default()).expect("paddle models");
        let s = score_bridge(&e, &super::super::fixtures::clean_set(1));
        assert!(s.found.values().all(|(f, n)| f == n), "{:?} misses {:?}", s.found, s.misses);
        assert!(s.covered_min >= 0.98, "covered min {}", s.covered_min);
        assert_eq!(s.failed_reads, 0);
    }
}



