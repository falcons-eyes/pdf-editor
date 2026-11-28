//! A hayro-interpret device that sees what a reader would see: text runs (one per show-text operator, as
//! pdf.js's operator list has them) with position, size, render mode, colours and opacity, and the shapes and
//! images drawn before each run (for the hidden text check's "what is under this text").

use crate::{fonts, RenderDoc, Result};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps, InterpreterCache,
    Paint, SoftMask,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect, Shape, Vec2};

/// A run of text as drawn by one show-text operator (`Tj`, `TJ`, `'`, `"`).
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRun {
    /// The text (from `ToUnicode`, the encoding, or the CID collection's UCS2 map). A space is put where a
    /// `TJ` gap is wider than a quarter em, as pdf.js does.
    pub text: String,
    /// Box in PDF user space (points, y up): from the first glyph's origin to the end of the last glyph's
    /// advance, one font size high from the baseline (the same box pdf.js-based code computes).
    pub bbox: [f32; 4],
    /// The same box in view space (points at scale 1, origin top-left, y down, after rotation and crop box).
    pub view_bbox: [f32; 4],
    /// Font size on the page in points (the font size times the vertical scale of text matrix and CTM).
    pub size: f32,
    /// Horizontal size in points (font size times horizontal scaling and the horizontal scale of the matrices).
    pub h_size: f32,
    /// Render mode: 0 fill, 1 stroke, 2 fill and stroke, 3 invisible. Clip modes 4, 5, 6 come out as 0, 1, 2 and
    /// clip-only 7 as 3 (hayro does not tell them apart; for what is seen on paper they are the same).
    pub mode: u8,
    /// Fill colour as sRGB bytes, `None` for a pattern or shading.
    pub fill: Option<[u8; 3]>,
    /// Fill opacity (`ca` times any enclosing group opacity), 0..1.
    pub fill_alpha: f32,
    /// Stroke colour as sRGB bytes, `None` for a pattern.
    pub stroke: Option<[u8; 3]>,
    /// Stroke opacity (`CA` times group opacity), 0..1.
    pub stroke_alpha: f32,
    /// Vertical writing (a `-V` CMap).
    pub vertical: bool,
    /// How many glyphs had no Unicode value.
    pub unmapped: usize,
    /// How many shapes and images were drawn on the page before this run (index into the cover list).
    #[serde(skip)]
    pub(crate) under: usize,
}

/// A filled shape or image drawn on the page: its box in user space, its colour if known (an image or a
/// pattern has none), and its opacity.
#[derive(Clone, Debug)]
pub(crate) struct Cover {
    pub b: [f64; 4],
    pub color: Option<[u8; 3]>,
    pub alpha: f32,
}

pub(crate) struct Collected {
    pub runs: Vec<TextRun>,
    pub covers: Vec<Cover>,
    /// All glyphs' text in content order, with pdf.js's fallback for glyphs without a Unicode value (the
    /// character code itself), for the forms fingerprint.
    pub fp_text: String,
}

/// Identifies a glyph run: the scratch buffer is reused, so its address alone is not enough; the first and
/// last glyph's placement tell two runs apart.
#[derive(Clone, Copy, PartialEq)]
struct RunId(usize, usize, [f64; 6], [f64; 6]);

struct Collector {
    view: Affine,
    view_box: [f64; 4],
    runs: Vec<TextRun>,
    covers: Vec<Cover>,
    fp_text: String,
    groups: Vec<f32>,
    // the glyph run last seen: fill + stroke (mode 2) arrive as two calls on the same glyphs
    last_run: Option<RunId>,
}

fn rgb_alpha(paint: &Paint<'_>) -> (Option<[u8; 3]>, f32) {
    match paint {
        Paint::Color(c) => {
            let rgba = c.to_rgba();
            let b = rgba.to_rgba8();
            (Some([b[0], b[1], b[2]]), rgba.components()[3])
        }
        Paint::Pattern(_) => (None, 1.0),
    }
}

fn box_of(pts: &[Point]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in pts {
        b[0] = b[0].min(p.x);
        b[1] = b[1].min(p.y);
        b[2] = b[2].max(p.x);
        b[3] = b[3].max(p.y);
    }
    b
}

fn rect_through(t: Affine, r: Rect) -> [f64; 4] {
    box_of(&[t * Point::new(r.x0, r.y0), t * Point::new(r.x1, r.y0), t * Point::new(r.x0, r.y1), t * Point::new(r.x1, r.y1)])
}

fn f4(b: [f64; 4]) -> [f32; 4] {
    [b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32]
}

fn push_bf(s: &mut String, bf: &BfString) {
    match bf {
        BfString::Char(c) => s.push(*c),
        BfString::String(t) => s.push_str(t),
    }
}

