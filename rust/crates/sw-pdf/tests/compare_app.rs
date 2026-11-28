//! The same edits made by the current app (reference files from tests/ref/make_ref.mjs, made with the page's own
//! `buildPdf` and page operations) and by sw-pdf: page count, page boxes and rotation, and every picture's
//! placement (the unit square's corners within 0.5 pt), opacity, transparency mask and pixel size; the No AI XMP
//! packet byte for byte and the footer line's position; items following their page.
mod common;
use common::*;
use serde_json::Value;
use sw_pdf::pages::{self, PlanStep};
use sw_pdf::*;

const TOL: f64 = 0.5;

fn scenarios() -> Value {
    serde_json::from_slice(&fixture("ref/scenarios.json")).unwrap()
}
fn scenario<'a>(all: &'a Value, name: &str) -> &'a Value {
    all["scenarios"].as_array().unwrap().iter().find(|s| s["name"] == name).unwrap()
}
fn assets(all: &Value) -> AssetMap {
    let mut m = AssetMap::new();
    for a in all["assets"].as_object().unwrap().values() {
        let kind = if a["mime"] == "image/jpeg" { ImageKind::Jpeg } else { ImageKind::Png };
        m.insert(a["id"].as_str().unwrap(), kind, fixture(a["file"].as_str().unwrap()));
    }
    m
}
fn items(v: &Value) -> Vec<Item> {
    v.as_array().unwrap().iter().map(item_of).collect()
}

/// Compares two files page by page; returns the largest corner difference seen.
fn compare(name: &str, app: &[u8], ours: &[u8]) -> f64 {
    let a = inspect(app);
    let b = inspect(ours);
    assert_eq!(a.len(), b.len(), "{name}: page count");
    let mut worst: f64 = 0.0;
    for (k, (pa, pb)) in a.iter().zip(&b).enumerate() {
        assert_eq!(pa.geom.rotate, pb.geom.rotate, "{name} p{k}: rotate");
        for i in 0..4 {
            assert!((pa.geom.view[i] - pb.geom.view[i]).abs() < 0.01, "{name} p{k}: view {:?} vs {:?}", pa.geom.view, pb.geom.view);
        }
        assert_eq!(pa.draws.len(), pb.draws.len(), "{name} p{k}: number of pictures");
        for (j, (da, db)) in pa.draws.iter().zip(&pb.draws).enumerate() {
            let d = corner_diff(&da.m, &db.m);
            worst = worst.max(d);
            assert!(d <= TOL, "{name} p{k} picture {j}: {:?} vs {:?} ({d} pt)", da.m, db.m);
            assert!((da.ca - db.ca).abs() < 1e-3, "{name} p{k} picture {j}: opacity {} vs {}", da.ca, db.ca);
            assert_eq!(da.smask, db.smask, "{name} p{k} picture {j}: transparency mask");
            assert_eq!(da.px, db.px, "{name} p{k} picture {j}: pixel size");
            assert_eq!(da.filter, db.filter, "{name} p{k} picture {j}: filter");
        }
        assert_eq!(pa.texts.len(), pb.texts.len(), "{name} p{k}: text draws");
        for (ta, tb) in pa.texts.iter().zip(&pb.texts) {
            let d = corner_diff(&ta.m, &tb.m);
            worst = worst.max(d);
            assert!(d <= TOL, "{name} p{k}: text at {:?} vs {:?}", ta.m, tb.m);
            assert!((ta.size - tb.size).abs() < 1e-3, "{name} p{k}: text size {} vs {}", ta.size, tb.size);
            assert_eq!(ta.bytes, tb.bytes, "{name} p{k}: text");
        }
    }
    eprintln!("{name}: {} pages, largest difference {worst:.6} pt", a.len());
    worst
}

