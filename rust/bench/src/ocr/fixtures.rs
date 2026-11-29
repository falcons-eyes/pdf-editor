//! Made-up documents for the OCR benchmark, drawn in memory with IBM Plex Sans KR, so the true text and every
//! glyph's box are known. All people, numbers and companies are invented (rust/ARCHITECTURE.md rule 8).
//!
//! `clean_set` draws flat documents; `photo_set` turns each into a phone-photo look (perspective tilt up to
//! 12°, rotation ±3°, blur σ ≤ 1.2, a glare spot, JPEG quality 60–85) and moves every box with the image.

use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};
use sw_ocr::Quad;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    IdCard,
    License,
    BankBook,
    BizReg,
    Payslip,
    Letter,
}

#[derive(Clone, Debug)]
pub struct TrueLine {
    pub text: String,
    pub quad: Quad,
    /// One per char: the glyph's ink box (an advance box for spaces).
    pub glyphs: Vec<Quad>,
}

#[derive(Clone, Debug)]
pub struct Target {
    /// "rrn" | "card" | "account" | "phone"
    pub what: &'static str,
    pub text: String,
    /// The ink box of the target's characters.
    pub quad: Quad,
}

#[derive(Clone, Debug)]
pub struct Fixture {
    pub name: String,
    pub kind: Kind,
    pub image: RgbaImage,
    pub lines: Vec<TrueLine>,
    pub targets: Vec<Target>,
}

/// A small deterministic generator (xorshift64*); no crates, same numbers on every machine.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.unit()
    }
    pub fn digits(&mut self, n: usize) -> String {
        (0..n).map(|_| char::from(b'0' + self.below(10) as u8)).collect()
    }
    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len() as u64) as usize]
    }
}

pub fn luhn_ok(d: &str) -> bool {
    let mut s = 0;
    for (i, c) in d.chars().rev().enumerate() {
        let mut x = c.to_digit(10).unwrap_or(0);
        if i % 2 == 1 {
            x *= 2;
            if x > 9 {
                x -= 9;
            }
        }
        s += x;
    }
    s % 10 == 0
}

const NAMES: [&str; 8] = ["김하늘", "이도윤", "박서연", "최민준", "정하은", "강지호", "윤서아", "한유진"];
const LATIN: [&str; 8] = ["Kim Haneul", "Lee Doyun", "Park Seoyeon", "Choi Minjun", "Jung Haeun", "Kang Jiho", "Yoon Seoa", "Han Yujin"];
const BANKS: [&str; 5] = ["한빛", "새벽", "누리", "다온", "가람"];
const STREETS: [&str; 5] = ["세종대로", "테헤란로", "해운대로", "중앙로", "한강대로"];

fn rrn(r: &mut Rng) -> String {
    let y = r.below(100);
    let m = 1 + r.below(12);
    let d = 1 + r.below(28);
    format!("{y:02}{m:02}{d:02}-{}{}", 1 + r.below(4), r.digits(6))
}
fn mobile(r: &mut Rng) -> String {
    format!("010-{}-{}", r.digits(4), r.digits(4))
}
fn landline(r: &mut Rng) -> String {
    format!("02-{}-{}", r.digits(3), r.digits(4))
}
fn account(r: &mut Rng) -> String {
    format!("{}-{}-{}", r.digits(3), r.digits(3), r.digits(6))
}
fn card(r: &mut Rng) -> String {
    let mut d = format!("4{}", r.digits(14));
    let check = (0..10).find(|c| luhn_ok(&format!("{d}{c}"))).unwrap();
    d.push(char::from(b'0' + check as u8));
    format!("{} {} {} {}", &d[0..4], &d[4..8], &d[8..12], &d[12..16])
}

