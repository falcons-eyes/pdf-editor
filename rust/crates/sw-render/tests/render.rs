//! Renders, fingerprints and hidden text findings compared with the current app's pdf.js (3.11.174, the same
//! packed CMaps and standard fonts as web/vendor/pdfjs), whose results are in rust/fixtures/render/pdfjs/
//! (page images at scale 1) and pdfjs-expected.json (fp and scanHiddenText output, made in headless Chromium).

use image::{GrayImage, RgbaImage};
use std::path::PathBuf;
use sw_render::{prints_match, CoverBox, CoverColor, PageFingerprint, RenderDoc};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pdf_path(stem: &str) -> PathBuf {
    let own = root().join("fixtures/render").join(format!("{stem}.pdf"));
    if own.exists() {
        own
    } else {
        root().join("../desktop/test/fixtures/hidden-text").join(format!("{stem}.pdf"))
    }
}

fn open(stem: &str) -> RenderDoc {
    RenderDoc::open(std::fs::read(pdf_path(stem)).unwrap()).unwrap()
}

fn expected() -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(root().join("fixtures/render/pdfjs-expected.json")).unwrap()).unwrap()
}

fn luma(img: &RgbaImage) -> GrayImage {
    image::DynamicImage::ImageRgba8(img.clone()).to_luma8()
}

/// Box-downscale by `k` (averages away anti-aliasing and sub-pixel glyph placement).
fn shrink(g: &GrayImage, k: u32) -> GrayImage {
    let (w, h) = (g.width() / k, g.height() / k);
    GrayImage::from_fn(w, h, |x, y| {
        let mut s = 0u32;
        for dy in 0..k {
            for dx in 0..k {
                s += g.get_pixel(x * k + dx, y * k + dy).0[0] as u32;
            }
        }
        image::Luma([(s / (k * k)) as u8])
    })
}

struct Sim {
    mean_abs: f64,
    exact16: f64,
    coarse: f64,
}

/// mean absolute luma difference, share of pixels within 16 levels, and share within 16 after a 4x box shrink.
fn similarity(a: &RgbaImage, b: &RgbaImage) -> Sim {
    let (la, lb) = (luma(a), luma(b));
    let n = (la.width() * la.height()) as f64;
    let mut sum = 0.0;
    let mut ok = 0.0;
    for (p, q) in la.pixels().zip(lb.pixels()) {
        let d = (p.0[0] as f64 - q.0[0] as f64).abs();
        sum += d;
        if d <= 16.0 {
            ok += 1.0;
        }
    }
    let (sa, sb) = (shrink(&la, 4), shrink(&lb, 4));
    let m = (sa.width() * sa.height()) as f64;
    let coarse = sa.pixels().zip(sb.pixels()).filter(|(p, q)| (p.0[0] as i32 - q.0[0] as i32).abs() <= 16).count() as f64 / m;
    Sim { mean_abs: sum / n, exact16: ok / n, coarse }
}

#[test]
fn renders_like_pdfjs() {
    let dir = root().join("fixtures/render/pdfjs");
    let mut names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    names.sort();
    let mut bad = Vec::new();
    println!("{:<28} {:>9} {:>9} {:>9} {:>9}", "page (scale 1)", "size", "meanAbs", "px<=16", "4x<=16");
    for path in names {
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let (doc_stem, page) = stem.rsplit_once("-p").unwrap();
        let page: usize = page.parse().unwrap();
        if doc_stem == "korean-cid-noembed" && !sw_render::fonts::cjk_font_available(sw_render::CjkStyle::Sans) {
            println!("{stem:<28} skipped: no system Korean font");
            continue;
        }
        let reference = image::open(&path).unwrap().to_rgba8();
        let ours = open(doc_stem).render(page - 1, 1.0).unwrap();
        assert_eq!((ours.width(), ours.height()), (reference.width(), reference.height()), "{stem}: size");
        let s = similarity(&ours, &reference);
        println!("{:<28} {:>4}x{:<4} {:>9.2} {:>8.2}% {:>8.2}%", stem, ours.width(), ours.height(), s.mean_abs, s.exact16 * 100.0, s.coarse * 100.0);
        if s.coarse < 0.98 || s.mean_abs > 4.0 {
            bad.push(stem);
        }
    }
    assert!(bad.is_empty(), "renders differ from pdf.js: {bad:?}");
}

