mod common;
use common::paper::{desk, photo, place, sheet, Desk};
use image::RgbaImage;
use sw_ocr::live::{look, Frame};

struct Planes {
    y: Vec<u8>,
    uv: Vec<u8>,
    stride: usize,
}

/// `img` as a camera hands it over: 4:2:0, interleaved chroma, rows padded to a stride.
fn yuv(img: &RgbaImage) -> Planes {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let stride = w + 32;
    let (mut y, mut uv) = (vec![0u8; stride * h], vec![128u8; stride * h / 2]);
    for (px, py, p) in img.enumerate_pixels() {
        let (px, py) = (px as usize, py as usize);
        let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
        y[py * stride + px] = (0.299 * r + 0.587 * g + 0.114 * b) as u8;
        if px % 2 == 0 && py % 2 == 0 {
            let c = py / 2 * stride + px;
            uv[c] = (128.0 - 0.169 * r - 0.331 * g + 0.5 * b) as u8;
            uv[c + 1] = (128.0 + 0.5 * r - 0.419 * g - 0.081 * b) as u8;
        }
    }
    Planes { y, uv, stride }
}

fn frame<'a>(p: &'a Planes, w: usize, h: usize, turns: u8) -> Frame<'a> {
    Frame { y: &p.y, u: &p.uv, v: &p.uv[1..], w, h, y_stride: p.stride, uv_stride: p.stride, uv_step: 2, turns }
}

#[test]
fn finds_the_sheet_however_the_sensor_is_turned() {
    let (w, h) = (720u32, 960u32);
    let dst = place(365.0, 485.0, 480.0, 678.0, 7.0, 0.08);
    let upright = photo(&sheet(840, 1188), dst, w, h, Desk::Wood, 1);
    // what a sensor would store so that `turns` clockwise makes it upright
    for turns in 0..4u8 {
        let stored = match turns {
            0 => upright.clone(),
            1 => image::imageops::rotate270(&upright),
            2 => image::imageops::rotate180(&upright),
            _ => image::imageops::rotate90(&upright),
        };
        let p = yuv(&stored);
        let seen = look(&frame(&p, stored.width() as usize, stored.height() as usize, turns)).expect("a frame");
        let q = seen.quad.unwrap_or_else(|| panic!("no sheet at {turns} turns"));
        for (a, b) in q.iter().zip(&dst) {
            assert!((a[0] - b[0] / w as f32).abs() < 0.03 && (a[1] - b[1] / h as f32).abs() < 0.03, "{turns}: {q:?}");
        }
    }
}

#[test]
fn says_how_bright_an_empty_desk_is_and_sees_no_sheet() {
    let p = yuv(&desk(960, 720, Desk::Wood, 5));
    let seen = look(&frame(&p, 960, 720, 1)).unwrap();
    assert!(seen.quad.is_none() && seen.light > 0.1, "{}", seen.light);
    let dark = yuv(&RgbaImage::from_pixel(960, 720, image::Rgba([4, 4, 4, 255])));
    assert!(look(&frame(&dark, 960, 720, 0)).unwrap().light < 0.05);
}

#[test]
fn planes_shorter_than_the_sizes_say_are_refused() {
    let p = yuv(&desk(640, 480, Desk::Wood, 5));
    assert!(look(&Frame { y: &p.y[..1000], ..frame(&p, 640, 480, 0) }).is_none());
    assert!(look(&Frame { v: &p.uv[..1000], ..frame(&p, 640, 480, 0) }).is_none());
    assert!(look(&Frame { uv_stride: usize::MAX, ..frame(&p, 640, 480, 0) }).is_none());
}
