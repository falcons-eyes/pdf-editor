//! Phone-like photos of paper: a sheet (off-white, lines of Korean and English text, a dark block) warped by a
//! known projection onto a textured desk, so a test knows exactly where the sheet's corners are.

use super::{draw, font, Quad};
use image::{Rgba, RgbaImage};
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};

#[derive(Clone, Copy)]
pub enum Desk {
    /// Brown with a wavy grain.
    Wood,
    /// Mid grey.
    Grey,
    /// Light wood nearly as bright as paper, with rows of dark holes.
    Pegboard,
}

/// The dark block on every sheet, as shares of its width and height: [x0, y0, x1, y1].
pub const BLOCK: [f32; 4] = [0.08, 0.05, 0.22, 0.10];

const LINES: [&str; 10] = [
    "계약서 CONTRACT",
    "갑과 을은 다음과 같이 계약을 체결한다.",
    "The parties agree to the following terms.",
    "제1조 (목적) 이 계약은 용역의 범위를 정한다.",
    "Article 1. Scope of the services.",
    "제2조 (기간) 2026년 1월 1일부터 12월 31일까지",
    "Term: January 1 to December 31, 2026",
    "제3조 (대금) 금 일천만 원정 (₩10,000,000)",
    "Payment within 30 days of the invoice.",
    "서명 Signature: ____________________",
];

fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}

/// Noise in -a..=a.
fn noise(s: &mut u64, a: i32) -> i32 {
    (next(s) % (2 * a as u64 + 1)) as i32 - a
}

/// A sheet `w`×`h` px: off-white, the dark block at [`BLOCK`], then lines of text down most of the page.
pub fn sheet(w: u32, h: u32) -> RgbaImage {
    let f = font();
    let mut img = RgbaImage::from_pixel(w, h, Rgba([248, 247, 242, 255]));
    let (wf, hf) = (w as f32, h as f32);
    for y in (BLOCK[1] * hf) as u32..(BLOCK[3] * hf) as u32 {
        for x in (BLOCK[0] * wf) as u32..(BLOCK[2] * wf) as u32 {
            img.put_pixel(x, y, Rgba([30, 30, 34, 255]));
        }
    }
    let px = wf / 30.0;
    let mut y = 0.15 * hf;
    while y < 0.85 * hf {
        for line in LINES {
            if y >= 0.85 * hf {
                break;
            }
            draw(&mut img, &f, line, px, 0.08 * wf, y);
            y += px * 1.9;
        }
    }
    img
}

/// [`sheet`] with its text on a grey box: the box's edges are stronger than the sheet's on a light desk.
pub fn boxed_sheet(w: u32, h: u32) -> RgbaImage {
    let mut img = sheet(w, h);
    for y in h / 5..h * 4 / 5 {
        for x in w / 10..w * 9 / 10 {
            let p = img.get_pixel_mut(x, y);
            for c in 0..3 {
                p[c] = (p[c] as u32 * 3 / 4) as u8;
            }
        }
    }
    img
}

/// A `w`×`h` desk.
pub fn desk(w: u32, h: u32, kind: Desk, seed: u64) -> RgbaImage {
    let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    RgbaImage::from_fn(w, h, |x, y| {
        let (xf, yf) = (x as f32, y as f32);
        // light falls off away from the top-left
        let lit = 1.0 - 0.18 * (xf / w as f32 + yf / h as f32) / 2.0;
        let base = match kind {
            Desk::Wood => {
                let g = 16.0 * (xf * 0.045 + 3.0 * (yf * 0.004).sin()).sin() + 6.0 * (xf * 0.21).sin();
                [128.0 + g, 96.0 + g * 0.8, 66.0 + g * 0.6]
            }
            Desk::Grey => [124.0, 124.0, 126.0],
            Desk::Pegboard => {
                let (dx, dy) = ((xf % 90.0) - 45.0, (yf % 90.0) - 45.0);
                let g = 8.0 * (xf * 0.09 + 2.0 * (yf * 0.003).sin()).sin();
                if dx * dx + dy * dy < 130.0 { [40.0, 32.0, 26.0] } else { [214.0 + g, 190.0 + g, 158.0 + g] }
            }
        };
        let n = noise(&mut s, 10) as f32;
        let c = base.map(|v| ((v + n) * lit).clamp(0.0, 255.0) as u8);
        Rgba([c[0], c[1], c[2], 255])
    })
}

/// Corners (clockwise from the sheet's top-left) of a `w`×`h` sheet centred on (cx, cy), turned `deg` degrees
/// clockwise, its top edge `persp` (a share of its width) shorter, as a camera tilted towards the bottom sees it.
pub fn place(cx: f32, cy: f32, w: f32, h: f32, deg: f32, persp: f32) -> Quad {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let top = hw * (1.0 - persp);
    let local = [[-top, -hh], [top, -hh], [hw, hh], [-hw, hh]];
    let (s, c) = deg.to_radians().sin_cos();
    local.map(|[x, y]| [cx + x * c - y * s, cy + x * s + y * c])
}

/// `sheet` photographed: warped so its corners land on `dst` in a `w`×`h` photo of `kind`, plus a little sensor
/// noise. Edges are blended, as a lens blurs them.
pub fn photo(sheet: &RgbaImage, dst: Quad, w: u32, h: u32, kind: Desk, seed: u64) -> RgbaImage {
    let (sw, sh) = (sheet.width() as f32, sheet.height() as f32);
    let p = Projection::from_control_points([(0.0, 0.0), (sw, 0.0), (sw, sh), (0.0, sh)], dst.map(|q| (q[0], q[1]))).unwrap();
    let mut layer = RgbaImage::new(w, h);
    warp_into(sheet, p, Interpolation::Bilinear, Border::Constant(Rgba([0, 0, 0, 0])), &mut layer);
    let mut img = desk(w, h, kind, seed);
    let mut s = seed ^ 0x5DEE_CE66;
    for (o, l) in img.pixels_mut().zip(layer.pixels()) {
        let a = l[3] as f32 / 255.0;
        let n = noise(&mut s, 3) as f32;
        for i in 0..3 {
            // the layer's colour was mixed with transparent black at the edge: take that back out
            let top = if a > 0.0 { l[i] as f32 / a } else { 0.0 };
            o[i] = (a * top + (1.0 - a) * o[i] as f32 + n).clamp(0.0, 255.0) as u8;
        }
    }
    img
}

/// A made-up ID card, 856×540.
pub fn card() -> RgbaImage {
    let f = font();
    let mut c = RgbaImage::from_pixel(856, 540, Rgba([236, 241, 247, 255]));
    draw(&mut c, &f, "주민등록증", 40.0, 50.0, 30.0);
    draw(&mut c, &f, "김하늘", 34.0, 342.0, 120.0);
    draw(&mut c, &f, "900101-1234567", 32.0, 345.0, 178.0);
    draw(&mut c, &f, "서울특별시 종로구 세종대로 12", 24.0, 342.0, 250.0);
    c
}
