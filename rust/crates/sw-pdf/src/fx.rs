//! The picture effects of a placed item, ported from `processed()` and `halfPng()` in `web/pdf-editor.html`:
//! white-background removal (a luminance soft key: paper becomes transparent, ink stays) and ink recolouring, and
//! the left or right half of a stamp for a seal across pages.
use crate::model::{Fx, GanSide};
use image::RgbaImage;

/// Luminance below `LO` stays opaque, above `HI` becomes transparent, linear in between.
pub const LO: f64 = 140.0;
pub const HI: f64 = 232.0;

/// `Uint8ClampedArray` assignment: clamp to 0..=255, round half to even.
fn clamp_u8(v: f64) -> u8 {
    if !(v > 0.0) {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round_ties_even() as u8
    }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

/// Parses `#rrggbb` (the INKS keys).
pub fn parse_hex(c: &str) -> Option<[u8; 3]> {
    let s = c.strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

/// Applies the item's fx in place, pixel for pixel as the page does on its canvas.
pub fn apply(img: &mut RgbaImage, fx: &Fx) {
    if !fx.remove_bg && fx.ink.is_none() {
        return;
    }
    let ink = fx.ink.as_deref().and_then(parse_hex);
    // JS: parseInt("#zzz".slice(1), 16) is NaN → 0 0 0 (black); keep that for an unparsable ink
    let ink_rgb = if fx.ink.is_some() { Some(ink.unwrap_or([0, 0, 0])) } else { None };
    for p in img.pixels_mut() {
        let [r, g, b, a0] = p.0;
        let lum = 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64;
        let mut a = a0 as f64;
        if fx.remove_bg {
            a *= clamp((HI - lum) / (HI - LO), 0.0, 1.0);
        }
        if let Some([ir, ig, ib]) = ink_rgb {
            if a > 0.0 {
                if !fx.remove_bg {
                    a *= clamp(1.15 - lum / 255.0, 0.35, 1.0);
                }
                p.0[0] = ir;
                p.0[1] = ig;
                p.0[2] = ib;
            }
        }
        p.0[3] = clamp_u8(a);
        if p.0[3] == 0 {
            // the canvas keeps premultiplied pixels: a fully transparent pixel has no colour left
            p.0[0] = 0;
            p.0[1] = 0;
            p.0[2] = 0;
        }
    }
}

/// `halfPng`: the left or right half of the (processed) picture, `round(w / 2)` pixels wide (at least 1).
pub fn half(img: &RgbaImage, side: GanSide) -> RgbaImage {
    let (w, h) = img.dimensions();
    let hw = ((w as f64 / 2.0).round() as u32).max(1).min(w.max(1));
    let x0 = match side {
        GanSide::L => 0,
        GanSide::R => w - hw,
    };
    image::imageops::crop_imm(img, x0, 0, hw, h).to_image()
}

/// Can the ink colour be changed (the page's `canInk`): a picture with transparency, a removed background, or
/// anything that isn't a plain image (drawn signatures, stamps).
pub fn can_ink(has_alpha: bool, fx: &Fx, asset_kind: &str) -> bool {
    has_alpha || fx.remove_bg || asset_kind != "image"
}

/// The Library's `hasAlpha` / `autoRemoveBg` analysis of a new picture (`makeAssetFromSource`): more than 1 % of
/// sampled pixels not opaque → has alpha; otherwise a light border (over 80 % of border samples above 200 in
/// every channel) → background removal starts switched on.
pub fn analyse(img: &RgbaImage) -> (bool, bool) {
    let (w, h) = img.dimensions();
    let step = ((((w as f64) * (h as f64)) / 40000.0).sqrt().floor() as u32).max(1);
    let (mut transparent, mut samples, mut light, mut border) = (0u64, 0u64, 0u64, 0u64);
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            let p = img.get_pixel(x, y).0;
            samples += 1;
            if p[3] < 250 {
                transparent += 1;
            }
            let (xf, yf, wf, hf) = (x as f64, y as f64, w as f64, h as f64);
            if xf < wf * 0.06 || xf > wf * 0.94 || yf < hf * 0.06 || yf > hf * 0.94 {
                border += 1;
                if p[0] > 200 && p[1] > 200 && p[2] > 200 {
                    light += 1;
                }
            }
            x += step;
        }
        y += step;
    }
    let has_alpha = samples > 0 && transparent as f64 / samples as f64 > 0.01;
    let auto = !has_alpha && border > 0 && light as f64 / border as f64 > 0.8;
    (has_alpha, auto)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn remove_bg_soft_key() {
        let mut img = RgbaImage::from_fn(4, 1, |x, _| match x {
            0 => Rgba([255, 255, 255, 255]), // paper → gone
            1 => Rgba([20, 20, 20, 255]),    // ink → stays
            2 => Rgba([186, 186, 186, 255]), // halfway: L = 186 → (232-186)/92 = 0.5
            _ => Rgba([140, 140, 140, 255]), // L = LO → opaque
        });
        apply(&mut img, &Fx { remove_bg: true, ink: None });
        assert_eq!(img.get_pixel(0, 0).0[3], 0);
        assert_eq!(img.get_pixel(1, 0).0[3], 255);
        assert_eq!(img.get_pixel(2, 0).0[3], 128); // 127.5 → round half to even → 128
        assert_eq!(img.get_pixel(3, 0).0[3], 255);
        assert_eq!(img.get_pixel(1, 0).0[..3], [20, 20, 20]);
    }

    #[test]
    fn ink_recolours_and_keys_without_remove_bg() {
        let mut img = RgbaImage::from_fn(3, 1, |x, _| match x {
            0 => Rgba([0, 0, 0, 255]),
            1 => Rgba([255, 255, 255, 255]),
            _ => Rgba([0, 0, 0, 0]),
        });
        apply(&mut img, &Fx { remove_bg: false, ink: Some("#1d3fb8".into()) });
        assert_eq!(img.get_pixel(0, 0).0, [0x1d, 0x3f, 0xb8, 255]); // 1.15 - 0 → clamp 1
        // white: 1.15 - 1 = 0.15 → clamp 0.35 → 89.25 → 89
        assert_eq!(img.get_pixel(1, 0).0, [0x1d, 0x3f, 0xb8, 89]);
        // transparent stays transparent (a == 0), with no colour
        assert_eq!(img.get_pixel(2, 0).0, [0, 0, 0, 0]);
    }

    #[test]
    fn halves() {
        let img = RgbaImage::from_fn(5, 2, |x, _| Rgba([x as u8, 0, 0, 255]));
        let l = half(&img, GanSide::L);
        let r = half(&img, GanSide::R);
        assert_eq!(l.dimensions(), (3, 2)); // round(2.5) = 3 (JS Math.round)
        assert_eq!(r.dimensions(), (3, 2));
        assert_eq!(l.get_pixel(0, 0).0[0], 0);
        assert_eq!(r.get_pixel(0, 0).0[0], 2);
    }

    #[test]
    fn analysis() {
        let white_border = RgbaImage::from_fn(100, 100, |x, y| {
            if (30..70).contains(&x) && (30..70).contains(&y) { Rgba([0, 0, 0, 255]) } else { Rgba([255, 255, 255, 255]) }
        });
        assert_eq!(analyse(&white_border), (false, true));
        let clear = RgbaImage::from_pixel(50, 50, Rgba([0, 0, 0, 0]));
        assert_eq!(analyse(&clear), (true, false));
    }
}
