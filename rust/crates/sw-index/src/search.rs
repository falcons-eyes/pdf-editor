//! The Library index: one record per page (`<store>/index/pages.jsonl`) with the page's text — personal numbers
//! replaced by `*` and kept only as HMACs — and each character's box. Search is in memory: candidate pages by
//! character 2-gram overlap, then a fuzzy match (one edit allowed from four characters on) over text where common
//! OCR confusions next to digits are folded (O→0, l/I→1, S→5, B→8, – → -). A query made only of initial
//! consonants (ㄱㅎㄴ) matches words by their initials; a query that is a personal number matches only by HMAC.

use crate::keys::{hmac_digits, IndexKey};
use crate::pii::pii_spans;
use crate::{Error, Result};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use sw_model::PageText;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Source {
    TextLayer,
    Ocr,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct PageRec {
    doc: String,
    page: usize,
    source: Source,
    sha: String,
    /// The page text with personal numbers' digits replaced by `*`.
    text: String,
    /// One per char of `text`: x0, y0, x1, y1 (points), or None for separators.
    boxes: Vec<Option<[f32; 4]>>,
    /// (hex HMAC, first char, char count) of each personal number.
    pii: Vec<(String, usize, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub doc_id: String,
    pub page: usize,
    pub snippet: String,
    pub boxes: Vec<[f32; 4]>,
    pub source: Source,
}

pub struct Index {
    dir: PathBuf,
    key: IndexKey,
    pages: Vec<PageRec>,
    /// (document, fields, when it came in: RFC 3339)
    fields: Vec<(String, crate::fields::DocFields, String)>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Fold OCR confusions next to digits and lowercase; same length in chars as the input.
fn canon(chars: &[char]) -> Vec<char> {
    let is_num = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_digit() || *c == ',');
    (0..chars.len())
        .map(|i| {
            let c = chars[i];
            let near = is_num(i.checked_sub(1).and_then(|j| chars.get(j))) || is_num(chars.get(i + 1));
            match c {
                'O' | 'o' if near => '0',
                'l' | 'I' | '|' if near => '1',
                'S' if near => '5',
                'B' if near => '8',
                '–' | '—' => '-',
                _ => c.to_lowercase().next().unwrap_or(c),
            }
        })
        .collect()
}

const CHO: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];

fn chosung(c: char) -> Option<char> {
    let v = c as u32;
    (0xAC00..=0xD7A3).contains(&v).then(|| CHO[((v - 0xAC00) / 588) as usize])
}

fn grams(s: &[char]) -> HashSet<(char, char)> {
    s.windows(2).map(|w| (w[0], w[1])).collect()
}

fn edit(a: &[char], b: &[char]) -> usize {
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

impl Index {
    pub fn open(store_dir: &Path) -> Result<Index> {
        let key = crate::keys::index_key(store_dir)?;
        let dir = store_dir.join("index");
        let pages = std::fs::read_to_string(dir.join("pages.jsonl"))
            .map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
            .unwrap_or_default();
        let fields = std::fs::read_to_string(dir.join("fields.jsonl"))
            .map(|s| s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
            .unwrap_or_default();
        Ok(Index { dir, key, pages, fields })
    }

    pub fn key(&self) -> &IndexKey {
        &self.key
    }

    /// Index (or re-index) one page.
    pub fn add_page(&mut self, doc_id: &str, page: usize, source: Source, t: &PageText, doc_sha256: &str) -> Result<()> {
        self.pages.retain(|p| !(p.doc == doc_id && p.page == page));
        let mut chars: Vec<char> = t.text.chars().collect();
        let mut pii = Vec::new();
        for (r, _) in pii_spans(&t.text) {
            let (s, n) = (t.char_index(r.start), t.text[r.clone()].chars().count());
            pii.push((hex(&hmac_digits(&self.key, &t.text[r])), s, n));
            for c in &mut chars[s..s + n] {
                if c.is_ascii_digit() || c.is_alphabetic() {
                    *c = '*';
                }
            }
        }
        let boxes = t
            .boxes
            .iter()
            .map(|b| {
                b.map(|b| {
                    let xs = b.quad.iter().map(|p| p[0]);
                    let ys = b.quad.iter().map(|p| p[1]);
                    let r = |v: f32| (v * 10.0).round() / 10.0;
                    [r(xs.clone().fold(f32::MAX, f32::min)), r(ys.clone().fold(f32::MAX, f32::min)), r(xs.fold(f32::MIN, f32::max)), r(ys.fold(f32::MIN, f32::max))]
                })
            })
            .collect();
        self.pages.push(PageRec { doc: doc_id.into(), page, source, sha: doc_sha256.into(), text: chars.into_iter().collect(), boxes, pii });
        Ok(())
    }

    pub fn remove_doc(&mut self, doc_id: &str) -> Result<()> {
        self.pages.retain(|p| p.doc != doc_id);
        self.fields.retain(|f| f.0 != doc_id);
        Ok(())
    }

    /// Record a document's fields (`at`: when it came in, RFC 3339), replacing earlier ones.
    pub fn add_fields(&mut self, doc_id: &str, f: crate::fields::DocFields, at: &str) -> Result<()> {
        self.fields.retain(|x| x.0 != doc_id);
        self.fields.push((doc_id.into(), f, at.into()));
        Ok(())
    }

    pub fn fields(&self, doc_id: &str) -> Option<&crate::fields::DocFields> {
        self.fields.iter().find(|x| x.0 == doc_id).map(|x| &x.1)
    }

    /// Every document's fields with its time.
    pub fn all_fields(&self) -> impl Iterator<Item = (&str, &crate::fields::DocFields, &str)> {
        self.fields.iter().map(|(d, f, a)| (d.as_str(), f, a.as_str()))
    }

    /// "검색 색인 지우기": every record and the files, now.
    pub fn clear(&mut self) -> Result<()> {
        self.pages.clear();
        self.fields.clear();
        let _ = std::fs::remove_file(self.dir.join("pages.jsonl"));
        let _ = std::fs::remove_file(self.dir.join("fields.jsonl"));
        Ok(())
    }

    /// Whether a document's pages are indexed with this content hash.
    pub fn has(&self, doc_id: &str, doc_sha256: &str) -> bool {
        self.pages.iter().any(|p| p.doc == doc_id && p.sha == doc_sha256)
    }

    pub fn save(&mut self) -> Result<()> {
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::Store(e.to_string()))?;
        let body: String = self.pages.iter().filter_map(|p| serde_json::to_string(p).ok()).map(|l| l + "\n").collect();
        let (f, tmp) = (self.dir.join("pages.jsonl"), self.dir.join("pages.jsonl.tmp"));
        std::fs::write(&tmp, body).and_then(|_| std::fs::rename(&tmp, &f)).map_err(|e| Error::Store(e.to_string()))?;
        let body: String = self.fields.iter().filter_map(|x| serde_json::to_string(x).ok()).map(|l| l + "\n").collect();
        let (f, tmp) = (self.dir.join("fields.jsonl"), self.dir.join("fields.jsonl.tmp"));
        std::fs::write(&tmp, body).and_then(|_| std::fs::rename(&tmp, &f)).map_err(|e| Error::Store(e.to_string()))
    }

    fn hit(p: &PageRec, start: usize, len: usize) -> Hit {
        let chars: Vec<char> = p.text.chars().collect();
        let (a, b) = (start.saturating_sub(15), (start + len + 15).min(chars.len()));
        let snippet: String = chars[a..b].iter().map(|c| if *c == '\n' || *c == '\t' { ' ' } else { *c }).collect();
        let boxes = p.boxes[start.min(p.boxes.len())..(start + len).min(p.boxes.len())].iter().flatten().copied().collect();
        Hit { doc_id: p.doc.clone(), page: p.page, snippet: snippet.trim().to_string(), boxes, source: p.source }
    }

    pub fn search(&self, q: &str, limit: usize) -> Vec<Hit> {
        let q = q.trim();
        if q.is_empty() {
            return vec![];
        }
        let mut out = Vec::new();
        // a personal number: only by its HMAC, whole
        let spans = pii_spans(q);
        if spans.len() == 1 && spans[0].0.start == 0 && spans[0].0.end == q.len() {
            let h = hex(&hmac_digits(&self.key, q));
            for p in &self.pages {
                if let Some((_, s, n)) = p.pii.iter().find(|x| x.0 == h) {
                    out.push(Self::hit(p, *s, *n));
                }
            }
            out.truncate(limit);
            return out;
        }
        let qc: Vec<char> = q.chars().filter(|c| !c.is_whitespace()).collect();
        // initials only: words whose initials contain the query
        if qc.iter().all(|c| CHO.contains(c)) {
            for p in &self.pages {
                let chars: Vec<char> = p.text.chars().collect();
                let mut i = 0;
                while i < chars.len() {
                    let start = i;
                    while i < chars.len() && chosung(chars[i]).is_some() {
                        i += 1;
                    }
                    if i > start {
                        let ini: Vec<char> = chars[start..i].iter().filter_map(|c| chosung(*c)).collect();
                        if let Some(off) = ini.windows(qc.len()).position(|w| w == qc.as_slice()) {
                            out.push(Self::hit(p, start + off, qc.len()));
                            break;
                        }
                    }
                    i += 1;
                }
            }
            out.truncate(limit);
            return out;
        }
        let qn = canon(&qc);
        let qg = grams(&qn);
        let slack = usize::from(qn.len() >= 4);
        for p in &self.pages {
            let chars: Vec<char> = p.text.chars().collect();
            // the page without whitespace, with each char's place in `chars`
            let (squashed, at): (Vec<char>, Vec<usize>) = chars.iter().enumerate().filter(|(_, c)| !c.is_whitespace()).map(|(i, c)| (*c, i)).unzip();
            let sc = canon(&squashed);
            if qg.len() >= 2 {
                let pg = grams(&sc);
                if (qg.intersection(&pg).count() as f32) < 0.7 * qg.len() as f32 {
                    continue;
                }
            }
            let mut found = None;
            'scan: for len in qn.len().saturating_sub(slack).max(1)..=qn.len() + slack {
                for s in 0..sc.len().saturating_sub(len.saturating_sub(1)) {
                    if s + len <= sc.len() && edit(&sc[s..s + len], &qn) <= slack {
                        found = Some((s, len));
                        break 'scan;
                    }
                }
            }
            if let Some((s, len)) = found {
                let (a, b) = (at[s], at[s + len - 1]);
                out.push(Self::hit(p, a, b - a + 1));
            }
        }
        out.truncate(limit);
        out
    }
}
