//! JPEG encoding of page pictures, shared by sw-pdf and sw-render (sw-render includes this file by path, so keep
//! it free of crate-local imports).
//!
//! `jpeg-encoder` (pure Rust) with 4:2:0 chroma subsampling, as Chrome's `canvas.toBlob("image/jpeg", q)` in the
//! current app writes it, and libjpeg's quality scaling of the standard tables. A large picture is cut into bands
//! of whole MCU rows that are encoded side by side and joined with restart markers (`DRI` + `RSTn`): every band
//! starts at an MCU row boundary, so the decoded pixels are exactly those of a one-pass encode.

use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

/// Pictures smaller than this (pixels) are encoded in one pass.
const BANDS_MIN_PX: usize = 1 << 20;
/// MCU size with 4:2:0 subsampling.
const MCU: usize = 16;

fn one_pass(data: &[u8], w: u16, h: u16, ct: ColorType, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(data.len() / 16 + 1024);
    let mut enc = Encoder::new(&mut out, quality.clamp(1, 100));
    enc.set_sampling_factor(SamplingFactor::R_4_2_0);
    enc.encode(data, w, h, ct).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Encodes 8-bit RGB or RGBA (alpha ignored) pixels, `w` x `h`, rows packed. `threads` > 1 encodes a large
/// picture in bands on that many threads.
pub fn encode(data: &[u8], w: u16, h: u16, ct: ColorType, quality: u8, threads: usize) -> Result<Vec<u8>, String> {
    let bpp = match ct {
        ColorType::Rgb => 3,
        ColorType::Rgba => 4,
        _ => return one_pass(data, w, h, ct, quality),
    };
    let (wu, hu) = (w as usize, h as usize);
    let mcu_rows = hu.div_ceil(MCU);
    let per_row = wu.div_ceil(MCU);
    let threads = threads.min(mcu_rows);
    if threads <= 1 || wu * hu < BANDS_MIN_PX || data.len() < wu * hu * bpp {
        return one_pass(data, w, h, ct, quality);
    }
    let band_rows = mcu_rows.div_ceil(threads); // MCU rows per band
    let interval = band_rows * per_row;
    if interval > u16::MAX as usize {
        return one_pass(data, w, h, ct, quality);
    }
    let bands = mcu_rows.div_ceil(band_rows);
    let row_bytes = wu * bpp;
    let parts: Vec<Result<Vec<u8>, String>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..bands)
            .map(|k| {
                let y0 = k * band_rows * MCU;
                let y1 = ((k + 1) * band_rows * MCU).min(hu);
                let slice = &data[y0 * row_bytes..y1 * row_bytes];
                s.spawn(move || one_pass(slice, w, (y1 - y0) as u16, ct, quality))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("JPEG encoder panicked".into()))).collect()
    });
    let parts = parts.into_iter().collect::<Result<Vec<_>, _>>()?;
    let mut out = Vec::with_capacity(parts.iter().map(Vec::len).sum::<usize>() + 64);
    for (k, p) in parts.iter().enumerate() {
        let l = layout(p).ok_or("unexpected JPEG layout")?;
        if k == 0 {
            out.extend_from_slice(&p[..l.sos]);
            out[l.sof_height..l.sof_height + 2].copy_from_slice(&h.to_be_bytes());
            out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
            out.extend_from_slice(&(interval as u16).to_be_bytes());
            out.extend_from_slice(&p[l.sos..l.data]);
        } else {
            out.extend_from_slice(&[0xFF, 0xD0 + ((k - 1) % 8) as u8]);
        }
        out.extend_from_slice(&p[l.data..p.len() - 2]);
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}

struct Layout {
    /// offset of the frame height in the SOF segment
    sof_height: usize,
    /// start of the SOS marker
    sos: usize,
    /// first byte of entropy-coded data
    data: usize,
}

/// Where the frame height, the scan header and the scan data are in a baseline JPEG ending with EOI.
fn layout(j: &[u8]) -> Option<Layout> {
    if j.len() < 4 || j[..2] != [0xFF, 0xD8] || j[j.len() - 2..] != [0xFF, 0xD9] {
        return None;
    }
    let mut pos = 2;
    let mut sof_height = None;
    while pos + 4 <= j.len() {
        if j[pos] != 0xFF {
            return None;
        }
        let m = j[pos + 1];
        let len = u16::from_be_bytes([j[pos + 2], j[pos + 3]]) as usize;
        if m == 0xC0 {
            sof_height = Some(pos + 5);
        }
        if m == 0xDA {
            return Some(Layout { sof_height: sof_height?, sos: pos, data: pos + 2 + len });
        }
        pos += 2 + len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bands_decode_to_the_same_pixels_as_one_pass() {
        // a busy picture whose height is not a multiple of the MCU, so the last band is partial
        let (w, h) = (1203u16, 1001u16);
        let mut px = Vec::with_capacity(w as usize * h as usize * 4);
        for y in 0..h as u32 {
            for x in 0..w as u32 {
                px.extend_from_slice(&[(x * 7 + y) as u8, (x ^ y) as u8, (y * 3) as u8, 255]);
            }
        }
        let one = one_pass(&px, w, h, ColorType::Rgba, 90).unwrap();
        for threads in [2, 3, 8] {
            let banded = encode(&px, w, h, ColorType::Rgba, 90, threads).unwrap();
            assert_ne!(banded, one, "{threads} threads: expected restart markers");
            let a = image::load_from_memory(&one).unwrap().to_rgb8();
            let b = image::load_from_memory(&banded).unwrap().to_rgb8();
            assert_eq!(a.dimensions(), b.dimensions());
            assert!(a.as_raw() == b.as_raw(), "{threads} threads: pixels differ");
        }
        // small pictures: one pass
        assert_eq!(encode(&px[..64 * 64 * 4], 64, 64, ColorType::Rgba, 90, 8).unwrap(), one_pass(&px[..64 * 64 * 4], 64, 64, ColorType::Rgba, 90).unwrap());
    }
}
