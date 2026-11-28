//! Text and date stamps as pictures, rasterized with the bundled fonts the way the page's canvas code does
//! (`renderText`, `tplCanvas`, `fitInto`, `drawMark` in `web/pdf-editor.html`).
//!
//! The fonts are the app's own files: `desktop/app/fonts/fonts.css` and its `files/*.woff2` (Google Fonts
//! subsets split by `unicode-range`). [`FontSet::from_dir`] reads the CSS, and each subset is decoded (WOFF2,
//! pure Rust) the first time a character needs it.
//!
//! Looks (the stamp dialog's `FONTS`): `sans` = 600 IBM Plex Sans KR, `pen` = 400 Nanum Pen Script, `serif` = 800
//! Nanum Myeongjo, all at 120 px. A plain stamp is the text's advance width plus 14 px padding each side, and the
//! text's own ink ascent and descent plus 14 px top and bottom, drawn at the alphabetic baseline.
//!
//! Approximate: the canvas shapes text with HarfBuzz (GPOS kerning); here glyphs advance by their `hmtx` width
//! plus legacy `kern` pairs only, so a line can differ from Chrome by a few pixels in width. Characters no bundled
//! face covers are skipped (the page would fall back to a system font).
use crate::{Error, Result};
use ab_glyph::{point, Font, FontVec, GlyphId, PxScale};
use image::{Rgba, RgbaImage};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The canvas font size of a stamp (`120px` in `FONTS`, `TPL_PX`).
pub const STAMP_PX: f32 = 120.0;
const PAD: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StampFont {
    Sans,
    Pen,
    Serif,
}

impl StampFont {
    pub fn from_key(k: &str) -> Self {
        match k {
            "pen" => StampFont::Pen,
            "serif" => StampFont::Serif,
            _ => StampFont::Sans,
        }
    }
    fn family(self) -> (&'static str, u16) {
        match self {
            StampFont::Sans => ("IBM Plex Sans KR", 600),
            StampFont::Pen => ("Nanum Pen Script", 400),
            StampFont::Serif => ("Nanum Myeongjo", 800),
        }
    }
}

struct Face {
    family: String,
    weight: u16,
    ranges: Vec<(u32, u32)>,
    path: PathBuf,
    font: OnceLock<Option<FontVec>>,
}

impl Face {
    fn covers(&self, c: char) -> bool {
        let c = c as u32;
        self.ranges.iter().any(|&(a, b)| a <= c && c <= b)
    }
    fn font(&self) -> Option<&FontVec> {
        self.font
            .get_or_init(|| {
                let raw = std::fs::read(&self.path).ok()?;
                let ttf = if raw.starts_with(b"wOF2") { wuff::decompress_woff2(&raw).ok()? } else { raw };
                FontVec::try_from_vec(ttf).ok()
            })
            .as_ref()
    }
}

/// The bundled fonts: every `@font-face` of `fonts.css`, loaded on first use.
pub struct FontSet {
    faces: Vec<Face>,
}

fn parse_ranges(s: &str) -> Vec<(u32, u32)> {
    s.split(',')
        .filter_map(|r| {
            let r = r.trim().strip_prefix("U+").or_else(|| r.trim().strip_prefix("u+"))?;
            if let Some((a, b)) = r.split_once('-') {
                Some((u32::from_str_radix(a, 16).ok()?, u32::from_str_radix(b, 16).ok()?))
            } else if r.contains('?') {
                let a = u32::from_str_radix(&r.replace('?', "0"), 16).ok()?;
                let b = u32::from_str_radix(&r.replace('?', "F"), 16).ok()?;
                Some((a, b))
            } else {
                let a = u32::from_str_radix(r, 16).ok()?;
                Some((a, a))
            }
        })
        .collect()
}