/// IBM Plex Sans KR from rust/app/fonts, or from `SW_FONT` (on a phone, where the source tree is not).
pub fn font() -> FontVec {
    let p = std::env::var("SW_FONT").unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../app/fonts/IBMPlexSansKR-Regular.ttf").into());
    FontVec::try_from_vec(std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap()
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Quad {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

fn union(qs: &[Quad]) -> Quad {
    let xs = qs.iter().flat_map(|q| q.iter().map(|p| p[0]));
    let ys = qs.iter().flat_map(|q| q.iter().map(|p| p[1]));
    let (x0, x1) = xs.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let (y0, y1) = ys.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// A document being drawn: text goes on in lines, targets are marked inside them.
struct Doc<'f> {
    font: &'f FontVec,
    img: RgbaImage,
    lines: Vec<TrueLine>,
    targets: Vec<Target>,
}

impl<'f> Doc<'f> {
    fn new(font: &'f FontVec, w: u32, h: u32, paper: [u8; 3]) -> Self {
        Doc { font, img: RgbaImage::from_pixel(w, h, Rgba([paper[0], paper[1], paper[2], 255])), lines: vec![], targets: vec![] }
    }

    /// Draw `text` at size `px`, band top-left at (x, y); `marks` are (kind, substring) targets inside it.
    fn line(&mut self, text: &str, px: f32, x: f32, y: f32, ink: u8, marks: &[(&'static str, &str)]) {
        let sf = self.font.as_scaled(PxScale::from(px));
        let base = y + sf.ascent();
        let mut cx = x;
        let mut glyphs = Vec::new();
        let mut prev = None;
        for c in text.chars() {
            let id = sf.glyph_id(c);
            if let Some(p) = prev {
                cx += sf.kern(p, id);
            }
            let adv = sf.h_advance(id);
            let g = id.with_scale_and_position(PxScale::from(px), point(cx, base));
            match self.font.outline_glyph(g) {
                Some(o) => {
                    let b = o.px_bounds();
                    let img = &mut self.img;
                    o.draw(|gx, gy, v| {
                        let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                        if px_ >= 0 && py_ >= 0 && (px_ as u32) < img.width() && (py_ as u32) < img.height() {
                            let p = img.get_pixel_mut(px_ as u32, py_ as u32);
                            for ch in 0..3 {
                                p[ch] = (p[ch] as f32 * (1.0 - v) + ink as f32 * v) as u8;
                            }
                        }
                    });
                    glyphs.push(rect(b.min.x, b.min.y, b.width(), b.height()));
                }
                None => glyphs.push(rect(cx, y + sf.ascent() * 0.3, adv, sf.ascent() * 0.6)),
            }
            cx += adv;
            prev = Some(id);
        }
        for &(what, sub) in marks {
            let b = text.find(sub).expect("mark inside its line");
            let start = text[..b].chars().count();
            let n = sub.chars().count();
            self.targets.push(Target { what, text: sub.to_string(), quad: union(&glyphs[start..start + n]) });
        }
        self.lines.push(TrueLine { text: text.into(), quad: rect(x, y, cx - x, sf.ascent() - sf.descent()), glyphs });
    }

    fn done(self, name: String, kind: Kind) -> Fixture {
        Fixture { name, kind, image: self.img, lines: self.lines, targets: self.targets }
    }
}

fn id_card(f: &FontVec, r: &mut Rng, i: usize, license: bool) -> Fixture {
    // 85.6 × 54 mm at 1000 px; the number sits in KIT_SPEC's box (x 0.40, y 0.32 or 0.38, w 0.34, h 0.10)
    let (w, h) = (1000u32, 631u32);
    let mut d = Doc::new(f, w, h, [236, 241, 247]);
    let n = r.below(8) as usize;
    let num = rrn(r);
    let fy = if license { 0.38 } else { 0.32 } * h as f32;
    d.line(if license { "자동차운전면허증" } else { "주민등록증" }, 46.0, 60.0, 40.0, 30, &[]);
    if license {
        d.line(&format!("{}-{}-{}-{}", r.digits(2), r.digits(2), r.digits(6), r.digits(2)), 30.0, 60.0, 120.0, 40, &[]);
    }
    d.line(NAMES[n], 40.0, 400.0, fy - 64.0, 20, &[]);
    d.line(&num, 38.0, 400.0, fy + 6.0, 20, &[("rrn", &num)]);
    d.line(&format!("서울특별시 종로구 {} {}", r.pick(&STREETS), 1 + r.below(300)), 28.0, 400.0, fy + 80.0, 40, &[]);
    d.line(&format!("20{:02}. {}. {}.", 15 + r.below(10), 1 + r.below(12), 1 + r.below(28)), 26.0, 400.0, 0.80 * h as f32, 40, &[]);
    d.done(format!("{}-{i}", if license { "license" } else { "id" }), if license { Kind::License } else { Kind::IdCard })
}

fn bank_book(f: &FontVec, r: &mut Rng, i: usize) -> Fixture {
    let mut d = Doc::new(f, 1240, 1754, [252, 250, 244]);
    let n = r.below(8) as usize;
    let bank = *r.pick(&BANKS);
    let acct = account(r);
    d.line(&format!("{bank}은행 보통예금 통장"), 52.0, 100.0, 120.0, 20, &[]);
    d.line(&format!("예금주 {}", NAMES[n]), 36.0, 100.0, 1090.0, 30, &[]);
    d.line(&format!("계좌번호 {acct}"), 36.0, 100.0, 1160.0, 30, &[("account", &acct)]);
    d.line(&format!("발행일 2026. {}. {}.", 1 + r.below(12), 1 + r.below(28)), 30.0, 100.0, 1240.0, 50, &[]);
    for k in 0..4 {
        d.line(&format!("2026-1{}-{:02}  입금  {},000", k, 1 + r.below(28), 1 + r.below(900)), 28.0, 100.0, 300.0 + 70.0 * k as f32, 50, &[]);
    }
    d.done(format!("bank-{i}"), Kind::BankBook)
}

fn biz_reg(f: &FontVec, r: &mut Rng, i: usize) -> Fixture {
    let mut d = Doc::new(f, 1240, 1754, [255, 255, 255]);
    let tel = landline(r);
    d.line("사업자등록증", 56.0, 420.0, 140.0, 20, &[]);
    d.line(&format!("등록번호 {}-{}-{}", r.digits(3), r.digits(2), r.digits(5)), 34.0, 120.0, 320.0, 20, &[]);
    d.line(&format!("상호 {}상점", r.pick(&BANKS)), 34.0, 120.0, 400.0, 20, &[]);
    d.line(&format!("대표자 {}", r.pick(&NAMES)), 34.0, 120.0, 480.0, 20, &[]);
    d.line(&format!("사업장 소재지 부산광역시 해운대구 {} {}", r.pick(&STREETS), 1 + r.below(200)), 30.0, 120.0, 560.0, 20, &[]);
    d.line(&format!("전화번호 {tel}"), 34.0, 120.0, 640.0, 20, &[("phone", &tel)]);
    d.done(format!("biz-{i}"), Kind::BizReg)
}

fn payslip(f: &FontVec, r: &mut Rng, i: usize) -> Fixture {
    let mut d = Doc::new(f, 1240, 1754, [255, 255, 255]);
    let n = r.below(8) as usize;
    let (num, acct, tel) = (rrn(r), account(r), mobile(r));
    d.line(&format!("급여명세서 2026년 {}월", 1 + r.below(12)), 48.0, 120.0, 120.0, 20, &[]);
    d.line(&format!("성명 {}  Employee: {}", NAMES[n], LATIN[n]), 32.0, 120.0, 260.0, 20, &[]);
    d.line(&format!("주민등록번호 {num}"), 32.0, 120.0, 330.0, 20, &[("rrn", &num)]);
    d.line(&format!("지급계좌 {}은행 {acct}", r.pick(&BANKS)), 32.0, 120.0, 400.0, 20, &[("account", &acct)]);
    d.line(&format!("연락처 {tel}"), 32.0, 120.0, 470.0, 20, &[("phone", &tel)]);
    for (k, item) in ["기본급", "식대", "국민연금", "건강보험"].iter().enumerate() {
        d.line(&format!("{item}  {},{:03}원", 1 + r.below(3000), r.below(1000)), 30.0, 120.0, 600.0 + 60.0 * k as f32, 40, &[]);
    }
    d.done(format!("payslip-{i}"), Kind::Payslip)
}

fn letter(f: &FontVec, r: &mut Rng, i: usize) -> Fixture {
    let mut d = Doc::new(f, 1240, 1754, [255, 255, 255]);
    let n = r.below(8) as usize;
    let (tel, cc) = (mobile(r), card(r));
    d.line(&format!("Dear {},", LATIN[n]), 34.0, 120.0, 140.0, 20, &[]);
    d.line("환불 요청 건으로 연락드립니다. Thank you for your order.", 30.0, 120.0, 220.0, 20, &[]);
    d.line(&format!("Please call me at {tel} 평일 오후", ), 30.0, 120.0, 290.0, 20, &[("phone", &tel)]);
    d.line(&format!("결제 카드 Card {cc}"), 30.0, 120.0, 360.0, 20, &[("card", &cc)]);
    d.line(&format!("Best regards, {}", NAMES[n]), 30.0, 120.0, 460.0, 20, &[]);
    d.done(format!("letter-{i}"), Kind::Letter)
}

/// 30 flat documents: five of each kind.
pub fn clean_set(seed: u64) -> Vec<Fixture> {
    let f = font();
    let mut r = Rng::new(seed);
    let mut out = Vec::new();
    for i in 0..5 {
        out.push(id_card(&f, &mut r, i, false));
        out.push(id_card(&f, &mut r, i, true));
        out.push(bank_book(&f, &mut r, i));
        out.push(biz_reg(&f, &mut r, i));
        out.push(payslip(&f, &mut r, i));
        out.push(letter(&f, &mut r, i));
    }
    out
}

/// Every clean fixture as a phone photo of it on a desk.
pub fn photo_set(seed: u64) -> Vec<Fixture> {
    let mut r = Rng::new(seed ^ 0x5eed);
    clean_set(seed).into_iter().map(|f| photograph(f, &mut r)).collect()
}

fn photograph(f: Fixture, r: &mut Rng) -> Fixture {
    let (w, h) = (f.image.width() as f32, f.image.height() as f32);
    let m = 0.08 * w.max(h);
    let (cw, ch) = ((w + 2.0 * m) as u32, (h + 2.0 * m) as u32);
    // perspective: pull each corner in by up to tan(12°) of the side, then rotate ±3° about the centre
    let k = (12f32).to_radians().tan() * 0.5;
    let jit = |r: &mut Rng, s: f32| r.range(0.0, k * s * 0.5);
    let mut dst = [
        (m + jit(r, w), m + jit(r, h)),
        (m + w - jit(r, w), m + jit(r, h)),
        (m + w - jit(r, w), m + h - jit(r, h)),
        (m + jit(r, w), m + h - jit(r, h)),
    ];
    let a = r.range(-3.0, 3.0).to_radians();
    let (cx, cy) = (cw as f32 / 2.0, ch as f32 / 2.0);
    for p in dst.iter_mut() {
        let (x, y) = (p.0 - cx, p.1 - cy);
        *p = (cx + x * a.cos() - y * a.sin(), cy + x * a.sin() + y * a.cos());
    }
    let src = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    let proj = Projection::from_control_points(src, dst).expect("projection");
    let desk = Rgba([118 + r.below(30) as u8, 96 + r.below(30) as u8, 78 + r.below(20) as u8, 255]);
    let mut img = RgbaImage::from_pixel(cw, ch, desk);
    warp_into(&f.image, proj, Interpolation::Bilinear, Border::Constant(desk), &mut img);
    // glare: a soft white ellipse somewhere on the page
    let (gx, gy, gr) = (r.range(m, m + w), r.range(m, m + h), r.range(0.08, 0.18) * w);
    let strength = r.range(0.25, 0.5);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let d = (((x as f32 - gx) / gr).powi(2) + ((y as f32 - gy) / (gr * 0.6)).powi(2)).sqrt();
        if d < 1.0 {
            let t = strength * (1.0 - d * d);
            for c in 0..3 {
                p[c] = (p[c] as f32 * (1.0 - t) + 255.0 * t) as u8;
            }
        }
    }
    let sigma = r.range(0.3, 1.2);
    let img = image::DynamicImage::ImageRgba8(imageproc::filter::gaussian_blur_f32(&img, sigma)).to_rgb8();
    let mut jpeg = Vec::new();
    let q = 60 + r.below(26) as u8;
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, q).encode_image(&img).expect("jpeg");
    let img = image::load_from_memory(&jpeg).expect("jpeg decode").to_rgba8();
    let mv = |q: &Quad| q.map(|p| {
        let (x, y) = proj * (p[0], p[1]);
        [x, y]
    });
    Fixture {
        name: format!("{}-photo", f.name),
        kind: f.kind,
        image: img,
        lines: f.lines.iter().map(|l| TrueLine { text: l.text.clone(), quad: mv(&l.quad), glyphs: l.glyphs.iter().map(mv).collect() }).collect(),
        targets: f.targets.iter().map(|t| Target { what: t.what, text: t.text.clone(), quad: mv(&t.quad) }).collect(),
    }
}