/// Unicode "Cf" (format) characters, which pdf.js leaves out of the text content.
fn is_format_char(c: char) -> bool {
    matches!(c as u32, 0xAD | 0x600..=0x605 | 0x61C | 0x6DD | 0x70F | 0x890..=0x891 | 0x8E2 | 0x180E | 0x200B..=0x200F | 0x202A..=0x202E
        | 0x2060..=0x2064 | 0x2066..=0x206F | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Unicode "Mn" marks pdf.js treats as zero-width diacritics (the common combining blocks).
fn is_zero_width_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36F | 0x483..=0x487 | 0x591..=0x5BD | 0x610..=0x61A | 0x64B..=0x65F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20FF | 0x302A..=0x302D | 0x3099..=0x309A | 0xFE20..=0xFE2F)
}

impl Collector {
    /// pdf.js `getTextContent` for one glyph: skip format marks, skip glyphs whose origin is off the page
    /// (zero-width diacritics excepted), use the character code when there is no Unicode value.
    fn fp_glyph(&mut self, uni: Option<&BfString>, code: u32, origin: Point, width: f64, vertical: bool) {
        let s = match uni {
            Some(BfString::Char(c)) => c.to_string(),
            Some(BfString::String(t)) => t.clone(),
            None => match char::from_u32(code) {
                Some(c) if c != '\0' => c.to_string(),
                _ => return,
            },
        };
        if s.chars().last().is_some_and(is_format_char) {
            return;
        }
        let [x0, y0, x1, y1] = self.view_box;
        let (px, py) = (origin.x, origin.y);
        let off = if vertical {
            px < x0 || px > x1 || py + width < y0 || py > y1
        } else {
            px + width < x0 || px > x1 || py < y0 || py > y1
        };
        if off && !s.chars().any(is_zero_width_mark) {
            return;
        }
        self.fp_text.push_str(&s);
    }

    fn group_alpha(&self) -> f32 {
        self.groups.last().copied().unwrap_or(1.0)
    }

    fn cover(&mut self, b: [f64; 4], color: Option<[u8; 3]>, alpha: f32) {
        if b.iter().all(|v| v.is_finite()) {
            self.covers.push(Cover { b, color, alpha });
        }
    }

    fn glyph_run(&mut self, run: &GlyphRun<'_, '_>, props: &DrawProps<'_>, mode: &DrawMode) {
        let glyphs = run.glyphs();
        if glyphs.is_empty() {
            return;
        }
        let id = RunId(
            glyphs.as_ptr() as usize,
            glyphs.len(),
            (props.transform * glyphs[0].transform()).as_coeffs(),
            (props.transform * glyphs[glyphs.len() - 1].transform()).as_coeffs(),
        );
        let ga = self.group_alpha();
        let (color, alpha) = rgb_alpha(&props.paint);
        // the stroke half of fill + stroke: add the stroke to the run just recorded
        if self.last_run == Some(id) {
            if let (DrawMode::Stroke(_), Some(last)) = (mode, self.runs.last_mut()) {
                last.mode = 2;
                last.stroke = color;
                last.stroke_alpha = alpha * ga;
            }
            return;
        }
        self.last_run = Some(id);

        let mut text = String::new();
        let mut unmapped = 0;
        let mut pts: Vec<Point> = Vec::with_capacity(glyphs.len() * 4);
        let first = props.transform * glyphs[0].transform();
        let [a, b, c, d, _, _] = first.as_coeffs();
        let up = Vec2::new(c * 1000.0, d * 1000.0);
        let size = up.hypot();
        let h_size = (a * 1000.0).hypot(b * 1000.0);
        let mut prev_end: Option<Point> = None;
        for (i, g) in glyphs.iter().enumerate() {
            let t = props.transform * g.transform();
            let origin = t * Point::ORIGIN;
            let [ga_, gb, ..] = t.as_coeffs();
            let xdir = Vec2::new(ga_ * 1000.0, gb * 1000.0); // one em along the baseline, in user space
            if let Some(pe) = prev_end {
                // a TJ gap wider than a quarter em reads as a space (pdf.js: adjustment < -250)
                let em = xdir.hypot().max(1e-9);
                if (origin - pe).dot(xdir) / em > 0.25 * em && !text.ends_with(' ') {
                    text.push(' ');
                }
            }
            let uni = g.as_unicode();
            match &uni {
                Some(bf) => push_bf(&mut text, bf),
                None => unmapped += 1,
            }
            let adv = match &**g {
                Glyph::Outline(o) => o.advance_width(),
                Glyph::Type3(t3) => t3.advance_width(),
            };
            let adv = adv.map(|w| w as f64 / 1000.0).unwrap_or_else(|| {
                // no width: up to the next glyph, or the outline's right edge
                glyphs.get(i + 1).map_or(0.5, |n| {
                    let o2 = props.transform * n.transform() * Point::ORIGIN;
                    (o2 - origin).dot(xdir) / xdir.hypot2().max(1e-12)
                })
            });
            self.fp_glyph(uni.as_ref(), g.char_code(), origin, (xdir * adv).hypot(), run.writing_mode() == WritingMode::Vertical);
            let end = origin + xdir * adv;
            prev_end = Some(end);
            if i == 0 || i == glyphs.len() - 1 {
                pts.extend([origin, end, origin + up, end + up]);
            }
        }
        let bb = box_of(&pts);
        let view = rect_through(self.view, Rect::new(bb[0], bb[1], bb[2], bb[3]));
        let (mode_n, fill, fa, stroke, sa) = match mode {
            DrawMode::Fill(_) => (0, color, alpha * ga, None, 1.0),
            DrawMode::Stroke(_) => (1, None, 1.0, color, alpha * ga),
            DrawMode::FillAndStroke(..) => (2, color, alpha * ga, color, alpha * ga),
            DrawMode::Invisible => (3, color, alpha * ga, None, 1.0),
        };
        self.runs.push(TextRun {
            text,
            bbox: f4(bb),
            view_bbox: f4(view),
            size: size as f32,
            h_size: h_size as f32,
            mode: mode_n,
            fill,
            fill_alpha: fa,
            stroke,
            stroke_alpha: sa,
            vertical: run.writing_mode() == WritingMode::Vertical,
            unmapped,
            under: self.covers.len(),
        });
    }
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, draw_mode: &DrawMode) {
        self.last_run = None;
        if matches!(draw_mode, DrawMode::Fill(_) | DrawMode::FillAndStroke(..)) {
            let (color, alpha) = rgb_alpha(&props.paint);
            let b = rect_through(props.transform, path.bounding_box());
            self.cover(b, color, alpha * self.group_alpha());
        }
    }

    fn draw_rect(&mut self, rect: &Rect, props: DrawProps<'a>, draw_mode: &DrawMode) {
        self.draw_path(&rect.to_path(0.1), props, draw_mode);
    }

    fn push_clip_path(&mut self, _: &ClipPath) {}

    fn push_transparency_group(&mut self, opacity: f32, _: Option<SoftMask<'a>>, _: BlendMode) {
        let a = self.group_alpha() * opacity;
        self.groups.push(a);
    }

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, draw_mode: &DrawMode) {
        self.glyph_run(run, &props, draw_mode);
    }

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        self.last_run = None;
        let (w, h) = (image.width() as f64, image.height() as f64);
        let b = rect_through(props.transform, Rect::new(0.0, 0.0, w, h));
        let ga = self.group_alpha();
        match image {
            Image::Raster(_) => self.cover(b, None, ga),
            Image::Stencil(s) => {
                let mut paint = (None, 1.0);
                s.with_stencil(|_, p| paint = rgb_alpha(p), Some((1, 1)));
                self.cover(b, paint.0, paint.1 * ga);
            }
        }
    }

    fn pop_clip(&mut self) {}

    fn pop_transparency_group(&mut self) {
        self.groups.pop();
    }
}

