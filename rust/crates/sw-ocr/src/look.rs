//! Page looks for scans, as CSS Filter Effects chains (brightness, contrast, grayscale, saturate), so the
//! result matches the preview the UI shows. Bw is not handled here: it goes through `pipeline::clean_scan`.

use image::RgbImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Orig,
    Color,
    Gray,
    Bw,
}

impl Look {
    pub fn from_code(code: u8) -> Option<Look> {
        match code {
            0 => Some(Look::Orig),
            1 => Some(Look::Color),
            2 => Some(Look::Gray),
            3 => Some(Look::Bw),
            _ => None,
        }
    }
}

fn brightness(v: f32, k: f32) -> f32 {
    (v * k).clamp(0.0, 1.0)
}

fn contrast(v: f32, k: f32) -> f32 {
    ((v - 0.5) * k + 0.5).clamp(0.0, 1.0)
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// The user's brightness/contrast stage as a lookup table.
fn user_lut(bright: i8, contrast_pct: i8) -> [u8; 256] {
    let b = 1.0 + bright.clamp(-50, 50) as f32 / 100.0;
    let c = 1.0 + contrast_pct.clamp(-50, 50) as f32 / 100.0;
    let mut lut = [0u8; 256];
    for (i, o) in lut.iter_mut().enumerate() {
        *o = to_u8(contrast(brightness(i as f32 / 255.0, b), c));
    }
    lut
}

fn saturate(rgb: [f32; 3], s: f32) -> [f32; 3] {
    let [r, g, b] = rgb;
    [
        ((0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b).clamp(0.0, 1.0),
        ((0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b).clamp(0.0, 1.0),
        ((0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b).clamp(0.0, 1.0),
    ]
}

/// Apply `look` plus the user's brightness and contrast (each -50..=50, percent) in place.
pub fn apply(img: &mut RgbImage, look: Look, bright: i8, contrast_pct: i8) {
    let user = user_lut(bright, contrast_pct);
    match look {
        Look::Bw => {}
        Look::Orig => {
            for p in img.pixels_mut() {
                for ch in p.0.iter_mut() {
                    *ch = user[*ch as usize];
                }
            }
        }
        Look::Gray => {
            // grayscale(1) -> brightness(1.05) -> contrast(1.2) is one function of the luminance.
            let mut lut = [0u8; 256];
            for (i, o) in lut.iter_mut().enumerate() {
                let v = contrast(brightness(i as f32 / 255.0, 1.05), 1.2);
                *o = user[to_u8(v) as usize];
            }
            for p in img.pixels_mut() {
                let [r, g, b] = p.0;
                let y = 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32;
                let v = lut[y.round().clamp(0.0, 255.0) as usize];
                p.0 = [v, v, v];
            }
        }
        Look::Color => {
            let mut pre = [0f32; 256];
            for (i, o) in pre.iter_mut().enumerate() {
                *o = contrast(brightness(i as f32 / 255.0, 1.08), 1.35);
            }
            for p in img.pixels_mut() {
                let rgb = saturate(
                    [pre[p.0[0] as usize], pre[p.0[1] as usize], pre[p.0[2] as usize]],
                    1.15,
                );
                for k in 0..3 {
                    p.0[k] = user[to_u8(rgb[k]) as usize];
                }
            }
        }
    }
}
