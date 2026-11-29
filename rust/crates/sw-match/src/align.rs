//! Returned photo ↔ original page: a projective transform from point pairs (character or line-box corners),
//! robust to wrong pairs (RANSAC over 4-point samples, then a least-squares refit on the inliers).

use imageproc::geometric_transformations::Projection;

type P = [f32; 2];

fn dist(a: (f32, f32), b: P) -> f32 {
    ((a.0 - b[0]).powi(2) + (a.1 - b[1]).powi(2)).sqrt()
}

/// Hartley normalisation: centre and scale to mean distance √2. Returns (normalised points, T as 3×3).
fn normalise(pts: &[P]) -> (Vec<[f64; 2]>, [f64; 9]) {
    let n = pts.len().max(1) as f64;
    let (cx, cy) = pts.iter().fold((0.0, 0.0), |a, p| (a.0 + p[0] as f64, a.1 + p[1] as f64));
    let (cx, cy) = (cx / n, cy / n);
    let md = pts.iter().map(|p| ((p[0] as f64 - cx).powi(2) + (p[1] as f64 - cy).powi(2)).sqrt()).sum::<f64>() / n;
    let s = if md > 1e-9 { 2f64.sqrt() / md } else { 1.0 };
    (pts.iter().map(|p| [(p[0] as f64 - cx) * s, (p[1] as f64 - cy) * s]).collect(), [s, 0.0, -s * cx, 0.0, s, -s * cy, 0.0, 0.0, 1.0])
}

fn mul(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut r = [0.0; 9];
    for i in 0..3 {
        for j in 0..3 {
            r[i * 3 + j] = (0..3).map(|k| a[i * 3 + k] * b[k * 3 + j]).sum();
        }
    }
    r
}

fn inv(m: &[f64; 9]) -> Option<[f64; 9]> {
    let d = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]);
    if d.abs() < 1e-12 {
        return None;
    }
    let c = [
        m[4] * m[8] - m[5] * m[7], m[2] * m[7] - m[1] * m[8], m[1] * m[5] - m[2] * m[4],
        m[5] * m[6] - m[3] * m[8], m[0] * m[8] - m[2] * m[6], m[2] * m[3] - m[0] * m[5],
        m[3] * m[7] - m[4] * m[6], m[1] * m[6] - m[0] * m[7], m[0] * m[4] - m[1] * m[3],
    ];
    Some(c.map(|v| v / d))
}

/// Solve the 8×8 system by Gaussian elimination with partial pivoting.
fn solve(mut a: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for c in 0..8 {
        let p = (c..8).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < 1e-12 {
            return None;
        }
        a.swap(c, p);
        for r in 0..8 {
            if r != c {
                let f = a[r][c] / a[c][c];
                for k in c..9 {
                    a[r][k] -= f * a[c][k];
                }
            }
        }
    }
    let mut x = [0.0; 8];
    for i in 0..8 {
        x[i] = a[i][8] / a[i][i];
    }
    Some(x)
}

/// Least-squares homography (h33 = 1) from ≥ 4 pairs, normalised DLT via the normal equations.
pub fn fit(pairs: &[(P, P)]) -> Option<Projection> {
    if pairs.len() < 4 {
        return None;
    }
    let (src, t1) = normalise(&pairs.iter().map(|p| p.0).collect::<Vec<_>>());
    let (dst, t2) = normalise(&pairs.iter().map(|p| p.1).collect::<Vec<_>>());
    let mut ata = [[0f64; 9]; 8];
    for (s, d) in src.iter().zip(&dst) {
        let (x, y, u, v) = (s[0], s[1], d[0], d[1]);
        for row in [[x, y, 1.0, 0.0, 0.0, 0.0, -x * u, -y * u, u], [0.0, 0.0, 0.0, x, y, 1.0, -x * v, -y * v, v]] {
            for i in 0..8 {
                for j in 0..9 {
                    ata[i][j] += row[i] * row[j];
                }
            }
        }
    }
    let h = solve(ata)?;
    let hn = [h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0];
    let full = mul(&inv(&t2)?, &mul(&hn, &t1));
    let full = full.map(|v| v / full[8]);
    Projection::from_matrix(full.map(|v| v as f32))
}

/// RANSAC: `iters` random 4-point samples (fixed seed), inliers within `tol_px`, refit on the best inliers
/// twice. `None` with fewer than 4 pairs or when no sample has 4 inliers.
pub fn homography(pairs: &[(P, P)], iters: usize, tol_px: f32) -> Option<Projection> {
    if pairs.len() < 4 {
        return None;
    }
    let inliers = |h: &Projection| -> Vec<usize> { (0..pairs.len()).filter(|&i| dist(*h * (pairs[i].0[0], pairs[i].0[1]), pairs[i].1) <= tol_px).collect() };
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |n: usize| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % n as u64) as usize
    };
    let mut best: Vec<usize> = Vec::new();
    for _ in 0..iters {
        let mut idx = [0usize; 4];
        for k in 0..4 {
            loop {
                let c = next(pairs.len());
                if !idx[..k].contains(&c) {
                    idx[k] = c;
                    break;
                }
            }
        }
        let src = idx.map(|i| (pairs[i].0[0], pairs[i].0[1]));
        let dst = idx.map(|i| (pairs[i].1[0], pairs[i].1[1]));
        let Some(h) = Projection::from_control_points(src, dst) else { continue };
        let inl = inliers(&h);
        if inl.len() > best.len() {
            best = inl;
        }
    }
    if best.len() < 4 {
        return None;
    }
    let mut h = fit(&best.iter().map(|&i| pairs[i]).collect::<Vec<_>>())?;
    for _ in 0..2 {
        let inl = inliers(&h);
        if inl.len() < 4 {
            break;
        }
        h = fit(&inl.iter().map(|&i| pairs[i]).collect::<Vec<_>>())?;
    }
    Some(h)
}
