//! 숨은 글자 검사 / Hidden text check: a port of `scanPage` / `scanHiddenText` in web/pdf-editor.html (1.3).
//!
//! Text a person can't see but a machine reads, reported per page and kind: render mode 3/7 (invisible),
//! off the page, under 1 pt tall (or squeezed under 0.4 pt wide), fully transparent, white, or the colour of
//! what lies under it. White text on a dark box is normal: the colour is compared with the last opaque shape
//! under the text's centre, and where that is an image (colour unknown) the colour check is skipped.
//! Invisible text on a page mostly covered by one image is how searchable scans work, so it is reported as
//! "possibly hidden" (`Severity::Maybe`, kind `Scan`).

use crate::device::{collect_with, Collected};
use hayro::hayro_interpret::InterpreterCache;
use crate::RenderDoc;
use serde::Serialize;

/// Pages checked at most (the app's `HID_MAX_PAGES`).
pub const HID_MAX_PAGES: usize = 200;
const HID_EXCERPT: usize = 120;
const HID_CONTRAST: f64 = 24.0;

/// What kind of hidden text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum HiddenKind {
    /// Render mode 3 or 7 on a page that is not a scan.
    Invisible,
    /// Invisible text over a page-sized image: a searchable scan's text layer.
    Scan,
    /// Outside the page's visible box.
    Offpage,
    /// Under 1 pt tall or 0.4 pt wide.
    Tiny,
    /// Opacity under 0.1.
    Transparent,
    /// White (or nearly) on white.
    White,
    /// The same colour as what is under it.
    Background,
}

impl HiddenKind {
    /// The kind as the app spells it (`hid.k.<kind>` i18n keys).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Invisible => "invisible",
            Self::Scan => "scan",
            Self::Offpage => "offpage",
            Self::Tiny => "tiny",
            Self::Transparent => "transparent",
            Self::White => "white",
            Self::Background => "background",
        }
    }
}

/// How sure the check is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Text nobody sees.
    Hidden,
    /// Probably a scan's text layer.
    Maybe,
}

/// One finding: all text of one kind on one page.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HiddenFinding {
    /// 1-based page number (as in the app).
    pub page: usize,
    /// Kind.
    pub kind: HiddenKind,
    /// Severity.
    pub sev: Severity,
    /// An excerpt, at most 120 UTF-16 units then "…".
    pub text: String,
    /// Characters found (whitespace not counted, UTF-16 units as in the app).
    pub chars: usize,
}

/// The whole check, as `scanHiddenText` returns it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HiddenReport {
    /// Findings sorted by page, "maybe" after "hidden" on the same page.
    pub findings: Vec<HiddenFinding>,
    /// Pages in the document.
    pub pages: usize,
    /// Pages checked.
    pub scanned: usize,
    /// More pages than were checked.
    pub capped: bool,
    /// Pages that failed (hayro does not fail per page; kept for parity, always 0).
    pub failed: usize,
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// JS `\s`.
pub(crate) fn js_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

/// `s.slice(0, n)` in UTF-16 units (a surrogate pair cut in half is dropped).
fn utf16_prefix(s: &str, n: usize) -> &str {
    let mut used = 0;
    for (i, c) in s.char_indices() {
        if used + c.len_utf16() > n {
            return &s[..i];
        }
        used += c.len_utf16();
    }
    s
}

