//! The top-level check: returned pages → which original page each is → line by line, what changed.

use crate::align::homography;
use crate::diff::{decide, kind_of, Decision, Kind, Scorer};
use crate::ink::Ink;
use crate::pair::{pair_pages, Returned};
use crate::print::DocPrint;
use crate::quality::Quality;
use crate::Result;
use image::RgbaImage;
use sw_index::IndexKey;
use sw_ocr::{OcrEngine, Quad};

/// An original: its fingerprint, and the PDF when it is still around (needed for ink and restored copies).
#[derive(Clone, Debug)]
pub struct Original {
    pub print: DocPrint,
    pub pdf: Option<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Verdict {
    Same,
    InkOnly,
    Changed,
    NeedsCheck,
    NoMatch,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Change {
    pub page: usize,
    pub orig_text: String,
    pub seen_text: String,
    pub kind: Kind,
    pub lr: Option<f32>,
    pub decision: Decision,
    /// x0, y0, x1, y1 in the original page's points.
    pub box_orig: [f32; 4],
    /// The returned line's place in the photo (pixels); the original line's mapped place when nothing was read.
    pub box_seen: Quad,
}

#[derive(Clone, Debug)]
pub struct PageResult {
    pub returned: usize,
    pub original_doc: Option<usize>,
    pub original_page: Option<usize>,
    /// Lines that are not plainly the same (changed, needs a look, out of the photo), money and dates first.
    pub changes: Vec<Change>,
    pub ink: Vec<Ink>,
    pub quality: Quality,
}

#[derive(Clone, Debug)]
pub struct RoundTrip {
    pub verdict: Verdict,
    /// False when the original PDF was not available (ink could not be compared).
    pub ink_checked: bool,
    pub pages: Vec<PageResult>,
    /// (original document, page) with no returned page.
    pub missing_pages: Vec<(usize, usize)>,
}

fn quad_bounds(q: &Quad) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in q {
        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
    }
    b
}

fn iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let iw = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let ih = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let i = iw * ih;
    let u = (a[2] - a[0]) * (a[3] - a[1]) + (b[2] - b[0]) * (b[3] - b[1]) - i;
    if u <= 0.0 { 0.0 } else { i / u }
}

fn rect(b: [f32; 4]) -> Quad {
    [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
}

fn is_hashed(text: &str) -> bool {
    text.split('#').skip(1).any(|t| t.len() >= 64 && t[..64].chars().all(|c| c.is_ascii_hexdigit()))
}

fn regex_hash() -> &'static regex::Regex {
    static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| regex::Regex::new("#[0-9a-f]{64}").unwrap())
}

fn kind_rank(k: Kind) -> u8 {
    match k {
        Kind::Amount | Kind::Date => 0,
        Kind::Account => 1,
        Kind::Name => 2,
        Kind::Other => 3,
    }
}

fn hashes_in(t: &str) -> Vec<String> {
    t.split('#').skip(1).filter_map(|h| h.get(..64).map(str::to_string)).collect()
}

/// A line whose personal numbers are stored only as hashes (a device record): the numbers compare by HMAC.
/// The rest of the line (outside the numbers) must match too, else it needs a look; without the key nothing
/// can be compared and it needs a look.
/// Whether `piece` (spacing ignored) reads as part of `line`: some stretch of `line` as long as `piece` is within
/// one edit in five of it. On a line whose personal number is kept only as a hash, the hash and the piece's
/// digits and dashes are left out of the comparison.
fn fragment_of(piece: &str, line: &str) -> bool {
    let hashed = is_hashed(line);
    let line = if hashed { regex_hash().replace_all(line, "").into_owned() } else { line.to_string() };
    let p: Vec<char> = piece.chars().filter(|c| !c.is_whitespace() && !(hashed && (c.is_ascii_digit() || *c == '-'))).collect();
    let l: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    if hashed && p.iter().filter(|c| c.is_alphanumeric()).count() < 3 {
        return true;
    }
    if p.is_empty() || p.len() > l.len() + 1 {
        return false;
    }
    let ps: String = p.iter().collect();
    let n = p.len().min(l.len());
    (0..=l.len() - n).any(|s| crate::diff::edit(&ps, &l[s..s + n].iter().collect::<String>()) <= p.len() / 5)
}