pub(crate) fn collect(page: &Page<'_>) -> Collected {
    collect_with(page, &InterpreterCache::new())
}

/// [`collect`] with a cache shared between pages of one document (fonts parsed once).
pub(crate) fn collect_with<'a>(page: &Page<'a>, cache: &InterpreterCache<'a>) -> Collected {
    let settings = fonts::settings(false);
    let huge = Rect::new(-1e7, -1e7, 1e7, 1e7);
    let mut ctx = Context::new(Affine::IDENTITY, huge, cache, page.xref(), settings);
    let mut dev = Collector {
        view: page.initial_transform(true).to_kurbo(),
        view_box: {
            let v = page.intersected_crop_box();
            [v.x0.min(v.x1), v.y0.min(v.y1), v.x0.max(v.x1), v.y0.max(v.y1)]
        },
        runs: Vec::new(),
        covers: Vec::new(),
        fp_text: String::new(),
        groups: Vec::new(),
        last_run: None,
    };
    interpret_page(page, &mut ctx, &mut dev);
    Collected { runs: dev.runs, covers: dev.covers, fp_text: dev.fp_text }
}

impl RenderDoc {
    /// Text runs on page `i` in content order.
    pub fn text_runs(&self, i: usize) -> Result<Vec<TextRun>> {
        Ok(collect(self.page(i)?).runs)
    }

    /// The page's text in content order (for search and copy): a line break where the baseline moves by more
    /// than half the font size, a space where runs on a line are apart by more than a fifth of it.
    pub fn page_text(&self, i: usize) -> Result<String> {
        let mut out = String::new();
        let mut prev: Option<TextRun> = None;
        for r in self.text_runs(i)? {
            if r.text.is_empty() {
                continue;
            }
            if let Some(p) = &prev {
                let size = r.size.max(p.size).max(1.0);
                let (base, pbase) = (r.view_bbox[3], p.view_bbox[3]);
                if (base - pbase).abs() > size * 0.5 && !r.vertical {
                    out.push('\n');
                } else if r.view_bbox[0] - p.view_bbox[2] > size * 0.2 && !out.ends_with(char::is_whitespace) && !r.text.starts_with(char::is_whitespace) {
                    out.push(' ');
                }
            }
            out.push_str(&r.text);
            prev = Some(r);
        }
        Ok(out)
    }
}
