use sw_ocr::Quad;

fn inside(q: &Quad, x: f32, y: f32) -> bool {
    let mut sign = 0.0f32;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let z = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        if z != 0.0 {
            if sign != 0.0 && z.signum() != sign {
                return false;
            }
            sign = z.signum();
        }
    }
    true
}

/// IoU of two convex quads, by sampling a 400-pixel grid over their joint bounds.
pub fn iou(a: &Quad, b: &Quad) -> f32 {
    let xs = a.iter().chain(b.iter()).map(|p| p[0]);
    let ys = a.iter().chain(b.iter()).map(|p| p[1]);
    let (x0, x1) = xs.clone().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
    let (y0, y1) = ys.clone().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
    let n = 400.0;
    let s = ((x1 - x0).max(y1 - y0) / n).max(1e-3);
    let (mut i, mut u) = (0u32, 0u32);
    let mut y = y0 + s / 2.0;
    while y < y1 {
        let mut x = x0 + s / 2.0;
        while x < x1 {
            let (ia, ib) = (inside(a, x, y), inside(b, x, y));
            i += (ia && ib) as u32;
            u += (ia || ib) as u32;
            x += s;
        }
        y += s;
    }
    if u == 0 { 0.0 } else { i as f32 / u as f32 }
}