pub fn pii_line_decision(orig: &str, seen: &str, key: Option<&IndexKey>) -> Decision {
    let Some(k) = key else { return Decision::NeedsCheck };
    let masked_seen = sw_index::pii::mask_pii(seen, k);
    let seen_h = hashes_in(&masked_seen);
    let eq = hashes_in(orig).iter().all(|h| seen_h.contains(h));
    if !eq {
        return decide(orig, seen, Kind::Other, crate::diff::ScoreOut::Alternatives(false), Some(false));
    }
    let rest = |t: &str| -> String {
        let mut out = String::new();
        let mut it = t.split('#');
        out.push_str(it.next().unwrap_or(""));
        for part in it {
            out.push_str(part.get(64..).unwrap_or(""));
        }
        out.chars().filter(|c| !c.is_whitespace()).collect()
    };
    if rest(orig) == rest(&masked_seen) { Decision::Same } else { Decision::NeedsCheck }
}

/// Check returned pages (photos or scan pages) against originals.
pub fn check_returned(engine: &dyn OcrEngine, scorer: &dyn Scorer, originals: &[Original], returned: &[RgbaImage], key: Option<&IndexKey>) -> Result<RoundTrip> {
    let read: Vec<Returned> = returned.iter().map(|img| Returned::read(engine, img)).collect::<Result<_>>()?;
    let prints: Vec<DocPrint> = originals.iter().map(|o| o.print.clone()).collect();
    let (pairs, missing_pages) = pair_pages(&prints, &read);
    let mut pages = Vec::new();
    let mut all_ink_ok = true;
    for (r, pair) in pairs.iter().enumerate() {
        let ret = &read[r];
        let Some(pair) = pair else {
            pages.push(PageResult { returned: r, original_doc: None, original_page: None, changes: vec![], ink: vec![], quality: ret.image.as_ref().map(crate::quality::assess).unwrap_or_default() });
            continue;
        };
        let page = &prints[pair.original_doc].pages[pair.original_page];
        let (pw, ph) = page.size_pt;
        let orig_box = |i: usize| {
            let b = page.lines[i].bbox;
            [b[0] * pw, b[1] * ph, b[2] * pw, b[3] * ph]
        };
        // photo px → original pt, from the corners of confidently paired lines
        let mut pts = Vec::new();
        // left end, centre and right end of each paired line (less sensitive to how tall each side's box is)
        let marks = |b: [f32; 4]| [[b[0], (b[1] + b[3]) / 2.0], [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], [b[2], (b[1] + b[3]) / 2.0]];
        for &(i, j, _) in &pair.line_pairs {
            let (o, r) = (marks(orig_box(i)), marks(quad_bounds(&ret.lines[j].1)));
            for k in 0..3 {
                pts.push((r[k], o[k]));
            }
        }
        // the paper's own corners pin the far parts of the page, when the photo shows its outline and the
        // outline roughly agrees (within 6% of the page diagonal) with the fit from the text lines alone, which
        // drifts on parts of the page far from any text
        let from_lines = homography(&pts, 500, 6.0);
        if let (Some(img), Some(h0)) = (ret.image.as_ref(), from_lines) {
            let aspect = pw.max(ph) / pw.min(ph);
            if let Some(q) = sw_ocr::rectify::find_document(img, aspect) {
                let page_corners = [[0.0, 0.0], [pw, 0.0], [pw, ph], [0.0, ph]];
                let agrees = (0..4).all(|k| {
                    let (x, y) = h0 * (q[k][0], q[k][1]);
                    ((x - page_corners[k][0]).powi(2) + (y - page_corners[k][1]).powi(2)).sqrt() < 0.06 * (pw * pw + ph * ph).sqrt()
                });
                if agrees {
                    for _ in 0..6 {
                        for k in 0..4 {
                            pts.push((q[k], page_corners[k]));
                        }
                    }
                }
            }
        }
        let to_orig = homography(&pts, 500, 6.0);
        let to_photo = to_orig.map(|h| h.invert());
        let (iw, ih) = ret.image.as_ref().map(|im| (im.width() as f32, im.height() as f32)).unwrap_or((f32::MAX, f32::MAX));
        let mut changes = Vec::new();
        let mut used = vec![false; ret.lines.len()];
        for i in 0..page.lines.len() {
            let orig_text = &page.lines[i].text;
            let ob = orig_box(i);
            let mapped: Option<Quad> = to_photo.map(|h| rect(ob).map(|p| {
                let (x, y) = h * (p[0], p[1]);
                [x, y]
            }));
            // the returned line at its place (once the page is aligned), else the confident text pair: identical
            // lines elsewhere on the page must not take an edited line's report
            let geo = to_orig.and_then(|h| {
                (0..ret.lines.len())
                    .filter(|&j| !used[j])
                    .map(|j| {
                        let q = ret.lines[j].1.map(|p| {
                            let (x, y) = h * (p[0], p[1]);
                            [x, y]
                        });
                        (j, iou(quad_bounds(&q), ob))
                    })
                    .filter(|(_, s)| *s >= 0.3)
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(j, _)| j)
            });
            let j = geo.or_else(|| pair.line_pairs.iter().find(|p| p.0 == i && !used[p.1]).map(|p| p.1));
            let visible = mapped.map(|q| q.iter().all(|p| p[0] >= -2.0 && p[1] >= -2.0 && p[0] <= iw + 2.0 && p[1] <= ih + 2.0)).unwrap_or(true);
            let partly = mapped.map(|q| q.iter().any(|p| p[0] >= 0.0 && p[1] >= 0.0 && p[0] <= iw && p[1] <= ih)).unwrap_or(true);
            let kind = kind_of(orig_text);
            let Some(j) = j else {
                let decision = if visible || partly { Decision::NeedsCheck } else { Decision::Unseen };
                changes.push(Change { page: pair.original_page, orig_text: orig_text.clone(), seen_text: String::new(), kind, lr: None, decision, box_orig: ob, box_seen: mapped.unwrap_or_default() });
                continue;
            };
            used[j] = true;
            let (seen, q) = (&ret.lines[j].0, ret.lines[j].1);
            let (decision, lr) = if is_hashed(orig_text) {
                (pii_line_decision(orig_text, seen, key), None)
            } else if orig_text.split_whitespace().collect::<String>() == seen.split_whitespace().collect::<String>() {
                (Decision::Same, None)
            } else {
                // along the line's own direction, widened sideways by 0.3 of its height (the char boxes already
                // carry the detector's vertical margin)
                let ux = [q[1][0] - q[0][0], q[1][1] - q[0][1]];
                let len = (ux[0] * ux[0] + ux[1] * ux[1]).sqrt().max(1.0);
                let tall = ((q[3][0] - q[0][0]).powi(2) + (q[3][1] - q[0][1]).powi(2)).sqrt();
                let d = [ux[0] / len * 0.3 * tall, ux[1] / len * 0.3 * tall];
                let region = [[q[0][0] - d[0], q[0][1] - d[1]], [q[1][0] + d[0], q[1][1] + d[1]], [q[2][0] + d[0], q[2][1] + d[1]], [q[3][0] - d[0], q[3][1] - d[1]]];
                let s = match ret.image.as_ref() {
                    Some(img) => scorer.score(img, &region, orig_text, seen, &[]),
                    None => crate::diff::ScoreOut::Alternatives(false),
                };
                let lr = if let crate::diff::ScoreOut::Lr(v) = s { Some(v) } else { None };
                (decide(orig_text, seen, kind, s, None), lr)
            };
            // a line the photo (or the paper's edge) cuts off reads as the start or end of the original; it is
            // never "changed" on that evidence
            let (so, ss) = (orig_text.split_whitespace().collect::<String>(), seen.split_whitespace().collect::<String>());
            let truncated = ss.chars().count() >= 3 && ss.chars().count() < so.chars().count() && (so.starts_with(&ss) || so.ends_with(&ss));
            let decision = if (!visible || truncated) && decision == Decision::Changed { Decision::NeedsCheck } else { decision };
            if decision != Decision::Same {
                changes.push(Change { page: pair.original_page, orig_text: orig_text.clone(), seen_text: seen.clone(), kind, lr, decision, box_orig: ob, box_seen: q });
            }
        }
        changes.sort_by_key(|c| (kind_rank(c.kind), c.box_orig[1] as i64));
        // ink is looked for only when the original page draws and the photo aligns; otherwise it is "not checked"
        let mut ink_ok = true;
        let ink = match (&originals[pair.original_doc].pdf, to_orig, to_photo, ret.image.as_ref()) {
            (Some(pdf), Some(to_o), Some(to_p), Some(img)) => {
                let s = crate::ink::INK_DPI / 72.0;
                match sw_render::render_page(pdf, pair.original_page, s) {
                    Ok(render) => {
                        let mut warped = RgbaImage::from_pixel(render.width(), render.height(), image::Rgba([255, 255, 255, 255]));
                        let p = to_o.and_then(imageproc::geometric_transformations::Projection::scale(s, s));
                        imageproc::geometric_transformations::warp_into(img, p, imageproc::geometric_transformations::Interpolation::Bilinear, imageproc::geometric_transformations::Border::Constant(image::Rgba([255, 255, 255, 255])), &mut warped);
                        crate::ink::find_ink_all(&render, &warped, s, &to_p)
                    }
                    Err(_) => {
                        ink_ok = false;
                        (vec![], vec![])
                    }
                }
            }
            (Some(_), ..) => {
                ink_ok = false;
                (vec![], vec![])
            }
            _ => (vec![], vec![]),
        };
        all_ink_ok &= ink_ok;
        let (ink, mut over_print) = ink;
        if let (Some(pdf), Some(to_o), Some(img)) = (&originals[pair.original_doc].pdf, to_orig, ret.image.as_ref()) {
            let boxes: Vec<[f32; 4]> = (0..page.lines.len()).map(orig_box).collect();
            over_print.extend(crate::ink::struck_lines(pdf, pair.original_page, img, &to_o, &boxes));
        }
        let overlaps = |a: [f32; 4], b: [f32; 4], pad: f32| a[0] < b[2] + pad && b[0] < a[2] + pad && a[1] < b[3] + pad && b[1] < a[3] + pad;
        // ink over printed text: that line needs a look even when its print still reads the same
        for ob_ink in &over_print {
            for i in 0..page.lines.len() {
                let ob = orig_box(i);
                if overlaps(*ob_ink, ob, 4.0) && !changes.iter().any(|c| c.box_orig == ob) {
                    let q = to_photo.map(|h| rect(ob).map(|p| {
                        let (x, y) = h * (p[0], p[1]);
                        [x, y]
                    })).unwrap_or_default();
                    changes.push(Change { page: pair.original_page, orig_text: page.lines[i].text.clone(), seen_text: "(글자 위에 잉크)".into(), kind: kind_of(&page.lines[i].text), lr: None, decision: Decision::NeedsCheck, box_orig: ob, box_seen: q });
                }
            }
        }
        // text the original does not have (typed or written in blank space)
        if let Some(h) = to_orig {
            for (j, (t, q)) in ret.lines.iter().enumerate() {
                let meaningful = t.chars().filter(|c| c.is_alphanumeric()).count() >= 3;
                if used[j] || !meaningful {
                    continue;
                }
                let m = quad_bounds(&q.map(|p| {
                    let (x, y) = h * (p[0], p[1]);
                    [x, y]
                }));
                let on_page = m[0] >= 0.0 && m[1] >= 0.0 && m[2] <= pw && m[3] <= ph;
                // readable words the original does not have are added text, even where they also show as ink or
                // sit against a printed line; a piece of a line the reader split off is not
                let fragment = (0..page.lines.len()).any(|i| overlaps(m, orig_box(i), 2.0) && fragment_of(t, &page.lines[i].text));
                if on_page && !fragment {
                    changes.push(Change { page: pair.original_page, orig_text: String::new(), seen_text: t.clone(), kind: kind_of(t), lr: None, decision: Decision::NeedsCheck, box_orig: m, box_seen: *q });
                }
            }
        }
        let quality = ret.image.as_ref().map(crate::quality::assess).unwrap_or_default();
        pages.push(PageResult { returned: r, original_doc: Some(pair.original_doc), original_page: Some(pair.original_page), changes, ink, quality });
    }
    let all_unmatched = pages.iter().all(|p| p.original_page.is_none());
    let any = |d: Decision| pages.iter().any(|p| p.changes.iter().any(|c| c.decision == d));
    let verdict = if all_unmatched {
        Verdict::NoMatch
    } else if any(Decision::Changed) {
        Verdict::Changed
    } else if any(Decision::NeedsCheck) || any(Decision::Unseen) || !missing_pages.is_empty() || pages.iter().any(|p| p.original_page.is_none()) {
        Verdict::NeedsCheck
    } else if pages.iter().any(|p| !p.ink.is_empty()) {
        Verdict::InkOnly
    } else {
        Verdict::Same
    };
    let ink_checked = all_ink_ok && originals.iter().all(|o| o.pdf.is_some());
    Ok(RoundTrip { verdict, ink_checked, pages, missing_pages })
}

#[cfg(test)]
mod tests {
    use super::fragment_of;

    #[test]
    fn fragments_of_a_line_are_not_added_text() {
        assert!(fragment_of("임차인 이도윤", "임대인 김하늘 임차인 이도윤"));
        assert!(fragment_of("임차인 이도운", "임대인 김하늘 임차인 이도윤"), "one misread in six");
        assert!(!fragment_of("단 보증금은 돌려주지 않음", "보증금 30,000,000원"));
        let h = format!("성명 김하늘 주민등록번호 #{}", "ab".repeat(32));
        assert!(fragment_of("주민등록번호 920315-1234567", &h), "hash stands in for the digits");
        assert!(!fragment_of("주민등록번호 920315-1234567 위임함", &h));
    }
}
