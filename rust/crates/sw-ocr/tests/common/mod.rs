//! Test images: lines of text drawn on white with the bundled IBM Plex Sans KR, and where each line and glyph
//! really is. Shared by the detector, recognizer and engine tests.
#![allow(dead_code)]

pub mod paper;

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};

pub type Quad = [[f32; 2]; 4];

pub struct Drawn {
    pub text: String,
    /// Origin x, top of the line's ascent..descent band.
    pub quad: Quad,
    /// One per char: the glyph's ink box (or its advance box for a space).
    pub glyphs: Vec<Quad>,
}

pub fn font() -> FontVec {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/fonts/IBMPlexSansKR-Regular.ttf");
    FontVec::try_from_vec(std::fs::read(p).expect("rust/app/fonts/IBMPlexSansKR-Regular.ttf")).unwrap()
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Quad {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// Draw `text` at pixel size `px` with its band's top-left at (x, y).
pub fn draw(img: &mut RgbaImage, f: &FontVec, text: &str, px: f32, x: f32, y: f32) -> Drawn {
    let sf = f.as_scaled(PxScale::from(px));
    let base = y + sf.ascent();
    let mut cx = x;
    let mut glyphs = Vec::new();
    let mut prev = None;
    for c in text.chars() {
        let id = sf.glyph_id(c);
        if let Some(p) = prev {
            cx += sf.kern(p, id);
        }
        let g = id.with_scale_and_position(PxScale::from(px), point(cx, base));
        let adv = sf.h_advance(id);
        match f.outline_glyph(g) {
            Some(o) => {
                let b = o.px_bounds();
                o.draw(|gx, gy, v| {
                    let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                    if px_ >= 0 && py_ >= 0 && (px_ as u32) < img.width() && (py_ as u32) < img.height() {
                        let p = img.get_pixel_mut(px_ as u32, py_ as u32);
                        let k = (255.0 * (1.0 - v)) as u8;
                        let k = k.min(p[0]);
                        *p = Rgba([k, k, k, 255]);
                    }
                });
                glyphs.push(rect(b.min.x, b.min.y, b.width(), b.height()));
            }
            None => glyphs.push(rect(cx, y, adv, sf.height())),
        }
        cx += adv;
        prev = Some(id);
    }
    Drawn { text: text.into(), quad: rect(x, y, cx - x, sf.ascent() - sf.descent()), glyphs }
}

pub fn white(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]))
}

fn bounds(q: &Quad) -> (f32, f32, f32, f32) {
    let xs = q.iter().map(|p| p[0]);
    let ys = q.iter().map(|p| p[1]);
    (xs.clone().fold(f32::MAX, f32::min), ys.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max), ys.fold(f32::MIN, f32::max))
}

/// Intersection over union of the two quads' axis-aligned boxes.
pub fn iou(a: &Quad, b: &Quad) -> f32 {
    let (ax0, ay0, ax1, ay1) = bounds(a);
    let (bx0, by0, bx1, by1) = bounds(b);
    let iw = (ax1.min(bx1) - ax0.max(bx0)).max(0.0);
    let ih = (ay1.min(by1) - ay0.max(by0)).max(0.0);
    let i = iw * ih;
    i / ((ax1 - ax0) * (ay1 - ay0) + (bx1 - bx0) * (by1 - by0) - i)
}

pub fn centre(q: &Quad) -> [f32; 2] {
    let (x0, y0, x1, y1) = bounds(q);
    [(x0 + x1) / 2.0, (y0 + y1) / 2.0]
}

/// Is `p` inside `q`'s box grown by `pad` (a share of its size) on every side?
pub fn inside(p: [f32; 2], q: &Quad, pad: f32) -> bool {
    let (x0, y0, x1, y1) = bounds(q);
    let (dx, dy) = ((x1 - x0) * pad, (y1 - y0) * pad);
    p[0] >= x0 - dx && p[0] <= x1 + dx && p[1] >= y0 - dy && p[1] <= y1 + dy
}

