//! Demo cases for paper round trips (spec §6.8), each in 5 photo variants: a lease whose deposit was changed
//! and stamped, a quote signed and sent back, a quote only blurred, an invoice whose account changed, a sealed
//! certificate checked from its fingerprint after the PDF was deleted, the right version among three, Library
//! search, and a batch of ID photos. All people, numbers and companies are made up.

use super::fixtures::{font, Rng};
use ab_glyph::{point, Font, PxScale, ScaleFont};
use image::{Rgba, RgbaImage};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;
use sw_match::diff::Decision;
use sw_match::ink::InkKind;
use sw_match::print::build_print;
use sw_match::roundtrip::{check_returned, Original, RoundTrip, Verdict};
use sw_ocr::OcrEngine;

pub const W: u32 = 1240;
pub const H: u32 = 1754;

fn draw(img: &mut RgbaImage, f: &ab_glyph::FontVec, text: &str, px: f32, x: f32, y: f32) {
    let sf = f.as_scaled(PxScale::from(px));
    let base = y + sf.ascent();
    let mut cx = x;
    let mut prev = None;
    for c in text.chars() {
        let id = sf.glyph_id(c);
        if let Some(p) = prev {
            cx += sf.kern(p, id);
        }
        if let Some(o) = f.outline_glyph(id.with_scale_and_position(PxScale::from(px), point(cx, base))) {
            let b = o.px_bounds();
            o.draw(|gx, gy, v| {
                let (px_, py_) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if px_ >= 0 && py_ >= 0 && (px_ as u32) < img.width() && (py_ as u32) < img.height() {
                    let p = img.get_pixel_mut(px_ as u32, py_ as u32);
                    for k in 0..3 {
                        p[k] = (p[k] as f32 * (1.0 - v) + 20.0 * v) as u8;
                    }
                }
            });
        }
        cx += sf.h_advance(id);
        prev = Some(id);
    }
}

pub fn page(lines: &[String]) -> RgbaImage {
    let f = font();
    let mut img = RgbaImage::from_pixel(W, H, Rgba([255, 255, 255, 255]));
    for (i, t) in lines.iter().enumerate() {
        draw(&mut img, &f, t, 32.0, 120.0, 150.0 + 90.0 * i as f32);
    }
    img
}

pub fn image_pdf(img: &RgbaImage) -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let rgb: Vec<u8> = img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut doc = Document::with_version("1.7");
    let im = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => img.width() as i64, "Height" => img.height() as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        rgb,
    ));
    let c = doc.add_object(Stream::new(dictionary! {}, b"q 595 0 0 842 0 0 cm /Im1 Do Q".to_vec()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c,
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => im } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

pub fn pen(img: &mut RgbaImage, x: f32, y: f32) {
    for t in 0..400 {
        let a = t as f32 / 400.0 * std::f32::consts::TAU * 2.0;
        let (px, py) = (x + 140.0 * (t as f32 / 400.0) + 25.0 * a.sin(), y + 30.0 * (a * 1.5).cos());
        for dy in -2..=2 {
            for dx in -2..=2 {
                let (u, v) = ((px as i32 + dx) as u32, (py as i32 + dy) as u32);
                if u < img.width() && v < img.height() {
                    img.put_pixel(u, v, Rgba([30, 40, 110, 255]));
                }
            }
        }
    }
}

pub fn stamp(img: &mut RgbaImage, cx: f32, cy: f32) {
    for y in (cy as u32).saturating_sub(60)..((cy as u32) + 60).min(img.height()) {
        for x in (cx as u32).saturating_sub(60)..((cx as u32) + 60).min(img.width()) {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if (d > 48.0 && d < 58.0) || d < 14.0 {
                img.put_pixel(x, y, Rgba([210, 35, 40, 255]));
            }
        }
    }
}

/// The five photo variants: tilt, blur, lighting, and (for 0 and 4) where the pen and stamp go.
#[derive(Clone, Copy, Debug)]
pub struct Variant {
    pub n: usize,
    pub deg: f32,
    pub sigma: f32,
    pub light: f32,
    pub q: u8,
    pub ink_dx: f32,
}

pub fn variants(seed: u64) -> Vec<Variant> {
    let mut r = Rng::new(seed);
    (0..5)
        .map(|n| match n {
            0 => Variant { n, deg: r.range(0.5, 2.0), sigma: 0.5, light: 1.0, q: 85, ink_dx: r.range(-120.0, 0.0) },
            1 => Variant { n, deg: r.range(4.0, 8.0), sigma: 0.5, light: 1.0, q: 85, ink_dx: 0.0 },
            2 => Variant { n, deg: 1.0, sigma: r.range(0.9, 1.5), light: 1.0, q: 60, ink_dx: 0.0 },
            3 => Variant { n, deg: 1.5, sigma: 0.6, light: r.range(0.65, 0.8), q: 80, ink_dx: 0.0 },
            _ => Variant { n, deg: 1.0, sigma: 0.5, light: 1.0, q: 85, ink_dx: r.range(-200.0, -60.0) },
        })
        .collect()
}

/// A phone photo of `img` under `v`: on a desk, turned, a lighting gradient, blurred, JPEG.
pub fn shoot(img: &RgbaImage, v: &Variant) -> RgbaImage {
    let m = 80;
    let desk = Rgba([110, 92, 76, 255]);
    let mut big = RgbaImage::from_pixel(img.width() + 2 * m, img.height() + 2 * m, desk);
    image::imageops::overlay(&mut big, img, m as i64, m as i64);
    let w = big.width() as f32;
    if v.light < 1.0 {
        for (x, _, p) in big.enumerate_pixels_mut() {
            let k = v.light + (1.0 - v.light) * (x as f32 / w);
            for c in 0..3 {
                p[c] = (p[c] as f32 * k) as u8;
            }
        }
    }
    use imageproc::geometric_transformations::{rotate_about_center, Border, Interpolation};
    let rot = rotate_about_center(&big, v.deg.to_radians(), Interpolation::Bilinear, Border::Constant(desk));
    let blurred = imageproc::filter::gaussian_blur_f32(&rot, v.sigma);
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, v.q).encode_image(&image::DynamicImage::ImageRgba8(blurred).to_rgb8()).unwrap();
    image::load_from_memory(&jpeg).unwrap().to_rgba8()
}