pub(crate) fn scan_collected(c: &Collected, view: [f64; 4], page_no: usize) -> Vec<HiddenFinding> {
    let [vx0, vy0, vx1, vy1] = view;
    let page_area = ((vx1 - vx0) * (vy1 - vy0)).max(1.0);
    let big_image = c.covers.iter().any(|cv| cv.color.is_none() && (cv.b[2] - cv.b[0]) * (cv.b[3] - cv.b[1]) >= page_area * 0.5);
    let near = |a: [u8; 3], b: [u8; 3]| (0..3).map(|i| (a[i] as f64 - b[i] as f64).abs()).fold(0.0, f64::max);

    let mut groups: Vec<HiddenFinding> = Vec::new();
    for r in &c.runs {
        if !r.text.chars().any(char::is_alphanumeric) {
            continue;
        }
        let bb = r.bbox.map(|v| v as f64);
        let fill_paint = matches!(r.mode, 0 | 2);
        let stroke_paint = matches!(r.mode, 1 | 2);
        let kind = if !fill_paint && !stroke_paint {
            Some(if big_image { HiddenKind::Scan } else { HiddenKind::Invisible })
        } else if bb[2] < vx0 - 0.5 || bb[0] > vx1 + 0.5 || bb[3] < vy0 - 0.5 || bb[1] > vy1 + 0.5 {
            Some(HiddenKind::Offpage)
        } else if r.size < 1.0 || r.h_size < 0.4 {
            Some(HiddenKind::Tiny)
        } else {
            let mut paints: Vec<(Option<[u8; 3]>, f32)> = Vec::new();
            if fill_paint {
                paints.push((r.fill, r.fill_alpha));
            }
            if stroke_paint {
                paints.push((r.stroke, r.stroke_alpha));
            }
            let (cx, cy) = ((bb[0] + bb[2]) / 2.0, (bb[1] + bb[3]) / 2.0);
            let mut bg = [255u8, 255, 255];
            let mut known = true;
            for cv in c.covers[..r.under].iter().rev() {
                if cv.alpha < 0.5 || cx < cv.b[0] || cx > cv.b[2] || cy < cv.b[1] || cy > cv.b[3] {
                    continue;
                }
                match cv.color {
                    Some(col) => bg = col,
                    None => known = false,
                }
                break;
            }
            let seen = |(col, a): &(Option<[u8; 3]>, f32)| {
                *a >= 0.05 && (!known || col.is_none() || near(col.unwrap(), bg) * (*a as f64).min(1.0) > HID_CONTRAST)
            };
            if paints.iter().any(seen) {
                None
            } else {
                let (col, a) = paints[0];
                Some(if a < 0.1 {
                    HiddenKind::Transparent
                } else if col.is_some_and(|c| c.iter().copied().min().unwrap_or(0) >= 230) {
                    HiddenKind::White
                } else {
                    HiddenKind::Background
                })
            }
        };
        let Some(kind) = kind else { continue };
        let idx = match groups.iter().position(|g| g.kind == kind) {
            Some(i) => i,
            None => {
                groups.push(HiddenFinding {
                    page: page_no,
                    kind,
                    sev: if kind == HiddenKind::Scan { Severity::Maybe } else { Severity::Hidden },
                    text: String::new(),
                    chars: 0,
                });
                groups.len() - 1
            }
        };
        let g = &mut groups[idx];
        let clean = r.text.split(js_space).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        g.chars += utf16_len(&clean.replace(' ', ""));
        if utf16_len(&g.text) <= HID_EXCERPT {
            if !g.text.is_empty() {
                g.text.push(' ');
            }
            g.text.push_str(&clean);
        }
    }
    for g in &mut groups {
        if utf16_len(&g.text) > HID_EXCERPT {
            g.text = format!("{}…", utf16_prefix(&g.text, HID_EXCERPT).trim_end_matches(js_space));
        }
    }
    groups
}

impl RenderDoc {
    /// The hidden text check over the first `max_pages` pages.
    pub fn hidden_text_max(&self, max_pages: usize) -> HiddenReport {
        let pages = self.page_count();
        let scanned = pages.min(max_pages);
        let mut findings = Vec::new();
        let cache = InterpreterCache::new();
        for (i, page) in self.hayro().pages().iter().take(scanned).enumerate() {
            let c = collect_with(page, &cache);
            let v = page.intersected_crop_box();
            findings.extend(scan_collected(&c, [v.x0, v.y0, v.x1, v.y1], i + 1));
        }
        // stable: by page, "maybe" after the others
        findings.sort_by_key(|f| (f.page, f.sev == Severity::Maybe));
        HiddenReport { findings, pages, scanned, capped: pages > scanned, failed: 0 }
    }

    /// The hidden text check over the first [`HID_MAX_PAGES`] pages.
    pub fn hidden_text(&self) -> HiddenReport {
        self.hidden_text_max(HID_MAX_PAGES)
    }
}
