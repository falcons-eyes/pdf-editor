//! Ink added on paper: pen (signatures, notes) and stamps (filled in by plan task 7).

use image::RgbaImage;
use sw_ocr::Quad;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum InkKind {
    Stamp,
    Pen,
}

#[derive(Clone, Debug)]
pub struct Ink {
    pub kind: InkKind,
    /// x0, y0, x1, y1 in the original page's points.
    pub box_orig: [f32; 4],
    pub box_seen: Quad,
    /// The ink cut out of the photo, white made transparent.
    pub crop: RgbaImage,
}

use image::{GrayImage, Luma, Rgba};
use imageproc::geometric_transformations::Projection;

/// Pages are compared at this resolution.
pub const INK_DPI: f32 = 100.0;

/// Grey scaled so the paper (the 90th percentile) is white: evens out dim or warm lighting in a photo.
fn paper_white(img: &RgbaImage) -> GrayImage {
    let g = image::imageops::grayscale(img);
    let mut hist = [0usize; 256];
    for p in g.pixels() {
        hist[p[0] as usize] += 1;
    }
    let n = g.pixels().len().max(1);
    let mut acc = 0;
    let mut paper = 255.0;
    for (v, c) in hist.iter().enumerate() {
        acc += c;
        if acc as f32 >= 0.9 * n as f32 {
            paper = (v as f32).max(64.0);
            break;
        }
    }
    GrayImage::from_fn(g.width(), g.height(), |x, y| Luma([((g.get_pixel(x, y)[0] as f32) * 255.0 / paper).min(255.0) as u8]))
}

fn is_red(p: &Rgba<u8>) -> bool {
    let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    mx > 0.0 && (mx - mn) / mx >= 0.35 && r > 1.4 * g && r > 1.4 * b
}

/// Ink in `warped` (the photo flattened onto the original page at `scale` px per point) that the original
/// render does not explain. `to_photo` maps original points back to photo pixels.
pub fn find_ink(original_render: &RgbaImage, warped: &RgbaImage, scale: f32, to_photo: &Projection) -> Vec<Ink> {
    find_ink_all(original_render, warped, scale, to_photo).0
}

/// [`find_ink`] plus the places (original points) where sizeable ink lies over printed text: a strike-through
/// or a number written over the print. Those are not cut out as ink; the line under them needs a look.
pub fn find_ink_all(original_render: &RgbaImage, warped: &RgbaImage, scale: f32, to_photo: &Projection) -> (Vec<Ink>, Vec<[f32; 4]>) {
    let (w, h) = original_render.dimensions();
    let (o, t) = (image::imageops::grayscale(original_render), paper_white(warped));
    let printed = GrayImage::from_fn(w, h, |x, y| Luma([u8::from(o.get_pixel(x, y)[0] < 200) * 255]));
    // residue of slightly misaligned or blurred print hugs the text; real ink mostly sits away from it
    let near_print = imageproc::morphology::dilate(&printed, imageproc::distance_transform::Norm::LInf, 12);
    let printed = imageproc::morphology::dilate(&printed, imageproc::distance_transform::Norm::LInf, 5);
    // the page's outer 2% is left out: the desk shows there when the photo and the page do not line up exactly
    let edge = (w.min(h) as f32 * 0.02) as u32;
    let added = GrayImage::from_fn(w, h, |x, y| {
        if x < edge || y < edge || x + edge >= w || y + edge >= h {
            return Luma([0]);
        }
        let (ov, tv) = (o.get_pixel(x, y)[0] as i32, t.get_pixel(x, y)[0] as i32);
        Luma([u8::from(printed.get_pixel(x, y)[0] == 0 && tv < 170 && ov - tv > 60) * 255])
    });
    let labels = imageproc::region_labelling::connected_components(&added, imageproc::region_labelling::Connectivity::Eight, Luma([0u8]));
    let mut boxes: Vec<([u32; 4], usize)> = Vec::new(); // x0 y0 x1 y1, pixel count
    let mut by_label: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for (x, y, l) in labels.enumerate_pixels() {
        if l[0] == 0 {
            continue;
        }
        let i = *by_label.entry(l[0]).or_insert_with(|| {
            boxes.push(([x, y, x, y], 0));
            boxes.len() - 1
        });
        let b = &mut boxes[i];
        b.0 = [b.0[0].min(x), b.0[1].min(y), b.0[2].max(x), b.0[3].max(y)];
        b.1 += 1;
    }
    // strokes of one signature or stamp: merge boxes closer than 15 px
    let mut merged: Vec<([u32; 4], usize)> = Vec::new();
    for b in boxes {
        merged.push(b);
        loop {
            let mut joined = false;
            'outer: for i in 0..merged.len() {
                for j in i + 1..merged.len() {
                    let (a, c) = (merged[i].0, merged[j].0);
                    if a[0] <= c[2] + 15 && c[0] <= a[2] + 15 && a[1] <= c[3] + 15 && c[1] <= a[3] + 15 {
                        let n = merged[j].1;
                        merged[i].0 = [a[0].min(c[0]), a[1].min(c[1]), a[2].max(c[2]), a[3].max(c[3])];
                        merged[i].1 += n;
                        merged.remove(j);
                        joined = true;
                        break 'outer;
                    }
                }
            }
            if !joined {
                break;
            }
        }
    }
    let mut out = Vec::new();
    let mut over_print = Vec::new();
    for (b, n) in merged {
        // too small, or touching the outer band: desk showing past a page edge that did not line up exactly
        if n < 400 || b[0] <= edge + 2 || b[1] <= edge + 2 || b[2] + edge + 3 >= w || b[3] + edge + 3 >= h {
            continue;
        }
        let hugging = (b[1]..=b[3]).flat_map(|y| (b[0]..=b[2]).map(move |x| (x, y))).filter(|&(x, y)| added.get_pixel(x, y)[0] > 0 && near_print.get_pixel(x, y)[0] > 0).count();
        if hugging * 10 > n * 6 {
            // small residue around glyphs is alignment or blur; a long solid stroke over print is real ink
            if n >= 500 && (b[2] - b[0]) as f32 >= 40.0 * scale / (100.0 / 72.0) {
                over_print.push([b[0] as f32 / scale, b[1] as f32 / scale, (b[2] + 1) as f32 / scale, (b[3] + 1) as f32 / scale]);
            }
            continue;
        }
        let (bw, bh) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
        let mut red = 0;
        let mut crop = RgbaImage::new(bw, bh);
        for y in 0..bh {
            for x in 0..bw {
                let (sx, sy) = (b[0] + x, b[1] + y);
                let p = *warped.get_pixel(sx, sy);
                if added.get_pixel(sx, sy)[0] > 0 {
                    red += usize::from(is_red(&p));
                    crop.put_pixel(x, y, Rgba([p[0], p[1], p[2], 255]));
                }
            }
        }
        let kind = if red * 2 > n { InkKind::Stamp } else { InkKind::Pen };
        let box_orig = [b[0] as f32 / scale, b[1] as f32 / scale, (b[2] + 1) as f32 / scale, (b[3] + 1) as f32 / scale];
        let box_seen = [[box_orig[0], box_orig[1]], [box_orig[2], box_orig[1]], [box_orig[2], box_orig[3]], [box_orig[0], box_orig[3]]].map(|p| {
            let (x, y) = *to_photo * (p[0], p[1]);
            [x, y]
        });
        out.push(Ink { kind, box_orig, box_seen, crop });
    }
    (out, over_print)
}

