//! Finding a card or document in a photo and warping it flat, with classical image processing only:
//! edges, outer contours, polygon fitting, and the expected aspect ratio to pick the right quadrilateral.

use crate::types::order;
use crate::Quad;
use image::{imageops, GrayImage, ImageBuffer, Pixel, RgbaImage};
use imageproc::contours::{find_contours, BorderType};
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};
use imageproc::geometry::{approximate_polygon_dp, contour_area};
use imageproc::point::Point;

/// ID cards and driver's licenses: 85.6 × 54 mm.
pub const CARD_ASPECT: f32 = 85.6 / 54.0;
/// Work on a copy whose long side is this many pixels ([`work_size`]).
pub const WORK: u32 = 800;
/// A document must cover at least this share of the photo.
const MIN_AREA: f32 = 0.10;
/// Paper ([`find_paper`]) must cover at least this share of the photo.
const MIN_PAPER: f32 = 0.20;

pub struct Rectified {
    pub image: RgbaImage,
    /// Flat pixels → source pixels.
    pub to_source: Projection,
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn convex(q: &Quad) -> bool {
    let mut sign = 0.0f32;
    for i in 0..4 {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        let z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if z == 0.0 || (sign != 0.0 && z.signum() != sign) {
            return false;
        }
        sign = z.signum();
    }
    true
}

/// The copy the outline search works on, for a `w` × `h` photo: the scale (work pixels per photo pixel) and its size,
/// the long side [`WORK`] pixels. A caller with a photo too large to hold twice makes this copy itself (from pixels not
/// yet turned upright, say) and calls [`find_paper_in_work`].
pub fn work_size(w: u32, h: u32) -> (f32, u32, u32) {
    let k = WORK as f32 / w.max(h).max(1) as f32;
    (k, ((w as f32 * k) as u32).max(1), ((h as f32 * k) as u32).max(1))
}

/// `img` at its [`work_size`], and the scale.
fn work_copy(img: &RgbaImage) -> (f32, RgbaImage) {
    let (k, sw, sh) = work_size(img.width(), img.height());
    (k, imageops::resize(img, sw, sh, imageops::FilterType::Triangle))
}

/// Convex four-cornered outlines covering at least `min_share` of `work` (a photo at its [`work_size`]), in the order
/// found, each with its contour's area; all in work pixels. Also the work image's area. `sigma` is the blur before
/// edges, `lo`/`hi` the Canny thresholds.
fn outlines(work: &RgbaImage, min_share: f32, sigma: f32, lo: f32, hi: f32) -> (f64, Vec<(f64, Quad)>) {
    let (sw, sh) = work.dimensions();
    let gray: GrayImage = imageops::grayscale(work);
    let gray = imageproc::filter::gaussian_blur_f32(&gray, sigma);
    let edges = imageproc::edges::canny(&gray, lo, hi);
    let edges = imageproc::morphology::dilate(&edges, imageproc::distance_transform::Norm::LInf, 1);
    let total = (sw * sh) as f64;
    let min_area = min_share as f64 * total;
    let mut found = Vec::new();
    for c in find_contours::<i32>(&edges) {
        if c.border_type != BorderType::Outer || c.points.len() < 4 {
            continue;
        }
        let area = contour_area(&c.points).abs();
        if area < min_area {
            continue;
        }
        let perim: f64 = c.points.windows(2).map(|p| (((p[0].x - p[1].x).pow(2) + (p[0].y - p[1].y).pow(2)) as f64).sqrt()).sum();
        let poly: Vec<Point<i32>> = approximate_polygon_dp(&c.points, 0.02 * perim, true);
        if poly.len() != 4 {
            continue;
        }
        let q = order([0, 1, 2, 3].map(|i| [poly[i].x as f32, poly[i].y as f32]));
        let q = refine(&q, &c.points).unwrap_or(q);
        if convex(&q) {
            found.push((area, q));
        }
    }
    (total, found)
}

/// The quadrilateral (source pixels, clockwise from top-left) whose sides best match `aspect` (long / short),
/// among convex four-cornered outlines covering at least 10% of the photo; `None` if there is none.
pub fn find_document(img: &RgbaImage, aspect: f32) -> Option<Quad> {
    let (k, work) = work_copy(img);
    let (_, found) = outlines(&work, MIN_AREA, 1.5, 20.0, 60.0);
    let mut best: Option<(f32, f64, Quad)> = None;
    for (area, q) in found {
        let long = (dist(q[0], q[1]) + dist(q[3], q[2])) / 2.0;
        let short = (dist(q[0], q[3]) + dist(q[1], q[2])) / 2.0;
        let r = long.max(short) / long.min(short).max(1.0);
        let err = (r - aspect).abs() / aspect;
        if best.as_ref().is_none_or(|b| err < b.0 - 0.02 || (err < b.0 + 0.02 && area > b.1)) {
            best = Some((err, area, q));
        }
    }
    let (err, _, q) = best?;
    if err > 0.25 {
        return None;
    }
    Some(q.map(|p| [p[0] / k, p[1] / k]))
}

/// The area inside `q` (shoelace).
fn quad_area(q: &Quad) -> f32 {
    (0..4).map(|i| q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1]).sum::<f32>().abs() / 2.0
}

/// The paper in a photo: the largest convex four-cornered outline covering at least 20% of it, any aspect ratio
/// (a page, a receipt, a card), corners clockwise from top-left in source pixels; `None` if there is none.
/// A second, blurrier look with higher thresholds runs when the first finds nothing (a busy desk breaks the
/// sheet's outline into pieces).
pub fn find_paper(img: &RgbaImage) -> Option<Quad> {
    if img.width() == 0 || img.height() == 0 {
        return None;
    }
    let (k, work) = work_copy(img);
    find_paper_in_work(&work).map(|q| q.map(|p| [p[0] / k, p[1] / k]))
}

