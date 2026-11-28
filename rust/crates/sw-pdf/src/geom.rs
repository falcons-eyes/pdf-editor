//! Page geometry as pdf.js sees it, and where pdf-lib's `drawImage` puts an item.
use crate::util::{inherited, num, rect};
use lopdf::{Document, ObjectId};

/// US Letter, pdf.js `LETTER_SIZE_MEDIABOX` for a page without a usable `/MediaBox`.
const LETTER: [f64; 4] = [0.0, 0.0, 612.0, 792.0];

#[derive(Debug, Clone, PartialEq)]
pub struct PageGeom {
    /// pdf.js `page.view`: CropBox ∩ MediaBox (normalized), else MediaBox
    pub view: [f64; 4],
    /// pdf.js `page.rotate`: 0, 90, 180 or 270
    pub rotate: i32,
    /// `/Rotate` as written (pdf-lib `getRotation().angle`)
    pub raw_rotate: i64,
    /// pdf-lib `getCropBox()`: CropBox as written, else MediaBox (x, y, width, height)
    pub crop_box: [f64; 4],
}

fn normalize(r: [f64; 4]) -> [f64; 4] {
    [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]
}

fn bounding_box(doc: &Document, page: ObjectId, key: &[u8]) -> Option<[f64; 4]> {
    let r = normalize(rect(&inherited(doc, page, key)?)?);
    (r[2] - r[0] > 0.0 && r[3] - r[1] > 0.0).then_some(r)
}

fn intersect(a: [f64; 4], b: [f64; 4]) -> Option<[f64; 4]> {
    let xl = a[0].min(a[2]).max(b[0].min(b[2]));
    let xh = a[0].max(a[2]).min(b[0].max(b[2]));
    if xl > xh {
        return None;
    }
    let yl = a[1].min(a[3]).max(b[1].min(b[3]));
    let yh = a[1].max(a[3]).min(b[1].max(b[3]));
    if yl > yh {
        return None;
    }
    Some([xl, yl, xh, yh])
}

/// pdf.js `rotate` getter: not a multiple of 90 → 0, else 0..360.
pub fn normalize_rotate(r: i64) -> i32 {
    if r % 90 != 0 {
        0
    } else {
        (((r % 360) + 360) % 360) as i32
    }
}

impl PageGeom {
    pub fn of(doc: &Document, page: ObjectId) -> Self {
        let media = bounding_box(doc, page, b"MediaBox").unwrap_or(LETTER);
        let crop = bounding_box(doc, page, b"CropBox").unwrap_or(media);
        let view = if crop != media {
            match intersect(crop, media) {
                Some(b) if b[2] - b[0] > 0.0 && b[3] - b[1] > 0.0 => b,
                _ => media,
            }
        } else {
            media
        };
        let raw_rotate = inherited(doc, page, b"Rotate").and_then(|o| num(&o)).map(|v| v as i64).unwrap_or(0);
        let raw_crop = inherited(doc, page, b"CropBox")
            .and_then(|o| rect(&o))
            .or_else(|| inherited(doc, page, b"MediaBox").and_then(|o| rect(&o)))
            .unwrap_or(LETTER);
        let crop_box = [raw_crop[0], raw_crop[1], raw_crop[2] - raw_crop[0], raw_crop[3] - raw_crop[1]];
        PageGeom { view, rotate: normalize_rotate(raw_rotate), raw_rotate, crop_box }
    }

    /// A new upright page `[0 0 w h]` (a page saved as a picture).
    pub fn upright(w: f64, h: f64) -> Self {
        PageGeom { view: [0.0, 0.0, w, h], rotate: 0, raw_rotate: 0, crop_box: [0.0, 0.0, w, h] }
    }

    /// Displayed size: pdf.js viewport width and height at scale 1.
    pub fn size(&self) -> (f64, f64) {
        let w = (self.view[2] - self.view[0]).abs();
        let h = (self.view[3] - self.view[1]).abs();
        if self.rotate % 180 == 0 { (w, h) } else { (h, w) }
    }

    /// pdf.js `PageViewport.transform` at `scale` (no offset, no dontFlip): PDF user space → display space.
    pub fn viewport_transform(&self, scale: f64) -> [f64; 6] {
        let [x1, y1, x2, y2] = self.view;
        let cx = (x2 + x1) / 2.0;
        let cy = (y2 + y1) / 2.0;
        let (a, b, c, d): (f64, f64, f64, f64) = match self.rotate {
            90 => (0.0, 1.0, 1.0, 0.0),
            180 => (-1.0, 0.0, 0.0, 1.0),
            270 => (0.0, -1.0, -1.0, 0.0),
            _ => (1.0, 0.0, 0.0, -1.0),
        };
        let (ocx, ocy) = if a == 0.0 {
            ((cy - y1).abs() * scale, (cx - x1).abs() * scale)
        } else {
            ((cx - x1).abs() * scale, (cy - y1).abs() * scale)
        };
        [
            a * scale,
            b * scale,
            c * scale,
            d * scale,
            ocx - a * scale * cx - c * scale * cy,
            ocy - b * scale * cx - d * scale * cy,
        ]
    }