#[test]
fn fingerprints_match_pdfjs() {
    for (stem, want) in expected().as_object().unwrap() {
        let want: PageFingerprint = serde_json::from_value(want["fp"].clone()).unwrap();
        let got = open(stem).fingerprint();
        assert_eq!(got, want, "{stem}");
        assert!(prints_match(&want, &got));
    }
}

#[test]
fn hidden_text_matches_pdfjs_exactly() {
    for (stem, want) in expected().as_object().unwrap() {
        let got = serde_json::to_value(open(stem).hidden_text()).unwrap();
        assert_eq!(got, want["hidden"], "{stem}");
    }
}

#[test]
fn korean_text_runs() {
    let doc = open("korean-embedded");
    let runs = doc.text_runs(0).unwrap();
    let texts: Vec<&str> = runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts[0], "용역 계약서");
    assert!(texts.contains(&"제3조 (대금) 금 삼백만 원정 (₩3,000,000), 부가가치세 별도."));
    let title = &runs[0];
    assert_eq!(title.size.round(), 24.0);
    assert_eq!(title.mode, 0);
    assert_eq!(title.fill, Some([0, 0, 0]));
    // baseline at y = 760, one font size tall, starts at x = 60
    assert!((title.bbox[0] - 60.0).abs() < 0.01 && (title.bbox[1] - 760.0).abs() < 0.01 && (title.bbox[3] - 784.0).abs() < 0.01);
    // view space: top-left origin on an 841.89 pt page
    assert!((title.view_bbox[1] - (841.89 - 784.0)).abs() < 0.01);
    assert!(runs.iter().all(|r| r.unmapped == 0));
    let text = doc.page_text(0).unwrap();
    assert!(text.starts_with("용역 계약서\n갑: 주식회사 한빛테스트 (가상의 회사)\n을: 김민수"), "{text}");
    assert_eq!(text.lines().count(), 7);

    // fonts the PDF only names (HYGoThic-Medium / UniKS-UCS2-H, HYSMyeongJo-Medium / UniKS-UTF16-H, KSC-EUC-H)
    let runs = open("korean-cid-noembed").text_runs(0).unwrap();
    let texts: Vec<&str> = runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(texts, ["납품 확인서", "납품처: 가나다 상사 (가상의 회사)  담당: 이서연", "위 물품을 정히 납품하였음을 확인합니다.", "품목: 사무용 의자 4개, 책상 2개 (2026년 11월)", "한글 확인"]);
}

#[test]
fn latin_runs_modes_and_colours() {
    let runs = open("latin").text_runs(0).unwrap();
    let find = |t: &str| runs.iter().find(|r| r.text.starts_with(t)).unwrap_or_else(|| panic!("no run {t}"));
    assert_eq!(find("Invoice").fill, Some([26, 51, 153]));
    let outlined = find("Outlined");
    assert_eq!((outlined.mode, outlined.stroke), (2, Some([51, 26, 0])));
    assert_eq!(find("Left").text, "Left Right after a TJ gap");
    assert_eq!(runs.len(), 10);
}

#[test]
fn rotated_pages_and_view_space() {
    let doc = open("rotated");
    assert_eq!(doc.page_sizes().iter().map(|(w, h)| (w.round(), h.round())).collect::<Vec<_>>(), [(842.0, 595.0), (790.0, 490.0), (842.0, 595.0)]);
    let img = doc.render(0, 1.0).unwrap();
    assert_eq!((img.width(), img.height()), (842, 596));
    // Rotate 90: the red box drawn at the bottom left (30..110, 30..70) shows at the top left
    let px = img.get_pixel(50, 70).0;
    assert!(px[0] > 200 && px[1] < 120, "{px:?}");
}