/// [`find_paper`] on a copy already at the photo's [`work_size`]; the corners in that copy's pixels (divide by the
/// scale for the photo's).
pub fn find_paper_in_work(work: &RgbaImage) -> Option<Quad> {
    if work.width() == 0 || work.height() == 0 {
        return None;
    }
    for (sigma, lo, hi) in [(1.5, 20.0, 60.0), (3.0, 30.0, 90.0)] {
        let (total, found) = outlines(work, MIN_PAPER, sigma, lo, hi);
        let best = found.into_iter().map(|(_, q)| q).filter(|q| quad_area(q) as f64 >= MIN_PAPER as f64 * total).max_by(|a, b| quad_area(a).total_cmp(&quad_area(b)));
        if best.is_some() {
            return best;
        }
    }
    None
}

/// Distance from `p` to the segment `a`-`b`.
fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    dist(p, [a[0] + t * dx, a[1] + t * dy])
}

/// Sharper corners: fit a line (principal axis) to the contour points nearest each side of `q`, away from the
/// corners, and intersect neighbouring lines. Polygon simplification alone rounds corners off.
fn refine(q: &Quad, pts: &[Point<i32>]) -> Option<Quad> {
    let mut sides: [Vec<[f32; 2]>; 4] = Default::default();
    for p in pts {
        let p = [p.x as f32, p.y as f32];
        let (i, d) = (0..4).map(|i| (i, seg_dist(p, q[i], q[(i + 1) % 4]))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let len = dist(q[i], q[(i + 1) % 4]);
        // keep the middle 80% of each side
        if d < 6.0 && dist(p, q[i]) > 0.1 * len && dist(p, q[(i + 1) % 4]) > 0.1 * len {
            sides[i].push(p);
        }
    }
    let mut lines = [([0f32; 2], [0f32; 2]); 4];
    for (i, s) in sides.iter().enumerate() {
        if s.len() < 5 {
            return None;
        }
        let n = s.len() as f32;
        let m = [s.iter().map(|p| p[0]).sum::<f32>() / n, s.iter().map(|p| p[1]).sum::<f32>() / n];
        let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
        for p in s {
            let (x, y) = (p[0] - m[0], p[1] - m[1]);
            sxx += x * x;
            sxy += x * y;
            syy += y * y;
        }
        let a = 0.5 * (2.0 * sxy).atan2(sxx - syy);
        lines[i] = (m, [a.cos(), a.sin()]);
    }
    let meet = |(p, u): ([f32; 2], [f32; 2]), (r, v): ([f32; 2], [f32; 2])| {
        let den = u[0] * v[1] - u[1] * v[0];
        if den.abs() < 1e-4 {
            return None;
        }
        let t = ((r[0] - p[0]) * v[1] - (r[1] - p[1]) * v[0]) / den;
        Some([p[0] + t * u[0], p[1] + t * u[1]])
    };
    // corner i is where side i-1 (ending at it) meets side i (starting at it)
    let mut out = *q;
    for i in 0..4 {
        out[i] = meet(lines[(i + 3) % 4], lines[i])?;
        if dist(out[i], q[i]) > 0.1 * dist(q[i], q[(i + 1) % 4]) {
            return None;
        }
    }
    Some(out)
}

/// Warp `q` flat to `width` × `width / aspect` pixels (landscape).
pub fn rectify(img: &RgbaImage, q: &Quad, width: u32, aspect: f32) -> Rectified {
    let height = ((width as f32 / aspect).round() as u32).max(1);
    let (wf, hf) = (width as f32, height as f32);
    let src = q.map(|p| (p[0], p[1]));
    let fwd = Projection::from_control_points(src, [(0.0, 0.0), (wf, 0.0), (wf, hf), (0.0, hf)]).unwrap_or_else(|| Projection::scale(1.0, 1.0));
    let mut out = RgbaImage::new(width, height);
    warp_into(img, fwd, Interpolation::Bilinear, Border::Constant(image::Rgba([255, 255, 255, 255])), &mut out);
    Rectified { image: out, to_source: fwd.invert() }
}

/// `q` warped flat: corner 0 at the top left, then clockwise. The size comes from the quad itself (the mean lengths of
/// its opposite sides; good enough for a phone photo), scaled down so the long side is at most `max_side`, never up.
/// Outside the photo is white. Any 8-bit pixel (RGBA, RGB, grey): a large photo needn't be copied to RGBA first.
pub fn flatten<P>(img: &ImageBuffer<P, Vec<u8>>, q: &Quad, max_side: u32) -> ImageBuffer<P, Vec<u8>>
where
    P: Pixel<Subpixel = u8> + Send + Sync,
{
    let w = (dist(q[0], q[1]) + dist(q[3], q[2])) / 2.0;
    let h = (dist(q[0], q[3]) + dist(q[1], q[2])) / 2.0;
    let max_side = max_side.max(1);
    let s = (max_side as f32 / w.max(h).max(1.0)).min(1.0);
    let size = |v: f32| ((v * s).round() as u32).clamp(1, max_side);
    let (ow, oh) = (size(w), size(h));
    let (wf, hf) = (ow as f32, oh as f32);
    let src = q.map(|p| (p[0], p[1]));
    let fwd = Projection::from_control_points(src, [(0.0, 0.0), (wf, 0.0), (wf, hf), (0.0, hf)]).unwrap_or_else(|| Projection::scale(1.0, 1.0));
    let white = *P::from_slice(&[255u8; 4][..P::CHANNEL_COUNT as usize]);
    let mut out = ImageBuffer::new(ow, oh);
    warp_into(img, fwd, Interpolation::Bilinear, Border::Constant(white), &mut out);
    out
}
