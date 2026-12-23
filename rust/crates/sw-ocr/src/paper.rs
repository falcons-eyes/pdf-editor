//! Finding a sheet of paper in a photo, on the CPU. A small network (`assets/paper.onnx`, 0.5 M weights, trained by
//! `tools/paper-net` on labelled photos and drawn scenes) sees the photo at 256 × 256 and answers which pixels are
//! the sheet and where its corners are. That tells the sheet from a box printed on it, wood grain or the desk's edge,
//! which edges alone can't.

use crate::types::order;
use crate::Quad;
use image::{imageops, RgbaImage};
use imageproc::geometry::convex_hull;
use imageproc::point::Point;
use std::sync::OnceLock;
use tract_onnx::prelude::*;

static MODEL: &[u8] = include_bytes!("../assets/paper.onnx");
/// The network's input and output sides.
const IN: usize = 256;
const OUT: usize = 128;
/// A sheet covers at least this share of the photo.
const MIN_SHARE: f32 = 0.03;
/// Mean certainty over the sheet's pixels under which nothing is reported.
const MIN_SURE: f32 = 0.80;
/// How much worse the sheet's cells may fit the outline after a corner moves to its corner cells.
const FIT_LOSS: f32 = 0.02;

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

/// Where the line through `a` and `b` meets the line through `c` and `d`.
fn meet(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> Option<[f32; 2]> {
    let (r, s) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
    let z = r[0] * s[1] - r[1] * s[0];
    if z.abs() < 1e-6 {
        return None;
    }
    let t = ((c[0] - a[0]) * s[1] - (c[1] - a[1]) * s[0]) / z;
    Some([a[0] + t * r[0], a[1] + t * r[1]])
}

/// Four sides around `hull`, clockwise from the top-left: the side whose neighbours meet over the least added area
/// goes first, until four are left. A corner that is folded, covered or cut off by the photo's edge comes back where
/// the sheet's sides meet.
fn hull_quad(hull: &[Point<i32>]) -> Option<Quad> {
    let mut p: Vec<[f32; 2]> = hull.iter().map(|p| [p.x as f32, p.y as f32]).collect();
    while p.len() > 4 {
        let n = p.len();
        let mut best: Option<(f32, usize, [f32; 2])> = None;
        for i in 0..n {
            let (a, b, c, d) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
            let Some(m) = meet(a, b, d, c) else { continue };
            // the neighbours must meet beyond the side, not behind it
            if (m[0] - b[0]) * (b[0] - a[0]) + (m[1] - b[1]) * (b[1] - a[1]) < 0.0 || (m[0] - c[0]) * (c[0] - d[0]) + (m[1] - c[1]) * (c[1] - d[1]) < 0.0 {
                continue;
            }
            let add = ((c[0] - b[0]) * (m[1] - b[1]) - (c[1] - b[1]) * (m[0] - b[0])).abs() / 2.0;
            if best.is_none_or(|b| add < b.0) {
                best = Some((add, i, m));
            }
        }
        let (_, i, m) = best?;
        p[i] = m;
        p.remove((i + 1) % n);
    }
    (p.len() == 4).then(|| order([p[0], p[1], p[2], p[3]]))
}

fn plan() -> Option<&'static Arc<TypedRunnableModel>> {
    static PLAN: OnceLock<Option<Arc<TypedRunnableModel>>> = OnceLock::new();
    PLAN.get_or_init(|| {
        let model = tract_onnx::onnx().model_for_read(&mut &MODEL[..]).ok()?;
        model.with_input_fact(0, f32::fact([1, 3, IN, IN]).into()).ok()?.into_optimized().ok()?.into_runnable().ok()
    }).as_ref()
}

/// The network's two maps for `work`: how surely each cell is the sheet, and how surely a corner.
fn maps(work: &RgbaImage) -> Option<(Vec<f32>, Vec<f32>)> {
    let small = imageops::resize(work, IN as u32, IN as u32, imageops::FilterType::Triangle);
    let mut x = vec![0f32; 3 * IN * IN];
    for (i, p) in small.pixels().enumerate() {
        for c in 0..3 {
            x[c * IN * IN + i] = p[c] as f32 / 255.0;
        }
    }
    let out = plan()?.run(tvec!(Tensor::from_shape(&[1, 3, IN, IN], &x).ok()?.into())).ok()?;
    let v: Vec<f32> = out[0].to_plain_array_view::<f32>().ok()?.iter().copied().collect();
    (v.len() == 2 * OUT * OUT).then(|| (v[..OUT * OUT].to_vec(), v[OUT * OUT..].to_vec()))
}

/// The cells of the largest connected area surer than one half.
fn largest(area: &[f32]) -> Vec<usize> {
    let mut seen = vec![false; area.len()];
    let mut best = Vec::new();
    for s in 0..area.len() {
        if seen[s] || area[s] <= 0.5 {
            continue;
        }
        seen[s] = true;
        let mut cells = vec![s];
        let mut i = 0;
        while i < cells.len() {
            let c = cells[i];
            i += 1;
            let (x, y) = (c % OUT, c / OUT);
            for (ok, n) in [(x > 0, c.wrapping_sub(1)), (x + 1 < OUT, c + 1), (y > 0, c.wrapping_sub(OUT)), (y + 1 < OUT, c + OUT)] {
                if ok && !seen[n] && area[n] > 0.5 {
                    seen[n] = true;
                    cells.push(n);
                }
            }
        }
        if cells.len() > best.len() {
            best = cells;
        }
    }
    best
}