#[test]
fn scan_page_text_layer() {
    let doc = open("scan");
    let runs = doc.text_runs(0).unwrap();
    assert_eq!(runs.len(), 6);
    assert!(runs.iter().all(|r| r.mode == 3));
    let f = &doc.hidden_text().findings;
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].kind.as_str(), "scan");
}

#[test]
fn thumbnails_and_cache() {
    let doc = open("korean-embedded");
    let t = doc.thumbnails(&[0, 1], 208);
    let t0 = t[0].as_ref().unwrap();
    assert_eq!(t0.width(), 208);
    assert_eq!(t0.height(), (208.0f64 * 841.89 / 595.28).ceil() as u32);
    let cache = sw_render::PageCache::new(8 << 20);
    let id = sw_render::doc_key(&std::fs::read(pdf_path("korean-embedded")).unwrap());
    let a = cache.render(&doc, id, 0, 300).unwrap();
    let b = cache.render(&doc, id, 0, 300).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));
    assert!(cache.closest(id, 0, 1200).is_some());
}

#[test]
fn picture_at_200_dpi_with_cover() {
    let doc = open("latin");
    let cover = CoverBox { x: 50.0, y: 40.0, w: 300.0, h: 40.0, rot: 0.0, color: CoverColor::Black };
    let img = doc.page_picture(0, &[cover]).unwrap();
    let s = 200.0 / 72.0;
    assert_eq!((img.width(), img.height()), ((595.28f64 * s).ceil() as u32, (841.89f64 * s).ceil() as u32));
    // inside the box: black; the title text under it is gone
    for (x, y) in [(60.0, 45.0), (200.0, 60.0), (349.0, 79.0)] {
        let p = img.get_pixel((x * s) as u32, (y * s) as u32).0;
        assert!(p[0] < 10 && p[1] < 10 && p[2] < 10, "{x},{y}: {p:?}");
    }
    let jpg = sw_render::encode_jpeg(&img, 90).unwrap();
    assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
    // a huge page is capped at 16 Mpx
    assert!(sw_render::picture_scale(3000.0, 3000.0) * sw_render::picture_scale(3000.0, 3000.0) * 9e6 <= 16e6 + 1.0);
}

#[test]
fn pictures_on_several_threads_match_one_by_one() {
    let doc = open("latin");
    let n = doc.page_count();
    let cover = [CoverBox { x: 50.0, y: 40.0, w: 300.0, h: 40.0, rot: 10.0, color: CoverColor::White }];
    // each page twice, so pages really are drawn side by side, with and without a box
    let jobs: Vec<(usize, &[CoverBox])> = (0..n).flat_map(|i| [(i, &[][..]), (i, &cover[..])]).collect();
    for threads in [1, 3] {
        let many = doc.page_pictures(&jobs, threads);
        let jpegs = doc.page_pictures_jpeg(&jobs, 90, threads);
        assert_eq!((many.len(), jpegs.len()), (jobs.len(), jobs.len()));
        for (k, &(i, c)) in jobs.iter().enumerate() {
            let one = doc.page_picture(i, c).unwrap();
            let got = many[k].as_ref().unwrap();
            assert!(got.as_raw() == one.as_raw(), "page {i} job {k} ({threads} threads): pixels differ");
            let dec = image::load_from_memory(jpegs[k].as_ref().unwrap()).unwrap().to_rgba8();
            assert_eq!(dec.dimensions(), one.dimensions());
        }
    }
    let tf = doc.text_free_jpegs(&(0..n).collect::<Vec<_>>(), 90);
    assert_eq!(tf.len(), n);
    assert!(tf.iter().all(|j| j.as_ref().map(|j| j.starts_with(&[0xFF, 0xD8])).unwrap_or(false)));
    assert!(matches!(doc.page_pictures_jpeg(&[(n + 5, &[][..])], 90, 0)[0], Err(sw_render::Error::PageOutOfRange { .. })));
}