fn lines(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

const LEASE: &[&str] = &[
    "부동산 임대차 계약서",
    "임대인 김하늘 임차인 이도윤",
    "소재지 서울특별시 종로구 세종대로 12",
    "보증금 30,000,000원",
    "월세 500,000원 매월 25일 지급",
    "임차인은 계약 기간 중 해지할 수 있다",
    "계약일 2026년 11월 29일",
];
const QUOTE: &[&str] = &["견적서", "공급자 새벽상점 사업자등록번호 123-45-67891", "품목 욕실 타일 시공", "합계 4,200,000원", "납기 2026년 12월 20일", "위 금액으로 견적합니다"];
const CERT: &[&str] = &["재직 증명서", "성명 박서연", "주민등록번호 920315-2345678", "소속 새벽상점 디자인팀", "재직 기간 2022년 3월 2일부터 현재까지", "발급일 2026년 11월 29일"];
const BANKBOOK: &[&str] = &["한빛은행 보통예금 통장", "예금주 새벽상점", "사업자등록번호 123-45-67891", "계좌번호 110-234-567890"];
const INVOICE_NEW: &[&str] = &["청구서", "공급자 새벽상점 사업자등록번호 123-45-67891", "품목 욕실 타일 시공", "합계 4,200,000원", "입금계좌 새벽은행 333-444-555666"];

/// One case's outcome for the report.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Outcome {
    pub case: &'static str,
    pub variant: usize,
    pub pass: bool,
    pub verdict: String,
    pub changed: usize,
    pub needs_check: usize,
    pub ink: usize,
    pub ms: u128,
    pub note: String,
}

fn counts(rt: &RoundTrip) -> (usize, usize, usize) {
    let ch = rt.pages.iter().flat_map(|p| &p.changes);
    let changed = ch.clone().filter(|c| c.decision == Decision::Changed).count();
    let nc = ch.filter(|c| c.decision == Decision::NeedsCheck).count();
    (changed, nc, rt.pages.iter().map(|p| p.ink.len()).sum())
}

