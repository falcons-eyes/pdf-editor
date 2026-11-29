mod common;
use common::*;
use image::{Rgba, RgbaImage};
use imageproc::geometric_transformations::{warp_into, Border, Interpolation, Projection};
use sw_ocr::presets::{preset, DocKind};
use sw_ocr::rectify::{find_document, rectify, CARD_ASPECT};

const DESK: Rgba<u8> = Rgba([96, 78, 64, 255]);

/// A made-up ID card (856×540), its registration number where KIT_SPEC expects it, and that number's ink box.
fn card() -> (RgbaImage, Quad) {
    let f = font();
    let mut c = RgbaImage::from_pixel(856, 540, Rgba([236, 241, 247, 255]));
    draw(&mut c, &f, "주민등록증", 40.0, 50.0, 30.0);
    draw(&mut c, &f, "김하늘", 34.0, 342.0, 120.0);
    let d = draw(&mut c, &f, "900101-1234567", 32.0, 345.0, 178.0);
    draw(&mut c, &f, "서울특별시 종로구 세종대로 12", 24.0, 342.0, 250.0);
    let ink = d.glyphs.iter().fold([[f32::MAX, f32::MAX], [f32::MIN, f32::MIN]], |b, q| {
        [[b[0][0].min(q[0][0]), b[0][1].min(q[0][1])], [b[1][0].max(q[2][0]), b[1][1].max(q[2][1])]]
    });
    (c, [[ink[0][0], ink[0][1]], [ink[1][0], ink[0][1]], [ink[1][0], ink[1][1]], [ink[0][0], ink[1][1]]])
}

/// The card photographed on a 2000×1500 desk, tilted about 15° with some perspective.
fn photo() -> (RgbaImage, Projection, Quad) {
    let (c, ink) = card();
    let dst = [(560.0, 420.0), (1460.0, 320.0), (1520.0, 920.0), (520.0, 980.0)];
    let p = Projection::from_control_points([(0.0, 0.0), (856.0, 0.0), (856.0, 540.0), (0.0, 540.0)], dst).unwrap();
    let mut img = RgbaImage::from_pixel(2000, 1500, DESK);
    warp_into(&c, p, Interpolation::Bilinear, Border::Constant(DESK), &mut img);
    let corners = dst.map(|(x, y)| [x, y]);
    let _ = ink;
    (img, p, corners)
}

#[test]
fn finds_a_tilted_card() {
    let (img, _, truth) = photo();
    let q = find_document(&img, CARD_ASPECT).expect("card outline");
    let tol = 0.02 * 1000.0; // 2% of the card's width in the photo (about 1,000 px)
    for (a, b) in q.iter().zip(&truth) {
        assert!((a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol, "{q:?} vs {truth:?}");
    }
}

#[test]
fn flattened_number_lands_in_the_preset_field() {
    let (img, p, _) = photo();
    let q = find_document(&img, CARD_ASPECT).expect("card outline");
    let flat = rectify(&img, &q, 1000, CARD_ASPECT);
    let (fw, fh) = flat.image.dimensions();
    assert_eq!(fw, 1000);
    assert!((fh as f32 - 1000.0 / CARD_ASPECT).abs() <= 1.0);
    let [x, y, w, h] = preset(DocKind::Id).field.unwrap();
    let field = [x * fw as f32, y * fh as f32, (x + w) * fw as f32, (y + h) * fh as f32];
    let (_, ink) = card();
    let to_flat = flat.to_source.invert();
    for c in ink {
        let (sx, sy) = p * (c[0], c[1]);
        let (fx, fy) = to_flat * (sx, sy);
        assert!(fx >= field[0] && fx <= field[2] && fy >= field[1] && fy <= field[3], "({fx}, {fy}) outside {field:?}");
    }
}

#[test]
fn no_card_no_outline() {
    let mut img = RgbaImage::from_pixel(1600, 1200, DESK);
    let mut s = 12345u64;
    for _ in 0..4000 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let (x, y) = ((s % 1590) as u32, ((s >> 20) % 1190) as u32);
        for dy in 0..6 {
            for dx in 0..6 {
                img.put_pixel(x + dx, y + dy, Rgba([150, 130, 110, 255]));
            }
        }
    }
    assert!(find_document(&img, CARD_ASPECT).is_none());
}

#[test]
fn presets_copy_kit_spec() {
    assert_eq!(preset(DocKind::Id).field, Some([0.4, 0.32, 0.34, 0.1]));
    assert_eq!(preset(DocKind::License).field, Some([0.4, 0.38, 0.34, 0.1]));
    assert_eq!(preset(DocKind::Bank).field, Some([0.06, 0.62, 0.88, 0.3]));
    assert_eq!(preset(DocKind::Biz).field, None);
    assert_eq!(preset(DocKind::Id).aspect, Some(CARD_ASPECT));
    assert_eq!(preset(DocKind::Bank).aspect, None);
}