/// The sheet's outline from the network's maps, in shares of the photo (0..1).
fn decode(area: &[f32], corner: &[f32]) -> Option<Quad> {
    let cells = largest(area);
    let n = cells.len() as f32;
    if n < MIN_SHARE * (OUT * OUT) as f32 || cells.iter().map(|&c| area[c]).sum::<f32>() < MIN_SURE * n {
        return None;
    }
    // each cell by its four corners, so the outline runs around the cells and not through their middles
    let pts: Vec<Point<i32>> = cells.iter().flat_map(|&c| {
        let (x, y) = ((c % OUT) as i32, (c / OUT) as i32);
        [Point::new(x, y), Point::new(x + 1, y), Point::new(x, y + 1), Point::new(x + 1, y + 1)]
    }).collect();
    let hull = convex_hull(pts);
    // the outline around the cells and the one within them: a finger or a shadow taken for sheet pulls the first out,
    // a covered corner pulls the second in
    let mut best: Option<(f32, Quad)> = None;
    for mut q in [hull_quad(&hull), inner_quad(&hull)].into_iter().flatten() {
        let mut score = fit(&q, &cells);
        // each corner to the middle of the corner cells near it, unless the sheet's cells then fit the outline worse
        // (a corner of the next sheet, or of a box on this one)
        for i in 0..4 {
            let Some(p) = peak(corner, q[i]) else { continue };
            let mut moved = q;
            moved[i] = p;
            let f = fit(&moved, &cells);
            if convex(&moved) && f > score - FIT_LOSS {
                q = moved;
                score = f;
            }
        }
        if convex(&q) && best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, q));
        }
    }
    best.map(|(_, q)| order(q.map(|p| p.map(|v| v / OUT as f32))))
}

/// The four points of `hull` that enclose the most area, in the hull's order.
fn inner_quad(hull: &[Point<i32>]) -> Option<Quad> {
    let p: Vec<[f32; 2]> = hull.iter().map(|p| [p.x as f32, p.y as f32]).collect();
    let n = p.len();
    let half = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs();
    let mut best = (0.0f32, None);
    // the best quad on a diagonal has the farthest point on each side of it
    for i in 0..n {
        for k in i + 2..n {
            let far = |r: &mut dyn Iterator<Item = usize>| r.map(|j| (half(p[i], p[k], p[j % n]), j % n)).max_by(|a, b| a.0.total_cmp(&b.0));
            let (Some(a), Some(b)) = (far(&mut (i + 1..k)), far(&mut (k + 1..n + i))) else { continue };
            if a.0 + b.0 > best.0 {
                best = (a.0 + b.0, Some([p[i], p[a.1], p[k], p[b.1]]));
            }
        }
    }
    best.1
}

/// The middle of the surest corner cells within 8 cells of `p`; `None` if none is sure enough.
fn peak(corner: &[f32], p: [f32; 2]) -> Option<[f32; 2]> {
    let mid = |i: usize| [(i % OUT) as f32 + 0.5, (i / OUT) as f32 + 0.5];
    let top = (0..OUT * OUT).filter(|&i| dist(mid(i), p) < 8.0).max_by(|&a, &b| corner[a].total_cmp(&corner[b]))?;
    if corner[top] < 0.3 {
        return None;
    }
    let (mut s, mut x, mut y) = (0.0, 0.0, 0.0);
    for i in (0..OUT * OUT).filter(|&i| dist(mid(i), mid(top)) < 3.0) {
        let m = mid(i);
        s += corner[i];
        x += corner[i] * m[0];
        y += corner[i] * m[1];
    }
    Some([x / s, y / s])
}

/// How well `cells` fill `q`: the cells they share over the cells either has.
fn fit(q: &Quad, cells: &[usize]) -> f32 {
    let inside = |i: usize| {
        let p = [(i % OUT) as f32 + 0.5, (i / OUT) as f32 + 0.5];
        let side = |k: usize| {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
        };
        (0..4).all(|k| side(k) >= 0.0) || (0..4).all(|k| side(k) <= 0.0)
    };
    let all = (0..OUT * OUT).filter(|&i| inside(i)).count();
    let both = cells.iter().filter(|&&i| inside(i)).count();
    both as f32 / (all + cells.len() - both).max(1) as f32
}

/// The sheet in `work` (a photo with its long side about 800 px), corners clockwise from the top-left in `work`'s
/// pixels; `None` if the network sees none.
pub fn find(work: &RgbaImage) -> Option<Quad> {
    let (w, h) = work.dimensions();
    if w < 16 || h < 16 {
        return None;
    }
    let (area, corner) = maps(work)?;
    Some(decode(&area, &corner)?.map(|p| [p[0] * w as f32, p[1] * h as f32]))
}