impl FontSet {
    /// `dir` holds `fonts.css` and the `files/` it points to (`desktop/app/fonts`).
    pub fn from_dir(dir: &Path) -> Result<Self> {
        let css = std::fs::read_to_string(dir.join("fonts.css")).map_err(|e| Error::Font(format!("fonts.css: {e}")))?;
        let mut faces = vec![];
        for block in css.split("@font-face").skip(1) {
            let body = block.split('}').next().unwrap_or("");
            let prop = |k: &str| {
                body.lines().find_map(|l| {
                    let l = l.trim();
                    l.strip_prefix(k).and_then(|r| r.trim_start().strip_prefix(':')).map(|v| v.trim().trim_end_matches(';').trim().to_string())
                })
            };
            let (Some(family), Some(src)) = (prop("font-family"), prop("src")) else { continue };
            let family = family.trim_matches(|c| c == '\'' || c == '"').to_string();
            let weight = prop("font-weight").and_then(|w| w.parse().ok()).unwrap_or(400);
            let Some(url) = src.split("url(").nth(1).and_then(|r| r.split(')').next()) else { continue };
            let url = url.trim_matches(|c| c == '\'' || c == '"');
            let ranges = prop("unicode-range").map(|r| parse_ranges(&r)).unwrap_or_else(|| vec![(0, 0x10FFFF)]);
            faces.push(Face { family, weight, ranges, path: dir.join(url), font: OnceLock::new() });
        }
        if faces.is_empty() {
            return Err(Error::Font("no @font-face in fonts.css".into()));
        }
        Ok(FontSet { faces })
    }

    /// The face for `c` in this look: the last `@font-face` of the family whose `unicode-range` has it (as the
    /// browser picks), else the nearest weight of the family, else IBM Plex Sans KR (the first fallback).
    fn face(&self, look: StampFont, c: char) -> Option<(usize, &FontVec)> {
        let (fam, wt) = look.family();
        let pick = |fam: &str, wt: Option<u16>| {
            self.faces
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, f)| f.family == fam && wt.map(|w| f.weight == w).unwrap_or(true) && f.covers(c))
                .min_by_key(|(_, f)| (f.weight as i32 - wt.unwrap_or(f.weight) as i32).abs())
                .and_then(|(i, f)| Some((i, f.font()?)))
        };
        pick(fam, Some(wt))
            .or_else(|| pick(fam, None))
            .or_else(|| pick("IBM Plex Sans KR", Some(600)))
            .or_else(|| pick("IBM Plex Sans KR", None))
    }
}

struct Laid<'a> {
    font: &'a FontVec,
    id: GlyphId,
    x: f32,
}

struct Line<'a> {
    glyphs: Vec<Laid<'a>>,
    width: f32,
    ascent: f32,
    descent: f32,
}

fn scale_of(f: &FontVec, px: f32) -> f32 {
    px / f.units_per_em().unwrap_or(1000.0)
}

/// Lays out one line at `px`: advances (plus legacy kerning within one face) and the ink bounds.
fn layout<'a>(fonts: &'a FontSet, text: &str, look: StampFont, px: f32) -> Line<'a> {
    let mut glyphs = vec![];
    let mut x = 0.0f32;
    let (mut asc, mut desc) = (0.0f32, 0.0f32);
    let mut prev: Option<(usize, GlyphId)> = None;
    for c in text.chars() {
        let Some((fi, f)) = fonts.face(look, c) else { continue };
        let id = f.glyph_id(c);
        let s = scale_of(f, px);
        if let Some((pf, pid)) = prev {
            if pf == fi {
                x += f.kern_unscaled(pid, id) * s;
            }
        }
        if let Some(o) = f.outline(id) {
            let (top, bottom) = (o.bounds.min.y.max(o.bounds.max.y), o.bounds.min.y.min(o.bounds.max.y));
            asc = asc.max(top * s);
            desc = desc.max(-bottom * s);
        }
        glyphs.push(Laid { font: f, id, x });
        x += f.h_advance_unscaled(id) * s;
        prev = Some((fi, id));
    }
    Line { glyphs, width: x, ascent: asc, descent: desc }
}

fn blend(img: &mut RgbaImage, x: i64, y: i64, cov: f32, color: [u8; 3]) {
    if x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 || cov <= 0.0 {
        return;
    }
    let a = cov.min(1.0);
    let p = img.get_pixel_mut(x as u32, y as u32);
    let old = p.0[3] as f32 / 255.0;
    let na = a + old * (1.0 - a);
    *p = Rgba([color[0], color[1], color[2], (na * 255.0).round() as u8]);
}

fn draw_line(img: &mut RgbaImage, line: &Line, x0: f32, baseline: f32, px: f32, color: [u8; 3]) {
    for g in &line.glyphs {
        let scale = PxScale::from(px * g.font.height_unscaled() / g.font.units_per_em().unwrap_or(1000.0));
        let glyph = g.id.with_scale_and_position(scale, point(x0 + g.x, baseline));
        if let Some(og) = g.font.outline_glyph(glyph) {
            let b = og.px_bounds();
            og.draw(|x, y, c| blend(img, b.min.x as i64 + x as i64, b.min.y as i64 + y as i64, c, color));
        }
    }
}

