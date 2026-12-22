mod common;
use common::paper::{boxed_sheet, card, desk, photo, place, sheet, Desk, BLOCK};
use common::Quad;
use image::{Rgba, RgbaImage};
use sw_ocr::rectify::{find_paper, flatten};

const A4: f32 = 297.0 / 210.0;

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Height / width of `q` from the mean lengths of its opposite sides.
fn aspect(q: &Quad) -> f32 {
    (dist(q[0], q[3]) + dist(q[1], q[2])) / (dist(q[0], q[1]) + dist(q[3], q[2]))
}

/// Every corner of `q` within `tol` px of the same corner of `truth`.
fn near(q: &Quad, truth: &Quad, tol: f32) {
    for (a, b) in q.iter().zip(truth) {
        assert!((a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol, "{q:?} vs {truth:?} (tol {tol})");
    }
}

fn a4_on_wood() -> (RgbaImage, Quad) {
    let dst = place(760.0, 1010.0, 1000.0, 1000.0 * A4, 7.0, 0.08);
    (photo(&sheet(840, 1188), dst, 1500, 2000, Desk::Wood, 1), dst)
}

#[test]
fn finds_an_a4_sheet_on_wood() {
    let (img, truth) = a4_on_wood();
    let q = find_paper(&img).expect("sheet outline");
    near(&q, &truth, 0.02 * 1000.0);
}

#[test]
fn finds_an_a4_sheet_in_a_landscape_photo() {
    // turned 15°, it spans about 100..1,420 px down the 1,500 px photo
    let dst = place(1010.0, 760.0, 1150.0 / A4, 1150.0, -15.0, 0.05);
    let img = photo(&sheet(840, 1188), dst, 2000, 1500, Desk::Grey, 2);
    let q = find_paper(&img).expect("sheet outline");
    near(&q, &dst, 0.02 * 813.0);
}

#[test]
fn finds_a_receipt() {
    let dst = place(740.0, 1000.0, 520.0, 1700.0, 10.0, 0.04);
    let img = photo(&sheet(300, 980), dst, 1500, 2000, Desk::Grey, 3);
    let q = find_paper(&img).expect("receipt outline");
    near(&q, &dst, 0.03 * 520.0);
}

#[test]
fn finds_an_id_card_too() {
    let dst = place(1000.0, 760.0, 1300.0, 820.0, -9.0, 0.06);
    let img = photo(&card(), dst, 2000, 1500, Desk::Wood, 4);
    let q = find_paper(&img).expect("card outline");
    near(&q, &dst, 0.02 * 1300.0);
}

#[test]
fn no_paper_no_outline() {
    assert!(find_paper(&desk(1500, 2000, Desk::Wood, 5)).is_none());
    assert!(find_paper(&desk(2000, 1500, Desk::Grey, 6)).is_none());
    assert!(find_paper(&desk(1500, 2000, Desk::Pegboard, 7)).is_none());
}

#[test]
fn finds_the_sheet_and_not_the_box_printed_on_it() {
    let dst = place(750.0, 1000.0, 1150.0, 1150.0 * A4, 3.0, 0.05);
    let img = photo(&boxed_sheet(840, 1188), dst, 1500, 2000, Desk::Pegboard, 8);
    near(&find_paper(&img).expect("sheet outline"), &dst, 0.02 * 1150.0);
}

#[test]
fn finds_a_sheet_far_away() {
    // about 15% of the photo
    let dst = place(760.0, 1010.0, 560.0, 560.0 * A4, 5.0, 0.03);
    let img = photo(&sheet(420, 594), dst, 1500, 2000, Desk::Grey, 7);
    near(&find_paper(&img).expect("sheet outline"), &dst, 0.02 * 1000.0);
}

/// A bright sheet on a smooth desk is not a screen, however near or far.
#[test]
fn finds_a_sheet_on_a_smooth_desk() {
    for w in [450.0, 650.0, 750.0, 900.0, 1150.0] {
        let dst = place(750.0, 1000.0, w, w * A4, 4.0, 0.04);
        let img = photo(&sheet(840, 1188), dst, 1500, 2000, Desk::Grey, 11);
        near(&find_paper(&img).unwrap_or_else(|| panic!("sheet {w} px wide")), &dst, 0.02 * 1000.0);
    }
}

/// Turned by about 45 degrees the outline used to lose a corner: the answer was a triangle.
#[test]
fn finds_a_sheet_turned_by_half_a_right_angle() {
    for deg in [38.0, 43.0, 45.0, 47.0, 52.0, -45.0] {
        let dst = place(1000.0, 1000.0, 900.0, 900.0 * A4, deg, 0.08);
        let q = find_paper(&photo(&sheet(840, 1188), dst, 2000, 2000, Desk::Wood, 10)).expect("sheet outline");
        // which corner comes first is not this test's business
        for t in &dst {
            assert!(q.iter().any(|c| dist(*c, *t) < 0.03 * 900.0), "at {deg}: {q:?} vs {dst:?}");
        }
    }
}

#[test]
fn a_scrap_is_not_the_paper() {
    // about 1.5% of the photo
    let dst = place(760.0, 1010.0, 180.0, 180.0 * A4, 5.0, 0.03);
    let img = photo(&sheet(420, 594), dst, 1500, 2000, Desk::Grey, 9);
    assert!(find_paper(&img).is_none());
}

#[test]
fn flatten_keeps_the_sheets_shape() {
    let (img, truth) = a4_on_wood();
    // the sheet is about 1,000 × 1,414 px in the photo: never made bigger
    let flat = flatten(&img, &truth, 2400);
    let (w, h) = flat.dimensions();
    let want = aspect(&truth);
    assert!(h <= 2400 && h > 1300, "{w}×{h}");
    assert!((h as f32 / w as f32 - want).abs() / want < 0.03, "{w}×{h}");
    // capped at max_side
    let flat = flatten(&img, &truth, 800);
    let (w, h) = flat.dimensions();
    assert_eq!(h, 800);
    assert!((h as f32 / w as f32 - want).abs() / want < 0.03, "{w}×{h}");
    // the dark block lands where it is on the sheet, and the margin beside it is paper
    let (wf, hf) = (w as f32, h as f32);
    let at = |x: f32, y: f32| flat.get_pixel((x * wf) as u32, (y * hf) as u32)[0];
    assert!(at((BLOCK[0] + BLOCK[2]) / 2.0, (BLOCK[1] + BLOCK[3]) / 2.0) < 80);
    assert!(at(0.5, (BLOCK[1] + BLOCK[3]) / 2.0) > 200);
    assert!(at(0.03, 0.5) > 200);
}

#[test]
fn flatten_a_receipt() {
    let dst = place(740.0, 1000.0, 520.0, 1700.0, 10.0, 0.04);
    let img = photo(&sheet(300, 980), dst, 1500, 2000, Desk::Grey, 3);
    let flat = flatten(&img, &dst, 2400);
    let (w, h) = flat.dimensions();
    // the top edge is 4% shorter: the mean width is 2% under 520
    let want = 1700.0 / (520.0 * 0.98);
    assert!((aspect(&dst) - want).abs() / want < 0.01);
    assert!((h as f32 / w as f32 - want).abs() / want < 0.03, "{w}×{h}");
}

#[test]
fn flatten_beyond_the_photo_is_white() {
    let img = RgbaImage::from_pixel(100, 100, Rgba([0, 0, 0, 255]));
    let flat = flatten(&img, &[[-100.0, -100.0], [200.0, -100.0], [200.0, 200.0], [-100.0, 200.0]], 300);
    assert_eq!(flat.dimensions(), (300, 300));
    assert_eq!(flat.get_pixel(10, 10), &Rgba([255, 255, 255, 255]));
    assert_eq!(flat.get_pixel(150, 150), &Rgba([0, 0, 0, 255]));
}
