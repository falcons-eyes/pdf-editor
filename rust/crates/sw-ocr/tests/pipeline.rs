mod common;
use common::*;
use lopdf::{dictionary, Document, Object, Stream};
use std::sync::atomic::{AtomicBool, Ordering};
use sw_ocr::field::spec;
use sw_ocr::pipeline::{find_words, Candidate, PageResult, Pipeline, PipelineOptions};
use sw_ocr::presets::DocKind;
use sw_ocr::{Error, FieldRead, FieldRequest, OcrEngine, OcrPage, OcrRequest};

/// Page 1: real text from top to bottom; pages 2 and 3: the same scanned payslip (a 900×1270 photo filling A4).
fn three_page_pdf() -> Vec<u8> {
    let (scan, _) = page(900, 1270, 24.0);
    let rgb: Vec<u8> = scan.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut doc = Document::with_version("1.7");
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let img = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 900, "Height" => 1270, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        rgb,
    ));
    let pages = doc.new_object_id();
    let mut kids = Vec::new();
    let text: String = (0..30).map(|i| format!("BT /F1 12 Tf 72 {} Td (Line {i} of the cover letter) Tj ET\n", 800 - i * 25)).collect();
    for content in [text.as_str(), "q 595 0 0 842 0 0 cm /Im1 Do Q", "q 595 0 0 842 0 0 cm /Im1 Do Q"] {
        let c = doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
        kids.push(Object::from(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font }, "XObject" => dictionary! { "Im1" => img } },
        })));
    }
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 3 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// One A4 page of real text with the payslip scan pasted in at a quarter of the page (300×420 pt).
fn text_and_photo_pdf() -> Vec<u8> {
    let (scan, _) = page(900, 1270, 24.0);
    let rgb: Vec<u8> = scan.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut doc = Document::with_version("1.7");
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let img = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 900, "Height" => 1270, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        rgb,
    ));
    let mut content: String = (0..30).map(|i| format!("BT /F1 10 Tf 40 {} Td (Form line {i}) Tj ET\n", 800 - i * 25)).collect();
    content.push_str("q 300 0 0 420 260 300 cm /Im1 Do Q");
    let c = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let pages = doc.new_object_id();
    let pg = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font }, "XObject" => dictionary! { "Im1" => img } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![pg.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// Candidates: the registration number's region, found in the page text, on page 2 only (index 1).
fn rrn_on_page_2(i: usize, t: &sw_model::PageText) -> Vec<Candidate> {
    if i != 1 {
        return vec![];
    }
    let Some(b) = t.text.find("900101") else { return vec![] };
    let s = t.char_index(b);
    let qs: Vec<_> = t.quads(s..s + 14).into_iter().map(|c| c.quad).collect();
    if qs.is_empty() {
        return vec![];
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for q in &qs {
        for p in q {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
    }
    vec![Candidate { page: i, region: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], spec: spec("rrn").unwrap() }]
}

#[cfg(feature = "paddle")]
fn paddle() -> sw_ocr::paddle::PaddleEngine {
    use sw_ocr::paddle::models::ModelFiles;
    sw_ocr::paddle::PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), Default::default()).unwrap()
}

#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn text_pages_skip_and_layouts_carry_over() {
    let e = paddle();
    let p = Pipeline::new(&e, PipelineOptions::default());
    let res = p.run_pdf(&three_page_pdf(), &rrn_on_page_2, &|_, _| {}, &AtomicBool::new(false)).unwrap();
    assert!(matches!(res[0], PageResult::HasText { .. }), "{:?}", res[0]);
    for (i, r) in res.iter().enumerate().skip(1) {
        let PageResult::Read { text, .. } = r else { panic!("page {i}: {r:?}") };
        assert!(text.text.contains("900101-1234567"), "page {i}: {}", text.text);
    }
    let PageResult::Read { fields, .. } = &res[2] else { unreachable!() };
    assert!(fields.iter().any(|(_, f)| f.text.as_deref() == Some("900101-1234567")), "{fields:?}");
}

#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn sideways_photo_is_rotated() {
    let (img, _) = page(1400, 900, 36.0);
    let img = imageproc::geometric_transformations::rotate90(&img);
    let e = paddle();
    let p = Pipeline::new(&e, PipelineOptions { kind: DocKind::Other, ..PipelineOptions::default() });
    let PageResult::Read { text, .. } = p.run_photo(&img, &|_, _| vec![]).unwrap() else { panic!() };
    assert!(text.text.contains("900101-1234567"), "{}", text.text);
}