/// Character error rate: edit distance / reference length.
pub fn cer(truth: &str, got: &str) -> f32 {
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

// ---- engine checks shared by the Paddle and Vision tests ----

pub const PAGE_LINES: [&str; 5] = [
    "급여명세서 2026년 11월",
    "성명 홍길동  Employee: Hong Gildong",
    "주민등록번호 900101-1234567",
    "Account 110-234-567890 Shinhan Bank",
    "Phone 010-1234-5678",
];

/// The five page lines drawn at `px` on a `w`×`h` page, spaced evenly from the top.
pub fn page(w: u32, h: u32, px: f32) -> (RgbaImage, Vec<Drawn>) {
    let f = font();
    let mut img = white(w, h);
    let step = px * 3.0;
    let d = PAGE_LINES.iter().enumerate().map(|(i, t)| draw(&mut img, &f, t, px, px * 2.0, px * 2.0 + step * i as f32)).collect();
    (img, d)
}

pub fn req<'a>(img: &'a RgbaImage, roi: Option<[u32; 4]>) -> sw_ocr::OcrRequest<'a> {
    sw_ocr::OcrRequest { image: img, roi, words: &[] }
}

pub fn check_reads_a_page(e: &dyn sw_ocr::OcrEngine) {
    let (img, _) = page(1400, 900, 36.0);
    let p = e.read(&req(&img, None)).unwrap();
    assert_eq!(p.lines.len() >= 5, true, "{:?}", p.lines.iter().map(|l| &l.text).collect::<Vec<_>>());
    let got = p.to_page_text(1.0).text;
    let c = cer(&PAGE_LINES.join("\n"), &got);
    assert!(c <= 0.02, "CER {c}: {got:?}");
}

pub fn check_char_boxes_hit_glyphs(e: &dyn sw_ocr::OcrEngine, pad: f32) {
    let (img, d) = page(1400, 900, 36.0);
    let p = e.read(&req(&img, None)).unwrap();
    let truth = &d[2];
    let tstart = truth.text.find("1234567").map(|b| truth.text[..b].chars().count()).unwrap();
    let line = p.lines.iter().find(|l| l.text.contains("1234567")).expect("line with 1234567");
    let lstart = line.text.find("1234567").map(|b| line.text[..b].chars().count()).unwrap();
    for k in 0..7 {
        let c = centre(&line.chars[lstart + k].quad);
        assert!(inside(c, &truth.glyphs[tstart + k], pad), "char {k}: centre {c:?} vs glyph {:?}", truth.glyphs[tstart + k]);
    }
}

pub fn check_roi_limits_the_read(e: &dyn sw_ocr::OcrEngine) {
    let (img, d) = page(1400, 900, 36.0);
    let last = &d[4].quad;
    let y = (last[0][1] - 20.0) as u32;
    let p = e.read(&req(&img, Some([0, y, 1400, 900 - y]))).unwrap();
    assert_eq!(p.lines.len(), 1, "{:?}", p.lines.iter().map(|l| &l.text).collect::<Vec<_>>());
    assert!(iou(&p.lines[0].quad, last) >= 0.5, "{:?} vs {last:?}", p.lines[0].quad);
}

pub fn check_blank_page_reads_empty(e: &dyn sw_ocr::OcrEngine) {
    let img = white(1000, 700);
    assert!(e.read(&req(&img, None)).unwrap().lines.is_empty());
}

/// A made-up ID card (856×540) with its registration number where KIT_SPEC expects it, and that number's ink box.
pub fn card() -> (RgbaImage, Quad) {
    let f = font();
    let mut c = RgbaImage::from_pixel(856, 540, Rgba([236, 241, 247, 255]));
    draw(&mut c, &f, "주민등록증", 40.0, 50.0, 30.0);
    draw(&mut c, &f, "김하늘", 34.0, 342.0, 120.0);
    let d = draw(&mut c, &f, "900101-1234567", 32.0, 345.0, 178.0);
    draw(&mut c, &f, "서울특별시 종로구 세종대로 12", 24.0, 342.0, 250.0);
    let (x0, y0, x1, y1) = d.glyphs.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, q| (b.0.min(q[0][0]), b.1.min(q[0][1]), b.2.max(q[2][0]), b.3.max(q[2][1])));
    (c, rect(x0, y0, x1 - x0, y1 - y0))
}
