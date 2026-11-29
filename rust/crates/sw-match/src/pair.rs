//! Which original document and page a returned page is: lines paired by MinHash similarity (≥ 0.6, one to
//! one, best first), the page with the most paired lines wins, and only when at least 30% of the returned
//! page's lines pair. Each original page takes at most one returned page.

use crate::print::{minhash, similarity, DocPrint};
use image::RgbaImage;
use sw_model::PageText;
use sw_ocr::Quad;

pub const LINE_SIM: f32 = 0.6;
pub const MIN_SHARE: f32 = 0.3;

/// A returned page as read: its upright-read text in the photo's pixels, and its lines.
pub struct Returned {
    pub image: Option<RgbaImage>,
    pub text: PageText,
    pub lines: Vec<(String, Quad)>,
    minhashes: Vec<[u32; 64]>,
}

impl Returned {
    pub fn from_lines(lines: Vec<(String, Quad)>) -> Self {
        let minhashes = lines.iter().map(|(t, _)| minhash(t)).collect();
        Returned { image: None, text: PageText::default(), lines, minhashes }
    }

    /// Read a photo or scan page (sw-ocr pipeline: turned upright, cards not assumed).
    pub fn read(engine: &dyn sw_ocr::OcrEngine, img: &RgbaImage) -> crate::Result<Self> {
        let p = sw_ocr::pipeline::Pipeline::new(engine, Default::default());
        let text = match p.run_photo(img, &|_, _| vec![])? {
            sw_ocr::pipeline::PageResult::Read { text, .. } => text,
            sw_ocr::pipeline::PageResult::Failed(e) => return Err(e.into()),
            sw_ocr::pipeline::PageResult::HasText { .. } => PageText::default(),
        };
        let mut r = Returned::from_lines(lines_of(&text));
        r.text = text;
        r.image = Some(img.clone());
        Ok(r)
    }
}

/// The page text's lines (split at `\n` and `\t`), each with a box that follows the line's direction: from
/// the first character's left edge to the last character's right edge (a tilted photo's line stays one
/// slanted strip, so a crop of it reads like the line itself).
pub fn lines_of(t: &PageText) -> Vec<(String, Quad)> {
    let mut out = Vec::new();
    let (mut s, mut boxes) = (String::new(), Vec::<Quad>::new());
    let mut flush = |s: &mut String, boxes: &mut Vec<Quad>| {
        let trimmed = s.trim();
        if !trimmed.is_empty() && !boxes.is_empty() {
            let (f, l) = (boxes[0], boxes[boxes.len() - 1]);
            out.push((trimmed.to_string(), [f[0], l[1], l[2], f[3]]));
        }
        s.clear();
        boxes.clear();
    };
    for (c, b) in t.text.chars().zip(&t.boxes) {
        if c == '\n' || c == '\t' {
            flush(&mut s, &mut boxes);
            continue;
        }
        s.push(c);
        if let Some(b) = b {
            boxes.push(b.quad);
        }
    }
    flush(&mut s, &mut boxes);
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct PagePair {
    pub returned: usize,
    pub original_doc: usize,
    pub original_page: usize,
    /// (original line, returned line, similarity)
    pub line_pairs: Vec<(usize, usize, f32)>,
    /// Share of the returned page's lines that paired.
    pub share: f32,
}

fn pair_lines(orig: &[[u32; 64]], ret: &[[u32; 64]]) -> Vec<(usize, usize, f32)> {
    let mut cands: Vec<(usize, usize, f32)> = Vec::new();
    for (i, a) in orig.iter().enumerate() {
        for (j, b) in ret.iter().enumerate() {
            let s = similarity(a, b);
            if s >= LINE_SIM {
                cands.push((i, j, s));
            }
        }
    }
    cands.sort_by(|a, b| b.2.total_cmp(&a.2));
    let (mut used_o, mut used_r) = (vec![false; orig.len()], vec![false; ret.len()]);
    let mut out = Vec::new();
    for (i, j, s) in cands {
        if !used_o[i] && !used_r[j] {
            used_o[i] = true;
            used_r[j] = true;
            out.push((i, j, s));
        }
    }
    out.sort_by_key(|p| p.0);
    out
}

/// Pair every returned page; also list the pages of the best-matching document that got no returned page.
pub fn pair_pages(originals: &[DocPrint], returned: &[Returned]) -> (Vec<Option<PagePair>>, Vec<(usize, usize)>) {
    // every candidate (returned, doc, page) with its score
    let mut cands: Vec<PagePair> = Vec::new();
    for (r, ret) in returned.iter().enumerate() {
        if ret.lines.is_empty() {
            continue;
        }
        for (d, doc) in originals.iter().enumerate() {
            for (p, page) in doc.pages.iter().enumerate() {
                let orig: Vec<[u32; 64]> = page.lines.iter().map(|l| l.minhash).collect();
                let lp = pair_lines(&orig, &ret.minhashes);
                let share = lp.len() as f32 / ret.lines.len() as f32;
                if share >= MIN_SHARE {
                    cands.push(PagePair { returned: r, original_doc: d, original_page: p, line_pairs: lp, share });
                }
            }
        }
    }
    // best first: more paired lines, then higher mean similarity
    let score = |c: &PagePair| (c.line_pairs.len(), c.line_pairs.iter().map(|x| x.2).sum::<f32>());
    cands.sort_by(|a, b| {
        let (sa, sb) = (score(a), score(b));
        sb.0.cmp(&sa.0).then(sb.1.total_cmp(&sa.1))
    });
    let mut out: Vec<Option<PagePair>> = vec![None; returned.len()];
    let mut taken: Vec<(usize, usize)> = Vec::new();
    for c in cands {
        if out[c.returned].is_none() && !taken.contains(&(c.original_doc, c.original_page)) {
            taken.push((c.original_doc, c.original_page));
            let r = c.returned;
            out[r] = Some(c);
        }
    }
    let mut counts = vec![0usize; originals.len()];
    for p in out.iter().flatten() {
        counts[p.original_doc] += 1;
    }
    let missing = match counts.iter().enumerate().max_by_key(|(_, c)| **c) {
        Some((d, c)) if *c > 0 => (0..originals[d].pages.len()).filter(|p| !taken.contains(&(d, *p))).map(|p| (d, p)).collect(),
        _ => vec![],
    };
    (out, missing)
}