#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn photo_on_a_text_page_is_read() {
    let e = paddle();
    let p = Pipeline::new(&e, PipelineOptions::default());
    let res = p.run_pdf(&text_and_photo_pdf(), &|_, _| vec![], &|_, _| {}, &AtomicBool::new(false)).unwrap();
    let PageResult::HasText { images } = &res[0] else { panic!("{:?}", res[0]) };
    assert_eq!(images.len(), 1);
    assert!(images[0].text.text.contains("900101-1234567"), "{}", images[0].text.text);
    // boxes are in page points, inside the photo's place (x 260..560, y 122..542)
    for b in images[0].text.boxes.iter().flatten() {
        for p in b.quad {
            assert!(p[0] > 255.0 && p[0] < 565.0 && p[1] > 117.0 && p[1] < 547.0, "{p:?}");
        }
    }
}

#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn sideways_photo_reads_in_order() {
    let (img, _) = page(1400, 900, 36.0);
    for img in [imageproc::geometric_transformations::rotate90(&img), imageproc::geometric_transformations::rotate180(&img)] {
        let e = paddle();
        let p = Pipeline::new(&e, PipelineOptions::default());
        let PageResult::Read { text, .. } = p.run_photo(&img, &|_, _| vec![]).unwrap() else { panic!() };
        let c = cer(&PAGE_LINES.join("\n"), &text.text);
        assert!(c <= 0.05, "CER {c}: {}", text.text);
    }
}

#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn portrait_card_is_read() {
    let (c, _) = card();
    let c = imageproc::geometric_transformations::rotate90(&c); // held upright: 540×856
    let desk = image::Rgba([96, 78, 64, 255]);
    let mut img = image::RgbaImage::from_pixel(1200, 1500, desk);
    image::imageops::overlay(&mut img, &c, 330, 320);
    let e = paddle();
    let p = Pipeline::new(&e, PipelineOptions { kind: DocKind::Id, ..PipelineOptions::default() });
    let PageResult::Read { fields, rough, .. } = p.run_photo(&img, &|_, _| vec![]).unwrap() else { panic!() };
    assert!(!rough);
    assert!(fields.iter().any(|(_, f)| f.text.as_deref() == Some("900101-1234567")), "{fields:?}");
}

/// A form scanned light: grey ink (#8a8a8a) on off-white (#fafafa), 11 pt at 200 dpi, saved as JPEG quality 70.
/// Paddle reads the card number with one space lost ("4111 1111 11111111"), which the page's card pattern turns
/// down; after the number re-reads it must come out in one shape.
#[cfg(feature = "paddle")]
#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn light_jpeg_scan_gives_the_card_number_one_shape() {
    let (dpi, pt) = (200.0f32, 11.0f32);
    let (w, h, px) = ((8.27 * dpi).round() as u32, (11.69 * dpi).round() as u32, (pt * dpi / 72.0).round());
    let lines = ["주민등록번호 900101-1234567", "휴대폰 010-1234-5678", "사무실 전화 02-345-6789", "이메일 kim.minsu@example.co.kr", "입금 계좌번호 110-123-456789", "카드번호 4111 1111 1111 1111", "메모 다음 주 화요일까지 회신 부탁드립니다."];
    let f = font();
    let mut img = white(w, h);
    for (i, l) in lines.iter().enumerate() {
        draw(&mut img, &f, l, px, w as f32 * 0.12, h as f32 * 0.18 + i as f32 * px * 2.2 - px);
    }
    for p in img.pixels_mut() {
        let v = (0x8a as f32 + (0xfa - 0x8a) as f32 * p[0] as f32 / 255.0).round() as u8;
        *p = image::Rgba([v, v, v, 255]);
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 70).encode_image(&image::DynamicImage::ImageRgba8(img).to_rgb8()).unwrap();
    let img = image::load_from_memory(&jpeg).unwrap().to_rgba8();
    let e = paddle();
    let p = Pipeline::new(&e, PipelineOptions::default());
    let PageResult::Read { text, fields, .. } = p.run_photo(&img, &|_, t| sw_ocr::numbers::number_candidates(t)).unwrap() else { panic!() };
    let text = sw_ocr::numbers::splice_fields(&text, &fields).text;
    // the page's pattern: four groups of four with the same separator (a space, a dash or none) between them
    let one_shape = regex::Regex::new(r"4111 1111 1111 1111|4111-1111-1111-1111|4111111111111111").unwrap();
    assert!(one_shape.is_match(&text), "{text}");
}

