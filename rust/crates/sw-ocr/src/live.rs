//! Finding the paper in a camera's preview frames, as they come (YUV 4:2:0, as Android's ImageReader hands them over).

use crate::{paper, Quad};
use image::{Rgba, RgbaImage};

/// A preview frame: three planes, the chroma ones half as wide and high. `turns` quarter turns clockwise make it upright.
pub struct Frame<'a> {
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub w: usize,
    pub h: usize,
    pub y_stride: usize,
    pub uv_stride: usize,
    /// bytes from one chroma sample to the next (1 planar, 2 interleaved)
    pub uv_step: usize,
    pub turns: u8,
}

pub struct Seen {
    /// the paper's corners in shares (0..1) of the upright frame, clockwise from the top-left
    pub quad: Option<Quad>,
    /// the frame's mean brightness, 0..1
    pub light: f32,
}

/// The network sees 256 × 256; a copy around this long side keeps what it needs.
const SIDE: usize = 384;

/// The upright, small RGB copy and its mean brightness; `None` if the planes are shorter than the sizes say.
fn small(f: &Frame) -> Option<(RgbaImage, f32)> {
    let (w, h) = (f.w, f.h);
    if w < 16 || h < 16 || f.uv_step == 0 || f.y_stride < w {
        return None;
    }
    let (cw, ch) = (w / 2, h / 2);
    let uv_need = (ch - 1).checked_mul(f.uv_stride)?.checked_add((cw - 1).checked_mul(f.uv_step)?)?;
    if f.y.len() < (h - 1).checked_mul(f.y_stride)?.checked_add(w)? || f.u.len() <= uv_need || f.v.len() <= uv_need {
        return None;
    }
    let step = w.max(h).div_ceil(SIDE).max(1);
    let (sw, sh) = (w / step, h / step);
    let turns = f.turns % 4;
    let (ow, oh) = if turns % 2 == 0 { (sw, sh) } else { (sh, sw) };
    let mut out = RgbaImage::new(ow as u32, oh as u32);
    let mut sum = 0u64;
    for sy in 0..sh {
        for sx in 0..sw {
            // the brightness averaged over the block (no shimmer on fine print), the colour from its middle
            let mut l = 0u32;
            for y in sy * step..(sy + 1) * step {
                let row = y * f.y_stride;
                l += f.y[row + sx * step..row + (sx + 1) * step].iter().map(|&b| b as u32).sum::<u32>();
            }
            let l = l as f32 / (step * step) as f32;
            sum += l as u64;
            let (cx, cy) = (((sx * step + step / 2) / 2).min(cw - 1), ((sy * step + step / 2) / 2).min(ch - 1));
            let c = cy * f.uv_stride + cx * f.uv_step;
            let (u, v) = (f.u[c] as f32 - 128.0, f.v[c] as f32 - 128.0);
            let px = Rgba([(l + 1.402 * v) as u8, (l - 0.344 * u - 0.714 * v) as u8, (l + 1.772 * u) as u8, 255]);
            let (x, y) = match turns {
                0 => (sx, sy),
                1 => (sh - 1 - sy, sx),
                2 => (sw - 1 - sx, sh - 1 - sy),
                _ => (sy, sw - 1 - sx),
            };
            out.put_pixel(x as u32, y as u32, px);
        }
    }
    Some((out, sum as f32 / (sw * sh) as f32 / 255.0))
}

/// The paper in one preview frame; `None` if the frame's planes don't fit its sizes.
pub fn look(f: &Frame) -> Option<Seen> {
    let (img, light) = small(f)?;
    let (w, h) = (img.width() as f32, img.height() as f32);
    Some(Seen { quad: paper::find(&img).map(|q| q.map(|p| [p[0] / w, p[1] / h])), light })
}