fn run_build(name: &str, extra: impl FnOnce(&PdfDoc, &mut BuildOptions)) -> (Vec<u8>, Vec<u8>) {
    let all = scenarios();
    let s = scenario(&all, name);
    let doc = PdfDoc::open(fixture(s["fixture"].as_str().unwrap_or("mixed.pdf"))).unwrap();
    let mut opts = BuildOptions::default();
    if let Some(p) = s["opts"]["pages"].as_array() {
        opts.pages = Some(p.iter().map(|v| v.as_u64().unwrap() as usize).collect());
    }
    extra(&doc, &mut opts);
    let ours = build(&doc, &items(&s["items"]), &assets(&all), &opts).unwrap();
    save_out(&format!("cmp-{name}.pdf"), &ours);
    (fixture(&format!("ref/{name}.pdf")), ours)
}

#[test]
fn page_sizes_match_pdfjs() {
    let all = scenarios();
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    for (i, s) in all["sizes"].as_array().unwrap().iter().enumerate() {
        let (w, h) = doc.page_size_f64(i);
        assert!((w - s[0].as_f64().unwrap()).abs() < 1e-3 && (h - s[1].as_f64().unwrap()).abs() < 1e-3, "page {i}: {w}x{h} vs {s}");
    }
}

#[test]
fn items_on_plain_rotated_and_offset_pages() {
    let (app, ours) = run_build("items", |_, _| {});
    compare("items", &app, &ours);
}

/// Background removal, ink and the seal halves, pixel by pixel against the page's canvas. The canvas keeps
/// premultiplied pixels, so colours under low alpha drift a little, and a JPEG source decodes a little
/// differently (libjpeg-turbo vs zune-jpeg), which moves the luminance key by a few levels.
#[test]
fn picture_effects_pixels() {
    let all = scenarios();
    let s = scenario(&all, "items");
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let ours = build(&doc, &items(&s["items"]), &assets(&all), &BuildOptions::default()).unwrap();
    let a = inspect(&fixture("ref/items.pdf"));
    let b = inspect(&ours);
    let mut checked = 0;
    for (k, (pa, pb)) in a.iter().zip(&b).enumerate() {
        for (j, (da, db)) in pa.draws.iter().zip(&pb.draws).enumerate() {
            let (Some(ra), Some(rb)) = (&da.rgb, &db.rgb) else { continue };
            assert_eq!(ra.len(), rb.len());
            let (aa, ab) = (da.alpha.clone().unwrap_or_else(|| vec![255; ra.len() / 3]), db.alpha.clone().unwrap_or_else(|| vec![255; rb.len() / 3]));
            let alpha_max = aa.iter().zip(&ab).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap();
            // colour where the pixel is clearly visible
            let mut col_max = 0;
            for i in 0..aa.len() {
                if aa[i] >= 64 && ab[i] >= 64 {
                    for c in 0..3 {
                        col_max = col_max.max((ra[i * 3 + c] as i32 - rb[i * 3 + c] as i32).abs());
                    }
                }
            }
            eprintln!("p{k} picture {j} {:?}: alpha differs by at most {alpha_max}, colour (alpha ≥ 64) by at most {col_max}", da.px);
            assert!(alpha_max <= 4, "p{k} picture {j}: alpha {alpha_max}");
            assert!(col_max <= 8, "p{k} picture {j}: colour {col_max}");
            checked += 1;
        }
    }
    assert!(checked >= 6, "{checked} pictures compared");
}

#[test]
fn pages_subset() {
    let (app, ours) = run_build("subset", |_, _| {});
    compare("subset", &app, &ours);
}

#[test]
fn cover_page_becomes_a_picture() {
    let (app, ours) = run_build("cover", |doc, o| {
        let (w, h) = doc.page_size_f64(1);
        let s = build::picture_scale(w, h);
        o.cover_pages = vec![(1, image::RgbaImage::from_pixel((w * s).ceil() as u32, (h * s).ceil() as u32, image::Rgba([255, 255, 255, 255])))];
    });
    compare("cover", &app, &ours);
    // the picture page itself: a JPEG of 200 dpi on an upright page of the displayed size
    let b = inspect(&ours);
    assert_eq!(b[1].geom.rotate, 0);
    assert_eq!(b[1].geom.size(), (720.0, 540.0));
    assert_eq!(b[1].draws[0].filter, "DCTDecode");
    assert_eq!(b[1].draws[0].px, (2000, 1500));
}