/// Line boxes (original points) with a stroke through them: some row inside the line's band holds one
/// unbroken dark run at least 35% of the line's width and three line-heights long in the photo, while no
/// row of the original holds a run half that long (so underlines and rules in the original don't count).
/// Ink lying on print cannot be told apart by brightness alone; a strike-through can.
pub fn struck_lines(pdf: &[u8], page: usize, photo: &RgbaImage, to_orig: &Projection, line_boxes: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let s = INK_DPI / 72.0;
    let Ok(render) = sw_render::render_page(pdf, page, s) else { return vec![] };
    let (w, h) = render.dimensions();
    let mut warped = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));
    let p = to_orig.and_then(Projection::scale(s, s));
    imageproc::geometric_transformations::warp_into(photo, p, imageproc::geometric_transformations::Interpolation::Bilinear, imageproc::geometric_transformations::Border::Constant(Rgba([255, 255, 255, 255])), &mut warped);
    let (o, t) = (image::imageops::grayscale(&render), paper_white(&warped));
    let run = |img: &GrayImage, y: u32, x0: u32, x1: u32| {
        let (mut best, mut cur) = (0u32, 0u32);
        for x in x0..=x1 {
            cur = if img.get_pixel(x, y)[0] < 140 { cur + 1 } else { 0 };
            best = best.max(cur);
        }
        best
    };
    let mut out = Vec::new();
    for b in line_boxes {
        let (x0, x1) = ((b[0] * s) as u32, ((b[2] * s) as u32).min(w.saturating_sub(1)));
        let (y0, y1) = (((b[1] - 2.0) * s).max(0.0) as u32, (((b[3] + 2.0) * s) as u32).min(h.saturating_sub(1)));
        if x1 <= x0 + 10 || y1 <= y0 {
            continue;
        }
        let need = (0.35 * (x1 - x0) as f32).max(3.0 * (b[3] - b[1]) * s) as u32;
        let seen = (y0..=y1).map(|y| run(&t, y, x0, x1)).max().unwrap_or(0);
        let orig = (y0..=y1).map(|y| run(&o, y, x0, x1)).max().unwrap_or(0);
        if seen >= need && orig * 2 < need {
            out.push(*b);
        }
    }
    out
}