/// `renderText(text, font, color)`: a plain text or date stamp. Marks (✓ ✗ ○) are drawn as strokes
/// ([`render_mark`]), as the page does.
pub fn render_text(fonts: &FontSet, text: &str, look: StampFont, color: [u8; 3]) -> RgbaImage {
    if let Some(m) = Mark::of(text) {
        return render_mark(m, color, 240);
    }
    let line = layout(fonts, text, look, STAMP_PX);
    let asc = line.ascent.ceil();
    let desc = line.descent.ceil();
    let (asc, desc) = if line.glyphs.is_empty() { (100.0, 30.0) } else { (asc, desc) };
    let w = (line.width.ceil() + PAD * 2.0) as u32;
    let h = (asc + desc + PAD * 2.0) as u32;
    let mut img = RgbaImage::new(w.max(1), h.max(1));
    draw_line(&mut img, &line, PAD, PAD + asc, STAMP_PX, color);
    img
}

/// The font's `actualBoundingBoxAscent/Descent` of "가Hgy" per px (`fontMetrics`), used by stamps with fields.
pub fn template_metrics(fonts: &FontSet, look: StampFont) -> (f32, f32) {
    let l = layout(fonts, "가Hgy", look, STAMP_PX);
    (l.ascent / STAMP_PX, l.descent / STAMP_PX)
}

/// `tplCanvas` for a one-line stamp with its fields filled in: the line on the font's fixed metrics.
pub fn render_template_line(fonts: &FontSet, text: &str, look: StampFont, color: [u8; 3]) -> Option<RgbaImage> {
    let line = layout(fonts, text, look, STAMP_PX);
    if line.glyphs.is_empty() {
        return None;
    }
    let (ma, md) = template_metrics(fonts, look);
    let (asc, desc) = ((ma * STAMP_PX).ceil(), (md * STAMP_PX).ceil());
    let mut img = RgbaImage::new((line.width.ceil() + PAD * 2.0) as u32, (asc + desc + PAD * 2.0) as u32);
    draw_line(&mut img, &line, PAD, PAD + asc, STAMP_PX, color);
    Some(img)
}

/// Pixel coverage of an axis-aligned rectangle (exact box filter).
fn rect_cov(x: f32, y: f32, r: [f32; 4]) -> f32 {
    let ox = ((x + 1.0).min(r[2]) - x.max(r[0])).max(0.0);
    let oy = ((y + 1.0).min(r[3]) - y.max(r[1])).max(0.0);
    ox * oy
}

/// canvas `strokeRect(x, y, w, h)` with `lineWidth` (miter joins).
fn stroke_rect(img: &mut RgbaImage, x: f32, y: f32, w: f32, h: f32, lw: f32, color: [u8; 3]) {
    let o = [x - lw / 2.0, y - lw / 2.0, x + w + lw / 2.0, y + h + lw / 2.0];
    let i = [x + lw / 2.0, y + lw / 2.0, x + w - lw / 2.0, y + h - lw / 2.0];
    for py in 0..img.height() {
        for px in 0..img.width() {
            let (fx, fy) = (px as f32, py as f32);
            let inner = if i[2] > i[0] && i[3] > i[1] { rect_cov(fx, fy, i) } else { 0.0 };
            let c = rect_cov(fx, fy, o) - inner;
            if c > 0.0 {
                blend(img, px as i64, py as i64, c, color);
            }
        }
    }
}

/// `tplCanvas` for a boxed stamp (원본대조필): a double-ruled box, the first line large, the lines below at 0.6,
/// all centred.
pub fn render_box(fonts: &FontSet, lines: &[&str], look: StampFont, color: [u8; 3]) -> RgbaImage {
    let px0 = STAMP_PX;
    let (ma, md) = template_metrics(fonts, look);
    let (pad_x, pad_y, gap) = (px0 * 0.55, px0 * 0.4, px0 * 0.18);
    let rows: Vec<(f32, Line)> = lines
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let px = if i > 0 { px0 * 0.6 } else { px0 };
            (px, layout(fonts, s, look, px))
        })
        .filter(|(px, l)| *px == px0 || !l.glyphs.is_empty())
        .collect();
    let inner = rows.iter().map(|(_, l)| l.width).fold(px0 * 3.0, f32::max);
    let hs: Vec<f32> = rows.iter().map(|(px, _)| (ma + md) * px).collect();
    let w = (inner + pad_x * 2.0).ceil() as u32;
    let h = (hs.iter().sum::<f32>() + gap * (rows.len().saturating_sub(1)) as f32 + pad_y * 2.0).ceil() as u32;
    let mut img = RgbaImage::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    let lw1 = px0 * 0.055;
    let o1 = lw1 / 2.0;
    stroke_rect(&mut img, o1, o1, wf - 2.0 * o1, hf - 2.0 * o1, lw1, color);
    let lw2 = px0 * 0.022;
    let o2 = px0 * 0.13;
    stroke_rect(&mut img, o2, o2, wf - 2.0 * o2, hf - 2.0 * o2, lw2, color);
    let mut y = pad_y;
    for (k, (px, l)) in rows.iter().enumerate() {
        draw_line(&mut img, l, (wf - l.width) / 2.0, y + ma * px, *px, color);
        y += hs[k] + gap;
    }
    img
}