#[test]
fn ai_notice_xmp_and_line() {
    let (app, ours) = run_build("ai-line", |_, o| o.ai = Some(AiNotice { lang: Lang::En, line: true }));
    compare("ai-line", &app, &ours);
    let xa = PdfDoc::open(app).unwrap().xmp().unwrap();
    let xb = PdfDoc::open(ours).unwrap().xmp().unwrap();
    assert_eq!(xa, xb, "XMP packet");
}

#[test]
fn ai_notice_korean() {
    let (app, ours) = run_build("ai-ko", |_, o| o.ai = Some(AiNotice { lang: Lang::Ko, line: true }));
    compare("ai-ko", &app, &ours);
    assert_eq!(PdfDoc::open(app).unwrap().xmp().unwrap(), PdfDoc::open(ours).unwrap().xmp().unwrap(), "XMP packet");
}

#[test]
fn ai_notice_merged_into_existing_xmp() {
    let (app, ours) = run_build("ai-merge", |_, o| o.ai = Some(AiNotice { lang: Lang::En, line: false }));
    compare("ai-merge", &app, &ours);
    let (xa, xb) = (PdfDoc::open(app).unwrap().xmp().unwrap(), PdfDoc::open(ours).unwrap().xmp().unwrap());
    if xa != xb {
        eprintln!("app:\n{xa}\nours:\n{xb}");
    }
    assert_eq!(xa, xb, "XMP packet");
}

fn page_op(name: &str, make: impl FnOnce(&PdfDoc) -> pages::PageEdit) {
    let all = scenarios();
    let s = scenario(&all, name);
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let edit = make(&doc);
    save_out(&format!("cmp-{name}.pdf"), &edit.bytes);
    compare(name, &fixture(&format!("ref/{name}.pdf")), &edit.bytes);
    // items follow their page
    let before = items(&s["items"]);
    let sizes: Vec<(f64, f64)> = (0..doc.page_count()).map(|i| doc.page_size_f64(i)).collect();
    let r = pages::remap_items(&before, &edit.plan, &sizes, |_| false);
    let after: Vec<Item> = items(&s["items_after"]);
    let app_plain: Vec<&Item> = after.iter().filter(|o| o.gan.is_none()).collect();
    assert_eq!(app_plain.len(), r.items.len(), "{name}: items kept");
    for (a, b) in app_plain.iter().zip(&r.items) {
        assert_eq!(a.id, b.id);
        assert_eq!(a.page, b.page, "{name} {}: page", a.id);
        for (x, y, k) in [(a.x, b.x, "x"), (a.y, b.y, "y"), (a.w, b.w, "w"), (a.h, b.h, "h"), (a.rot, b.rot, "rot")] {
            assert!((x - y).abs() < 1e-6, "{name} {}: {k} {x} vs {y}", a.id);
        }
    }
    // the seal across pages is laid again over the new page breaks
    let new_doc = PdfDoc::open(edit.bytes.clone()).unwrap();
    let new_sizes: Vec<(f64, f64)> = (0..new_doc.page_count()).map(|i| new_doc.page_size_f64(i)).collect();
    let mut n = 0;
    let pieces: Vec<Item> = r
        .gans
        .iter()
        .flat_map(|g| pages::gan_pieces(g, 240.0, 240.0, &new_sizes, || { n += 1; format!("n{n}") }))
        .collect();
    let app_gan: Vec<&Item> = after.iter().filter(|o| o.gan.is_some()).collect();
    assert_eq!(app_gan.len(), pieces.len(), "{name}: seal pieces");
    for (a, b) in app_gan.iter().zip(&pieces) {
        assert_eq!((a.page, a.gan.as_ref().unwrap().side), (b.page, b.gan.as_ref().unwrap().side));
        assert!((a.x - b.x).abs() < 1e-3 && (a.y - b.y).abs() < 1e-3 && (a.w - b.w).abs() < 1e-3 && (a.h - b.h).abs() < 1e-3, "{name}: seal piece {:?} vs {:?}", a, b);
    }
    // the title stays
    assert_eq!(new_doc.title().as_deref(), Some("Sample lease (made up)"));
}