#[test]
fn rereads_stay_bounded() {
    use sw_ocr::pipeline::capped_scale;
    assert_eq!(capped_scale((595.0, 842.0), 3.0, 40e6), 3.0);
    let s = capped_scale((2480.0, 3508.0), 3.0, 40e6);
    assert!(s < 3.0 && (2480.0 * s) as f64 * (3508.0 * s) as f64 <= 40e6 * 1.01, "{s}");
}

/// Reads nothing; every field read fails.
struct FieldFails;
impl OcrEngine for FieldFails {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        Ok(OcrPage { width: req.image.width(), height: req.image.height(), lines: vec![], engine: "stub" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Err(Error::EngineUnavailable("stub".into()))
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

#[test]
fn failed_field_reads_and_rough_boxes_are_said() {
    let e = FieldFails;
    let p = Pipeline::new(&e, PipelineOptions { kind: DocKind::Id, ..PipelineOptions::default() });
    let PageResult::Read { fields, rough, .. } = p.run_photo(&white(1000, 700), &|_, _| vec![]).unwrap() else { panic!() };
    assert!(rough, "no card outline in a white photo");
    assert!(!fields.is_empty() && fields.iter().all(|(_, f)| f.failed && f.text.is_none()), "{fields:?}");
}

/// An engine that reads nothing, or always fails.
struct Stub(bool);
impl OcrEngine for Stub {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        if self.0 {
            return Err(Error::EngineUnavailable("stub".into()));
        }
        Ok(OcrPage { width: req.image.width(), height: req.image.height(), lines: vec![], engine: "stub" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

#[test]
fn cancelling_stops_between_pages() {
    let e = Stub(false);
    let p = Pipeline::new(&e, PipelineOptions::default());
    let cancel = AtomicBool::new(false);
    let r = p.run_pdf(&three_page_pdf(), &|_, _| vec![], &|i, _| if i == 1 { cancel.store(true, Ordering::SeqCst) }, &cancel);
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
}

#[test]
fn engine_failures_are_never_empty_reads() {
    let e = Stub(true);
    let p = Pipeline::new(&e, PipelineOptions::default());
    let res = p.run_pdf(&three_page_pdf(), &|_, _| vec![], &|_, _| {}, &AtomicBool::new(false)).unwrap();
    assert!(matches!(res[0], PageResult::HasText { .. }));
    assert!(matches!(res[1], PageResult::Failed(_)) && matches!(res[2], PageResult::Failed(_)), "{res:?}");
}

#[test]
fn user_words_match_with_one_slip() {
    let mut t = sw_model::PageText::default();
    for c in "담당자 홍길돔 연락처, Northwnd Cafe".chars() {
        t.push_char(c, None);
    }
    let hits = find_words(&t, &["홍길동".to_string(), "Northwind".to_string(), "Seoul".to_string()]);
    let words: Vec<&str> = hits.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(words, vec!["Northwind"]); // 3-char words must match exactly; 4+ chars allow one slip
}

/// Reads a fixed text for every field crop (or one wrong crop out of three) and counts the crops.
struct Counting {
    reads: std::sync::atomic::AtomicUsize,
    wrong_first: bool,
}
impl OcrEngine for Counting {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        Ok(OcrPage { width: req.image.width(), height: req.image.height(), lines: vec![], engine: "stub" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        let n = self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let t = if self.wrong_first && n == 0 { "920315-2345670" } else { "920315-2345678" };
        Ok(FieldRead { text: Some(t.into()), margin: 1.0, ..FieldRead::default() })
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

#[test]
fn a_vote_stops_once_the_majority_is_settled() {
    // three crops, majority wins: when the first two agree the third can't change the outcome, so it is not read
    let cand = |_: usize, _: &sw_model::PageText| vec![Candidate { page: 0, region: [[10.0, 10.0], [300.0, 10.0], [300.0, 40.0], [10.0, 40.0]], spec: spec("rrn").unwrap() }];
    let e = Counting { reads: 0.into(), wrong_first: false };
    let p = Pipeline::new(&e, PipelineOptions { jitter: 3, ..PipelineOptions::default() });
    let PageResult::Read { fields, .. } = p.run_photo(&white(1000, 700), &cand).unwrap() else { panic!() };
    assert_eq!(fields[0].1.text.as_deref(), Some("920315-2345678"));
    assert_eq!(e.reads.load(std::sync::atomic::Ordering::SeqCst), 2, "the third crop was read");
    // when the first two disagree the third decides, and the majority still wins
    let e = Counting { reads: 0.into(), wrong_first: true };
    let p = Pipeline::new(&e, PipelineOptions { jitter: 3, ..PipelineOptions::default() });
    let PageResult::Read { fields, .. } = p.run_photo(&white(1000, 700), &cand).unwrap() else { panic!() };
    assert_eq!(fields[0].1.text.as_deref(), Some("920315-2345678"));
    assert_eq!(e.reads.load(std::sync::atomic::Ordering::SeqCst), 3);
}

/// Reads like Vision on a fax-like scan: nothing at all while the image has lone dark specks (a dark pixel with no
/// dark neighbour); otherwise a line over each band of ink rows (the first two read as numbers). Counts its reads.
struct SpeckBlind {
    reads: std::sync::atomic::AtomicUsize,
}
impl OcrEngine for SpeckBlind {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        let img = req.image;
        let (w, h) = img.dimensions();
        let dark = |x: i64, y: i64| x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && img.get_pixel(x as u32, y as u32)[0] < 128;
        let mut lone = false;
        // bands of rows with ink: [x0, y0, x1, y1]
        let mut bands: Vec<[i64; 4]> = vec![];
        for y in 0..h as i64 {
            let mut row: Option<(i64, i64)> = None;
            for x in 0..w as i64 {
                if dark(x, y) {
                    lone |= !(-1..=1).any(|dy| (-1..=1).any(|dx| (dx, dy) != (0, 0) && dark(x + dx, y + dy)));
                    row = Some(row.map_or((x, x + 1), |(a, _)| (a, x + 1)));
                }
            }
            let Some((x0, x1)) = row else { continue };
            match bands.last_mut() {
                Some(b) if b[3] == y => *b = [b[0].min(x0), b[1], b[2].max(x1), y + 1],
                _ => bands.push([x0, y, x1, y + 1]),
            }
        }
        let texts = ["900101-1234567", "010-1234-5678"];
        let lines = if lone {
            vec![]
        } else {
            bands
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let [x0, y0, x1, y1] = b.map(|v| v as f32);
                    let text = texts.get(i).copied().unwrap_or("text").to_string();
                    sw_ocr::OcrLine { text, quad: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], conf: 1.0, chars: vec![], alternatives: vec![] }
                })
                .collect()
        };
        Ok(OcrPage { width: w, height: h, lines, engine: "stub" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

/// A white page with, optionally, two bars of ink (two lines of text) and lone dark specks every 7 px.
fn specked(ink: bool, specks: bool) -> image::RgbaImage {
    let mut img = white(600, 400);
    if ink {
        for y in (100..130).chain(160..190) {
            for x in 100..400 {
                img.put_pixel(x, y, image::Rgba([20, 20, 20, 255]));
            }
        }
    }
    if specks {
        for y in (3..400).step_by(7) {
            for x in (3..600).step_by(7) {
                if !(97..=193).contains(&y) || !(97..=403).contains(&x) {
                    img.put_pixel(x, y, image::Rgba([40, 40, 40, 255]));
                }
            }
        }
    }
    img
}

#[test]
fn a_page_that_reads_empty_is_read_again_cleaned_up() {
    let read = |img: &image::RgbaImage| {
        let e = SpeckBlind { reads: 0.into() };
        let p = Pipeline::new(&e, PipelineOptions::default());
        let PageResult::Read { text, .. } = p.run_photo(img, &|_, _| vec![]).unwrap() else { panic!() };
        (text.text, e.reads.load(Ordering::SeqCst))
    };
    // a clean page: one read, as before
    let both = "900101-1234567\n010-1234-5678".to_string();
    assert_eq!(read(&specked(true, false)), (both.clone(), 1));
    // specks: the read and its three turns give nothing, the page without specks is read once more
    assert_eq!(read(&specked(true, true)), (both, 5));
    // only specks: nothing is left once they are gone, so it is not read again
    assert_eq!(read(&specked(false, true)), (String::new(), 4));
}

#[test]
fn clean_scan_drops_lone_specks_and_keeps_strokes() {
    let mut img = white(40, 40);
    let ink = image::Rgba([0, 0, 0, 255]);
    for (x, y) in [(5, 5), (20, 5), (21, 5), (20, 6), (21, 6)] {
        img.put_pixel(x, y, ink); // a 1 px and a 2×2 speck
    }
    for y in 15..35 {
        for x in 10..13 {
            img.put_pixel(x, y, ink); // a 3 px stroke
        }
    }
    let out = sw_ocr::pipeline::clean_scan(&img);
    assert_eq!(out.dimensions(), (40, 40));
    for (x, y) in [(5, 5), (20, 5), (21, 6)] {
        assert!(out.get_pixel(x, y)[0] > 200, "speck at {x},{y} stays: {:?}", out.get_pixel(x, y));
    }
    for y in 15..35 {
        for x in 10..13 {
            assert!(out.get_pixel(x, y)[0] < 50, "stroke pixel {x},{y} lost: {:?}", out.get_pixel(x, y));
        }
    }
    assert!(out.get_pixel(9, 20)[0] > 200 && out.get_pixel(13, 20)[0] > 200, "the stroke grew");
}

/// Reads like Vision on a page turned a quarter: it still reads the text, but its lines run down the image
/// (`down`, the page turned clockwise; the first line is the rightmost) or up it (anticlockwise; the first line is
/// the leftmost), each quad's first edge along the text.
struct ReadsTurned {
    down: bool,
}
const TURNED_LINES: [&str; 3] = ["first line", "second line", "third line"];
impl OcrEngine for ReadsTurned {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        let (w, h) = req.image.dimensions();
        let lines = TURNED_LINES
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let (y0, y1) = (50.0, 50.0 + 20.0 * t.len() as f32);
                let quad = if self.down {
                    let (x0, x1) = (w as f32 - 90.0 - 50.0 * i as f32, w as f32 - 60.0 - 50.0 * i as f32);
                    [[x1, y0], [x1, y1], [x0, y1], [x0, y0]]
                } else {
                    let (x0, x1) = (60.0 + 50.0 * i as f32, 90.0 + 50.0 * i as f32);
                    [[x0, y1], [x0, y0], [x1, y0], [x1, y1]]
                };
                sw_ocr::OcrLine { text: t.to_string(), quad, conf: 1.0, chars: vec![], alternatives: vec![] }
            })
            .collect();
        Ok(OcrPage { width: w, height: h, lines, engine: "stub" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

#[test]
fn lines_read_running_down_or_up_come_out_in_order() {
    for down in [true, false] {
        let e = ReadsTurned { down };
        let p = Pipeline::new(&e, PipelineOptions::default());
        let PageResult::Read { text, .. } = p.run_photo(&white(800, 600), &|_, _| vec![]).unwrap() else { panic!() };
        assert_eq!(text.text, TURNED_LINES.join("\n"), "down {down}");
        // boxes still in the photo's pixels: the first char sits at the start of the first line
        let first = text.boxes[0].unwrap().quad;
        let want = if down { [740.0, 50.0] } else { [60.0, 250.0] };
        let c = [first.iter().map(|p| p[0]).sum::<f32>() / 4.0, first.iter().map(|p| p[1]).sum::<f32>() / 4.0];
        assert!((c[0] - want[0]).abs() < 20.0 && (c[1] - want[1]).abs() < 20.0, "down {down}: first char at {c:?} {first:?}");
    }
}

/// Reads like Paddle on a page turned a quarter: the sideways image gives a few confident one-letter lines ("e"),
/// and only the image turned upright (taller than wide) reads the page's lines.
struct LettersSideways;
const UPRIGHT_LINES: [&str; 3] = ["주민등록번호 600507-2849266", "전화 010-4923-6993", "성명 조주원"];
impl OcrEngine for LettersSideways {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        let (w, h) = req.image.dimensions();
        let texts: Vec<&str> = if w > h { vec!["e", "e", "e"] } else { UPRIGHT_LINES.to_vec() };
        let lines = texts
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let (y0, y1) = (50.0 + 40.0 * i as f32, 80.0 + 40.0 * i as f32);
                let x1 = 60.0 + 20.0 * t.chars().count() as f32;
                sw_ocr::OcrLine { text: t.to_string(), quad: [[60.0, y0], [x1, y0], [x1, y1], [60.0, y1]], conf: 0.9, chars: vec![], alternatives: vec![] }
            })
            .collect();
        Ok(OcrPage { width: w, height: h, lines, engine: "stub" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

#[test]
fn a_few_confident_letters_dont_stop_the_other_turns() {
    let e = LettersSideways;
    let p = Pipeline::new(&e, PipelineOptions::default());
    let PageResult::Read { text, .. } = p.run_photo(&white(800, 600), &|_, _| vec![]).unwrap() else { panic!() };
    assert_eq!(text.text, UPRIGHT_LINES.join("\n"));
}