fn save_overlay(dir: &Path, name: &str, photo: &RgbaImage, rt: &RoundTrip) {
    let mut img = photo.clone();
    let mut boxq = |q: &sw_ocr::Quad, c: Rgba<u8>| {
        let xs = q.iter().map(|p| p[0]);
        let ys = q.iter().map(|p| p[1]);
        let (x0, x1) = (xs.clone().fold(f32::MAX, f32::min).max(0.0) as u32, xs.fold(f32::MIN, f32::max).max(0.0) as u32);
        let (y0, y1) = (ys.clone().fold(f32::MAX, f32::min).max(0.0) as u32, ys.fold(f32::MIN, f32::max).max(0.0) as u32);
        for t in 0..6 {
            for x in x0..=x1.min(img.width() - 1) {
                for y in [y0.saturating_sub(t), (y1 + t).min(img.height() - 1)] {
                    img.put_pixel(x, y, c);
                }
            }
            for y in y0..=y1.min(img.height() - 1) {
                for x in [x0.saturating_sub(t), (x1 + t).min(img.width() - 1)] {
                    img.put_pixel(x, y, c);
                }
            }
        }
    };
    for p in &rt.pages {
        for c in &p.changes {
            let col = match c.decision {
                Decision::Changed => Rgba([230, 30, 30, 255]),
                Decision::NeedsCheck => Rgba([240, 170, 0, 255]),
                _ => continue,
            };
            boxq(&c.box_seen, col);
        }
        for i in &p.ink {
            boxq(&i.box_seen, if i.kind == InkKind::Stamp { Rgba([200, 0, 160, 255]) } else { Rgba([20, 90, 230, 255]) });
        }
    }
    let small = image::imageops::resize(&img, 620, (620.0 * img.height() as f32 / img.width() as f32) as u32, image::imageops::FilterType::Triangle);
    let _ = small.save(dir.join(format!("{name}.png")));
}

fn save_small(dir: &Path, name: &str, img: &RgbaImage) {
    let small = image::imageops::resize(img, 620, (620.0 * img.height() as f32 / img.width() as f32) as u32, image::imageops::FilterType::Triangle);
    let _ = small.save(dir.join(format!("{name}.png")));
}

fn home(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sw-bench-roundtrip-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::env::set_var("PDFE_HOME_OVERRIDE", &d);
    d
}

/// The part of a number's ink box after its hyphen ("920315-2345678" → the "2345678" end), by character share.
fn back_part(q: &[[f32; 2]; 4], text: &str) -> [[f32; 2]; 4] {
    let n = text.chars().count().max(1) as f32;
    let k = text.chars().position(|c| c == '-').map(|i| (i + 1) as f32 / n).unwrap_or(0.5);
    let lerp = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    [lerp(q[0], q[1], k), q[1], q[2], lerp(q[3], q[2], k)]
}

/// With `SW_RT_EXPLAIN=1`, every reported line of a case (what was printed, what was read, the score).
fn explain(case: &str, variant: usize, rt: &sw_match::roundtrip::RoundTrip) {
    if std::env::var_os("SW_RT_EXPLAIN").is_none() {
        return;
    }
    for p in &rt.pages {
        for c in &p.changes {
            eprintln!("{case} v{variant}: {:?} {:?} → {:?} lr {:?} quality {:?}", c.decision, c.orig_text, c.seen_text, c.lr, p.quality);
        }
    }
}

