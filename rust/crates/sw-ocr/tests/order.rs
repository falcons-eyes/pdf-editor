//! `types::order`: a quad's four corners, clockwise from the top-left, however it is turned.
use sw_ocr::types::order;
use sw_ocr::Quad;

/// The rule until 2026-12: one extreme for each name. It named one corner twice on a sheet turned by about 45 degrees.
fn old(q: Quad) -> Quad {
    let min = |f: fn(&[f32; 2]) -> f32| q.iter().copied().min_by(|a, b| f(a).total_cmp(&f(b))).unwrap();
    [min(|p| p[0] + p[1]), min(|p| p[1] - p[0]), min(|p| -p[0] - p[1]), min(|p| p[0] - p[1])]
}

fn turns(q: &Quad) -> [f32; 4] {
    [0, 1, 2, 3].map(|i| {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    })
}

/// Four different corners, clockwise on screen (y runs down).
fn clockwise(q: &Quad) -> bool {
    turns(q).iter().all(|&z| z > 0.0)
}

fn sheet(w: f32, h: f32, degrees: f32) -> Quad {
    let (s, c) = degrees.to_radians().sin_cos();
    [[-w, -h], [w, -h], [w, h], [-w, h]].map(|[x, y]| [2000.0 + (x * c - y * s) / 2.0, 2000.0 + (x * s + y * c) / 2.0])
}

/// The same corners in every one of the 24 orders come back as one answer: `q`'s own corners, clockwise.
fn check(q: Quad, what: &str) {
    let want = order(q);
    assert!(clockwise(&want), "{what}: {want:?}");
    for i in 0..256usize {
        let p = [i & 3, i >> 2 & 3, i >> 4 & 3, i >> 6];
        if (0..4).all(|k| p.contains(&k)) {
            assert_eq!(order(p.map(|k| q[k])), want, "{what}, in the order {p:?}");
        }
    }
    assert!(q.iter().all(|c| want.contains(c)), "{what}: {want:?} from {q:?}");
}

struct Rng(u64);
impl Rng {
    fn to(&mut self, lo: f32, hi: f32) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        lo + (hi - lo) * ((self.0 >> 40) as f32 / (1u64 << 24) as f32)
    }
}

#[test]
fn a_turned_sheet_keeps_its_four_corners() {
    for d in [0.0, 30.0, 40.0, 44.9, 45.0, 45.1, 50.0, 60.0, 90.0, 135.0, 200.0, 315.0] {
        check(sheet(840.0, 1188.0, d), &format!("a page at {d}"));
        check(sheet(1000.0, 1000.0, d), &format!("a square at {d}"));
        check(sheet(900.0, 14.0, d), &format!("a line of text at {d}"));
        check(sheet(14.0, 900.0, d), &format!("a column of text at {d}"));
    }
}

#[test]
fn a_page_seen_at_a_slant_keeps_its_four_corners() {
    // the far side much shorter than the near one, turned every way
    for d in 0..360 {
        let (s, c) = (d as f32).to_radians().sin_cos();
        let q = [[-150.0, -300.0], [170.0, -280.0], [520.0, 400.0], [-480.0, 350.0]].map(|[x, y]: [f32; 2]| [900.0 + x * c - y * s, 900.0 + x * s + y * c]);
        check(q, &format!("a slanted page at {d}"));
    }
}

#[test]
fn ordered_corners_stay() {
    for q in [[[10.0, 10.0], [200.0, 12.0], [198.0, 40.0], [9.0, 38.0]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]] {
        assert_eq!(order(q), q);
    }
}

/// Text boxes read from their first corner: wherever the old rule was right, nothing changes.
#[test]
fn the_start_is_the_old_one_wherever_that_was_right() {
    let mut r = Rng(7);
    let (mut same, mut mended) = (0, 0);
    for i in 0..200_000 {
        let (w, h) = if i % 2 == 0 { (r.to(4.0, 2000.0), r.to(4.0, 2000.0)) } else { (r.to(60.0, 2000.0), r.to(4.0, 60.0)) };
        let j = 0.35 * w.min(h);
        let q = sheet(w, h, r.to(0.0, 360.0)).map(|p| [p[0] + r.to(-j, j), p[1] + r.to(-j, j)]);
        let (was, now) = (old(q), order(q));
        if clockwise(&was) {
            assert_eq!(now, was, "from {q:?}");
            same += 1;
        } else if clockwise(&now) {
            mended += 1;
        }
    }
    assert!(same > 100_000 && mended > 10_000, "same {same}, mended {mended}");
}

/// A page slowly turning in the live view changes its first corner once a quarter turn, never back and forth.
#[test]
fn the_start_moves_once_a_quarter_turn() {
    let page = |d: f32| {
        let (s, c) = d.to_radians().sin_cos();
        [[-300.0, -420.0], [310.0, -400.0], [380.0, 450.0], [-360.0, 430.0]].map(|[x, y]: [f32; 2]| [x * c - y * s, x * s + y * c])
    };
    let first = |d: f32| {
        let (q, o) = (page(d), order(page(d)));
        q.iter().position(|p| *p == o[0]).unwrap()
    };
    let changes = (0..3600).filter(|&i| first(i as f32 / 10.0) != first((i + 1) as f32 / 10.0)).count();
    assert_eq!(changes, 4);
}