#[test]
fn op_rotate() {
    page_op("op-rotate", |d| pages::rotate(d, 1).unwrap());
}
#[test]
fn op_move() {
    page_op("op-move", |d| pages::PageEdit { bytes: pages::apply(d, &pages::plan_move(3, 0, 2), None).unwrap(), plan: pages::plan_move(3, 0, 2) });
}
#[test]
fn op_delete() {
    page_op("op-delete", |d| pages::delete(d, &[1]).unwrap());
}
#[test]
fn op_insert_pdf() {
    let ext = PdfDoc::open(fixture("extra.pdf")).unwrap();
    page_op("op-pdf", |d| pages::insert_pdf(d, &ext).unwrap());
}
#[test]
fn op_images_one_a_page() {
    page_op("op-images1", |d| pages::insert_images(d, &[fixture("photo.jpg")]).unwrap());
}
#[test]
fn op_images_four_a_page() {
    let pics: Vec<Vec<u8>> = (1..=5).map(|n| fixture(&format!("receipt{n}.png"))).collect();
    page_op("op-images4", |d| pages::images_per_page(d, &pics, 4).unwrap());
    let _ = PlanStep::Ext { page: 0 };
}

/// Text stamps: sw-pdf's rasterizer against the page's canvas `renderText` with the same bundled fonts.
/// Reported, and held to: size within 3 px, and the inked pixels overlapping (IoU) at least 0.85.
#[test]
fn stamps_against_canvas() {
    let dir = root().join("../desktop/app/fonts");
    let Ok(meta) = std::fs::read(root().join("fixtures/pdf/ref/stamps.json")) else { return };
    if !dir.join("fonts.css").exists() {
        eprintln!("skipped: fonts not built");
        return;
    }
    let fonts = stamp::FontSet::from_dir(&dir).unwrap();
    let cases: Value = serde_json::from_slice(&meta).unwrap();
    for c in cases.as_array().unwrap() {
        let name = c["name"].as_str().unwrap();
        let app = image::load_from_memory(&fixture(&format!("ref/stamp-{name}.png"))).unwrap().to_rgba8();
        let ours = stamp::render_text(&fonts, c["text"].as_str().unwrap(), stamp::StampFont::from_key(c["font"].as_str().unwrap()), stamp::color(c["color"].as_str().unwrap()));
        ours.save(out_dir().join(format!("cmp-stamp-{name}.png"))).unwrap();
        let (dw, dh) = (app.width() as i64 - ours.width() as i64, app.height() as i64 - ours.height() as i64);
        let (mut both, mut either) = (0u64, 0u64);
        for y in 0..app.height().max(ours.height()) {
            for x in 0..app.width().max(ours.width()) {
                let a = x < app.width() && y < app.height() && app.get_pixel(x, y).0[3] > 128;
                let b = x < ours.width() && y < ours.height() && ours.get_pixel(x, y).0[3] > 128;
                both += (a && b) as u64;
                either += (a || b) as u64;
            }
        }
        let iou = both as f64 / either.max(1) as f64;
        eprintln!("stamp {name}: canvas {}x{}, ours {}x{} (Δ {dw}, {dh}), ink IoU {iou:.3}", app.width(), app.height(), ours.width(), ours.height());
        assert!(dw.abs() <= 3 && dh.abs() <= 3, "{name}: size");
        assert!(iou >= 0.85, "{name}: IoU {iou}");
    }
}