/// Run every case in every variant; write images for the report into `out_dir`.
pub fn run_cases<E: OcrEngine + sw_match::diff::Scorer>(e: &E, seed: u64, out_dir: &Path) -> Vec<Outcome> {
    std::fs::create_dir_all(out_dir).ok();
    let mut out = Vec::new();
    let orig = |l: &[String]| {
        let pdf = image_pdf(&page(l));
        Original { print: build_print(&pdf, e).unwrap(), pdf: Some(pdf) }
    };
    let lease = orig(&lines(LEASE));
    let quote = orig(&lines(QUOTE));
    for v in variants(seed) {
        let first = v.n == 0;
        // S-C1: deposit changed, stamped and signed
        {
            let mut l = lines(LEASE);
            l[3] = "보증금 38,000,000원".into();
            let mut img = page(&l);
            pen(&mut img, 760.0 + v.ink_dx, 1480.0);
            stamp(&mut img, 1050.0 + v.ink_dx, 1520.0);
            let ph = shoot(&img, &v);
            let t = Instant::now();
            let rt = check_returned(e, e, std::slice::from_ref(&lease), &[ph.clone()], None).unwrap();
            let (c, n, ink) = counts(&rt);
            // caught = "changed", or "needs a look" (never "same"): the anti-goal is calling the edit unchanged
            let amount = rt.pages[0].changes.iter().any(|x| matches!(x.decision, Decision::Changed | Decision::NeedsCheck) && x.orig_text.contains("30,000,000"));
            if first {
                save_small(out_dir, "s-c1-original", &page(&lines(LEASE)));
                save_overlay(out_dir, "s-c1-result", &ph, &rt);
            }
            out.push(Outcome { case: "S-C1", variant: v.n, pass: matches!(rt.verdict, Verdict::Changed | Verdict::NeedsCheck) && amount && ink >= 1, verdict: format!("{:?}", rt.verdict), changed: c, needs_check: n, ink, ms: t.elapsed().as_millis(), note: "보증금 30,000,000 → 38,000,000 + 도장·서명".into() });
        }
        // S-C2: quote signed only
        {
            let mut img = page(&lines(QUOTE));
            pen(&mut img, 760.0 + v.ink_dx, 1450.0);
            let ph = shoot(&img, &v);
            let t = Instant::now();
            let rt = check_returned(e, e, std::slice::from_ref(&quote), &[ph.clone()], None).unwrap();
            let (c, n, ink) = counts(&rt);
            if first {
                save_overlay(out_dir, "s-c2-result", &ph, &rt);
            }
            out.push(Outcome { case: "S-C2", variant: v.n, pass: c == 0 && ink >= 1 && n <= 1, verdict: format!("{:?}", rt.verdict), changed: c, needs_check: n, ink, ms: t.elapsed().as_millis(), note: "서명만 더함".into() });
        }
        // S-C2b: quote only blurred / photographed
        {
            let ph = shoot(&page(&lines(QUOTE)), &Variant { sigma: v.sigma + 0.6, q: 55, ..v });
            let t = Instant::now();
            let rt = check_returned(e, e, std::slice::from_ref(&quote), &[ph.clone()], None).unwrap();
            let (c, n, ink) = counts(&rt);
            explain("S-C2b", v.n, &rt);
            if first {
                save_overlay(out_dir, "s-c2b-result", &ph, &rt);
            }
            // never "changed"; a line or two to look at is fair when the app also asks for a sharper photo
            let retake = rt.pages.iter().any(|p| p.quality.retake);
            out.push(Outcome { case: "S-C2b", variant: v.n, pass: c == 0 && ink == 0 && (n <= 1 || retake), verdict: format!("{:?}", rt.verdict), changed: c, needs_check: n, ink, ms: t.elapsed().as_millis(), note: "흐림·압축만, 고친 것 없음".into() });
        }
        // S-C3: invoice account changed
        {
            let h = home(&format!("c3-{}", v.n));
            let mut ix = sw_index::search::Index::open(&h).unwrap();
            let read = |img: &RgbaImage| sw_ocr::pipeline::Pipeline::new(e, Default::default()).run_photo(img, &|_, _| vec![]).ok().and_then(|r| match r {
                sw_ocr::pipeline::PageResult::Read { text, .. } => Some(text),
                _ => None,
            });
            let t = Instant::now();
            let bb = read(&shoot(&page(&lines(BANKBOOK)), &v)).unwrap_or_default();
            let f = sw_index::fields::extract_fields(&bb, ix.key());
            ix.add_fields("bankbook", f, "2026-06-15T09:00:00Z").unwrap();
            let inv_photo = shoot(&page(&lines(INVOICE_NEW)), &v);
            let inv = read(&inv_photo).unwrap_or_default();
            let fi = sw_index::fields::extract_fields(&inv, ix.key());
            ix.add_fields("invoice", fi.clone(), "2026-11-29T09:00:00Z").unwrap();
            let w = sw_match::account::check_accounts(&ix, "invoice", &fi);
            if first {
                save_small(out_dir, "s-c3-invoice", &inv_photo);
            }
            let note = w.first().map(sw_match::account::message).unwrap_or_else(|| "경고 없음".into());
            out.push(Outcome { case: "S-C3", variant: v.n, pass: w.len() == 1 && w[0].last4_now == "5666" && w[0].last4_before == "7890", verdict: format!("{} warning(s)", w.len()), changed: 0, needs_check: 0, ink: 0, ms: t.elapsed().as_millis(), note });
        }
        // S-C7: sealed certificate, PDF deleted, checked from the device record only
        {
            let h = home(&format!("c7-{}", v.n));
            let pdf = image_pdf(&page(&lines(CERT)));
            let print = build_print(&pdf, e).unwrap();
            let k = sw_index::index_key(&h).unwrap();
            sw_match::records::save_record(&h, &k, &print).unwrap();
            drop(pdf);
            let recs: Vec<_> = sw_match::records::load_records(&h, &k).into_iter().flatten().collect();
            let ph = shoot(&page(&lines(CERT)), &Variant { sigma: v.sigma + 0.3, ..v });
            let t = Instant::now();
            let rt = check_returned(e, e, &[Original { print: recs[0].clone(), pdf: None }], &[ph.clone()], Some(&k)).unwrap();
            let (c, n, ink) = counts(&rt);
            if first {
                save_overlay(out_dir, "s-c7-result", &ph, &rt);
            }
            out.push(Outcome { case: "S-C7", variant: v.n, pass: c == 0 && n <= 1 && !rt.ink_checked && rt.verdict != Verdict::NoMatch, verdict: format!("{:?}", rt.verdict), changed: c, needs_check: n, ink, ms: t.elapsed().as_millis(), note: "원본 PDF 없이 기기 지문으로 대조 (주민번호는 해시로만 비교)".into() });
        }
        // S-C8: which of three versions
        {
            let mut v1 = lines(LEASE);
            v1[3] = "보증금 20,000,000원".into();
            let mut v2 = lines(LEASE);
            v2[6] = "계약일 2026년 11월 15일".into();
            let originals = [orig(&v1), orig(&v2), lease.clone()];
            let ph = shoot(&page(&lines(LEASE)), &v);
            let t = Instant::now();
            let rt = check_returned(e, e, &originals, &[ph], None).unwrap();
            let (c, n, ink) = counts(&rt);
            let picked = rt.pages[0].original_doc;
            out.push(Outcome { case: "S-C8", variant: v.n, pass: picked == Some(2) && c == 0, verdict: format!("{:?} (판 {:?})", rt.verdict, picked.map(|d| d + 1)), changed: c, needs_check: n, ink, ms: t.elapsed().as_millis(), note: "1차·2차·최종 가운데 최종본 스캔".into() });
        }
        // S-C11: search over 20 documents, 8 of them photos
        {
            let h = home(&format!("c11-{}", v.n));
            let mut ix = sw_index::search::Index::open(&h).unwrap();
            let t = Instant::now();
            let mut r = Rng::new(seed * 31 + v.n as u64);
            let docs: Vec<Vec<String>> = (0..20)
                .map(|i| match i {
                    0 => lines(LEASE),
                    1 => lines(CERT),
                    _ => vec![format!("문서 {i}"), format!("내용 {} 번", r.digits(5)), "참고 자료".into()],
                })
                .collect();
            for (i, d) in docs.iter().enumerate() {
                let text = if i < 8 {
                    let ph = shoot(&page(d), &v);
                    sw_ocr::pipeline::Pipeline::new(e, Default::default())
                        .run_photo(&ph, &|_, _| vec![])
                        .ok()
                        .and_then(|x| match x {
                            sw_ocr::pipeline::PageResult::Read { text, .. } => Some(text),
                            _ => None,
                        })
                        .unwrap_or_default()
                } else {
                    let mut t = sw_model::PageText::default();
                    for (k, l) in d.iter().enumerate() {
                        if k > 0 {
                            t.push_char('\n', None);
                        }
                        for c in l.chars() {
                            t.push_char(c, None);
                        }
                    }
                    t
                };
                let src = if i < 8 { sw_index::search::Source::Ocr } else { sw_index::search::Source::TextLayer };
                ix.add_page(&format!("doc{i}"), 0, src, &text, "s").unwrap();
            }
            let q = |s: &str| ix.search(s, 10).iter().map(|h| h.doc_id.clone()).collect::<Vec<_>>();
            let (a, b, c_, d) = (q("보증금"), q("ㄱㅎㄴ"), q("920315-2345678"), q("920315"));
            let pass = a.contains(&"doc0".to_string()) && b.contains(&"doc0".to_string()) && c_ == vec!["doc1".to_string()] && d.is_empty();
            out.push(Outcome { case: "S-C11", variant: v.n, pass, verdict: format!("보증금 {:?} / ㄱㅎㄴ {:?} / 주민번호 전체 {:?} / 앞 6자리 {:?}", a, b, c_, d), changed: 0, needs_check: 0, ink: 0, ms: t.elapsed().as_millis(), note: "20개 문서(8개 사진)".into() });
        }
        // S-C4: ten ID card photos, the registration number read in the preset field
        {
            let set: Vec<_> = super::fixtures::photo_set(seed + v.n as u64).into_iter().filter(|f| f.kind == super::fixtures::Kind::IdCard || f.kind == super::fixtures::Kind::License).take(10).collect();
            let t = Instant::now();
            let mut ok = 0;
            for f in &set {
                let kind = if f.kind == super::fixtures::Kind::IdCard { sw_ocr::presets::DocKind::Id } else { sw_ocr::presets::DocKind::License };
                let p = sw_ocr::pipeline::Pipeline::new(e, sw_ocr::pipeline::PipelineOptions { kind, ..Default::default() });
                // the spec's claim: the back seven digits are covered (≥ 98% of their ink under the cover box the
                // app would draw over the personal number it found)
                let target = f.targets.iter().find(|t| t.what == "rrn").unwrap();
                let back = back_part(&target.quad, &target.text);
                if let Ok(sw_ocr::pipeline::PageResult::Read { text, .. }) = p.run_photo(&f.image, &|_, _| vec![]) {
                    let best = sw_index::pii::pii_spans(&text.text)
                        .into_iter()
                        .filter(|(_, k)| *k == sw_index::pii::PiiKind::Rrn)
                        .map(|(r, _)| {
                            let qs: Vec<_> = text.quads(text.char_index(r.start)..text.char_index(r.end)).into_iter().map(|c| c.quad).collect();
                            if qs.is_empty() { 0.0 } else { super::score::coverage(&back, super::score::cover_box_ocr(&qs)) }
                        })
                        .fold(0.0f32, f32::max);
                    if best >= 0.98 {
                        ok += 1;
                    } else if std::env::var_os("SW_RT_EXPLAIN").is_some() {
                        let found: Vec<_> = sw_index::pii::pii_spans(&text.text).into_iter().map(|(r, k)| (k, text.text[r].to_string())).collect();
                        eprintln!("S-C4 v{}: {} back digits {:.3} covered; personal numbers found {:?}; text {:?}", v.n, f.name, best, found, text.text);
                    }
                }
            }
            out.push(Outcome { case: "S-C4", variant: v.n, pass: ok == set.len(), verdict: format!("{ok}/{} 뒷자리 가림", set.len()), changed: 0, needs_check: 0, ink: 0, ms: t.elapsed().as_millis(), note: "신분증·면허증 사진 묶음 (뒷자리 가림)".into() });
        }
    }
    out
}