/// `fitInto(src, bw, bh, k)`: the box's shape at `k` pixels per point (at most 2400 px on the long side), the
/// picture centred in it, never stretched.
pub fn fit_into(src: Option<&RgbaImage>, bw: f64, bh: f64, k: f64) -> RgbaImage {
    let k = k.min(2400.0 / bw.max(bh).max(1.0));
    let (cw, ch) = (((bw * k).round() as u32).max(1), ((bh * k).round() as u32).max(1));
    let mut c = RgbaImage::new(cw, ch);
    if let Some(src) = src {
        let s = (cw as f64 / src.width() as f64).min(ch as f64 / src.height() as f64);
        let (w, h) = ((src.width() as f64 * s).round().max(1.0) as u32, (src.height() as f64 * s).round().max(1.0) as u32);
        let r = image::imageops::resize(src, w, h, image::imageops::FilterType::Triangle);
        let (x, y) = ((cw as f64 - w as f64) / 2.0, (ch as f64 - h as f64) / 2.0);
        image::imageops::overlay(&mut c, &r, x.round() as i64, y.round() as i64);
    }
    c
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Check,
    Cross,
    Circle,
}

impl Mark {
    /// `MARK_OF`
    pub fn of(text: &str) -> Option<Mark> {
        match text {
            "✓" | "✔" => Some(Mark::Check),
            "✗" | "✘" => Some(Mark::Cross),
            "○" | "◯" => Some(Mark::Circle),
            _ => None,
        }
    }
}

fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((p.0 - a.0 - t * dx).powi(2) + (p.1 - a.1 - t * dy).powi(2)).sqrt()
}

/// `drawMark(kind, color, N)`: ✓ ✗ ○ as round-capped strokes in a 16-unit box scaled to `n` pixels.
pub fn render_mark(m: Mark, color: [u8; 3], n: u32) -> RgbaImage {
    let s = n as f32 / 16.0;
    let mut img = RgbaImage::new(n, n);
    let lw = if m == Mark::Circle { 1.35 } else { 1.6 } * s;
    let segs: Vec<((f32, f32), (f32, f32))> = match m {
        Mark::Check => vec![((3.6, 8.4), (6.5, 11.3)), ((6.5, 11.3), (12.6, 4.6))],
        Mark::Cross => vec![((4.0, 4.0), (12.0, 12.0)), ((12.0, 4.0), (4.0, 12.0))],
        Mark::Circle => vec![],
    };
    for y in 0..n {
        for x in 0..n {
            let p = ((x as f32 + 0.5) / s, (y as f32 + 0.5) / s);
            let d = if m == Mark::Circle {
                (((p.0 - 8.0).powi(2) + (p.1 - 8.0).powi(2)).sqrt() - 5.4).abs()
            } else {
                segs.iter().map(|&(a, b)| seg_dist(p, a, b)).fold(f32::MAX, f32::min)
            } * s;
            let c = (lw / 2.0 - d + 0.5).clamp(0.0, 1.0);
            if c > 0.0 {
                img.put_pixel(x, y, Rgba([color[0], color[1], color[2], (c * 255.0).round() as u8]));
            }
        }
    }
    img
}

/// `dayText(lang)`: today's date as the date stamp writes it ("2026. 11. 28." / "Nov 28, 2026").
pub fn day_text(korean: bool, year: i32, month: u32, day: u32) -> String {
    if korean {
        format!("{year}. {month}. {day}.")
    } else {
        const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        format!("{} {day}, {year}", M[(month.clamp(1, 12) - 1) as usize])
    }
}

/// `#rrggbb` → RGB (black when unreadable).
pub fn color(hex: &str) -> [u8; 3] {
    crate::fx::parse_hex(hex).unwrap_or([0x11, 0x13, 0x18])
}