    /// pdf.js `viewport.convertToPdfPoint(x, y)` at scale 1 (`Util.applyInverseTransform`).
    pub fn to_pdf_point(&self, x: f64, y: f64) -> (f64, f64) {
        let m = self.viewport_transform(1.0);
        let d = m[0] * m[3] - m[1] * m[2];
        (
            (x * m[3] - y * m[2] + m[2] * m[5] - m[4] * m[3]) / d,
            (-x * m[1] + y * m[0] + m[4] * m[1] - m[5] * m[0]) / d,
        )
    }

    /// pdf.js `viewport.convertToViewportPoint(x, y)` at scale 1.
    pub fn to_view_point(&self, x: f64, y: f64) -> (f64, f64) {
        let m = self.viewport_transform(1.0);
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }
}

/// The arguments of pdf-lib `page.drawImage` for an item, as `buildPdf` and `drawInBox` compute them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// degrees, counter-clockwise in PDF user space
    pub rotate: f64,
}

impl Placement {
    /// The item box (display space, y down) on a page. `flat`: the page is saved as a picture (upright, origin at
    /// the bottom left, size `geom.size()`).
    pub fn of(x: f64, y: f64, w: f64, h: f64, rot: f64, geom: &PageGeom, flat: bool) -> Self {
        let (_, ph) = geom.size();
        let (pcx, pcy) = if flat {
            (x + w / 2.0, ph - (y + h / 2.0))
        } else {
            geom.to_pdf_point(x + w / 2.0, y + h / 2.0)
        };
        let theta = ((if flat { 0.0 } else { geom.rotate as f64 }) - rot) * std::f64::consts::PI / 180.0;
        let (c, s) = (theta.cos(), theta.sin());
        Placement {
            x: pcx + (-w / 2.0) * c - (-h / 2.0) * s,
            y: pcy + (-w / 2.0) * s + (-h / 2.0) * c,
            width: w,
            height: h,
            rotate: theta * 180.0 / std::f64::consts::PI,
        }
    }

    /// The combined matrix `translate(x, y) · rotate · scale(w, h)` (unit square → page).
    pub fn matrix(&self) -> [f64; 6] {
        let t = self.rotate.to_radians();
        let (c, s) = (t.cos(), t.sin());
        [c * self.width, s * self.width, -s * self.height, c * self.height, self.x, self.y]
    }

    /// pdf-lib's operators for it (without the name): `x y cm`, rotation `cm`, `w h` scale `cm`.
    pub fn ops(&self) -> String {
        use crate::util::fmt;
        let t = self.rotate.to_radians();
        let (c, s) = (t.cos(), t.sin());
        format!(
            "1 0 0 1 {} {} cm\n{} {} {} {} 0 0 cm\n{} 0 0 {} 0 0 cm\n",
            fmt(self.x),
            fmt(self.y),
            fmt(c),
            fmt(s),
            fmt(-s),
            fmt(c),
            fmt(self.width),
            fmt(self.height)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(view: [f64; 4], rotate: i32) -> PageGeom {
        PageGeom { view, rotate, raw_rotate: rotate as i64, crop_box: [0.0; 4] }
    }

    #[test]
    fn viewport_round_trip_all_rotations() {
        for r in [0, 90, 180, 270] {
            let p = g([10.0, 20.0, 610.0, 820.0], r);
            for (x, y) in [(0.0, 0.0), (100.0, 33.0), (599.0, 799.0)] {
                let (px, py) = p.to_pdf_point(x, y);
                let (vx, vy) = p.to_view_point(px, py);
                assert!((vx - x).abs() < 1e-9 && (vy - y).abs() < 1e-9, "r={r}");
            }
        }
    }

    #[test]
    fn rotated_page_size_and_corners() {
        let p = g([0.0, 0.0, 600.0, 800.0], 90);
        assert_eq!(p.size(), (800.0, 600.0));
        // top-left of a 90° page as shown is the PDF origin (bottom-left of the unrotated page)
        let (x, y) = p.to_pdf_point(0.0, 0.0);
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9);
        let p = g([0.0, 0.0, 600.0, 800.0], 0);
        assert_eq!(p.to_pdf_point(0.0, 0.0), (0.0, 800.0));
    }

    #[test]
    fn rotate_normalisation_like_pdfjs() {
        assert_eq!(normalize_rotate(450), 90);
        assert_eq!(normalize_rotate(-90), 270);
        assert_eq!(normalize_rotate(45), 0);
    }

    #[test]
    fn placement_upright_matches_box() {
        let p = g([0.0, 0.0, 595.0, 842.0], 0);
        let pl = Placement::of(100.0, 50.0, 80.0, 40.0, 0.0, &p, false);
        assert!((pl.x - 100.0).abs() < 1e-9);
        assert!((pl.y - (842.0 - 90.0)).abs() < 1e-9);
        assert!(pl.rotate.abs() < 1e-12);
    }
}