/// Summary table (Markdown) and JSON for `bench/out/rust/roundtrip.json`.
pub fn report(outs: &[Outcome]) -> (String, Value) {
    let mut md = String::from("| case | variants passed | changed (sum) | needs check (max per case) | ink (sum) | ms p50 | note |\n|---|---|---|---|---|---|---|\n");
    let mut cases: Vec<&str> = outs.iter().map(|o| o.case).collect();
    cases.dedup();
    let mut seen = std::collections::BTreeSet::new();
    for c in cases {
        if !seen.insert(c) {
            continue;
        }
        let rows: Vec<&Outcome> = outs.iter().filter(|o| o.case == c).collect();
        let mut ms: Vec<u128> = rows.iter().map(|o| o.ms).collect();
        ms.sort();
        md.push_str(&format!(
            "| {c} | {}/{} | {} | {} | {} | {} | {} |\n",
            rows.iter().filter(|o| o.pass).count(),
            rows.len(),
            rows.iter().map(|o| o.changed).sum::<usize>(),
            rows.iter().map(|o| o.needs_check).max().unwrap_or(0),
            rows.iter().map(|o| o.ink).sum::<usize>(),
            ms.get(ms.len() / 2).copied().unwrap_or(0),
            rows[0].note
        ));
    }
    let passed = outs.iter().filter(|o| o.pass).count();
    md.push_str(&format!("\n**{passed}/{} cases passed.**\n", outs.len()));
    (md, json!(outs))
}
