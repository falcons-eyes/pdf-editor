use lopdf::{dictionary, Document, Object, Stream};
use sw_match::print::{build_print, hamming, ink_hash, minhash, similarity};
use sw_ocr::{FieldRead, FieldRequest, OcrEngine, OcrLine, OcrPage, OcrRequest};

#[test]
fn minhash_tolerates_one_ocr_slip() {
    let a = minhash("보증금 30,000,000원");
    assert!(similarity(&a, &minhash("보증금 30,000,O00원")) >= 0.6);
    assert!(similarity(&a, &minhash("임차인은 계약 기간 중 해지할 수 있다")) < 0.3);
    assert_eq!(similarity(&a, &a), 1.0);
}

#[test]
fn ink_hash_survives_jpeg() {
    let mut img = image::RgbaImage::from_pixel(600, 800, image::Rgba([255, 255, 255, 255]));
    for y in (100..700).step_by(40) {
        for x in 80..(300 + (y % 200)) {
            for dy in 0..12 {
                img.put_pixel(x, y + dy, image::Rgba([20, 20, 20, 255]));
            }
        }
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 60).encode_image(&image::DynamicImage::ImageRgba8(img.clone()).to_rgb8()).unwrap();
    let back = image::load_from_memory(&jpeg).unwrap().to_rgba8();
    assert!(hamming(ink_hash(&img), ink_hash(&back)) <= 6);
}

/// A one-page A4 PDF with one real text line near the top ("Contract No 12").
fn text_pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let c = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 20 Tf 72 760 Td (Contract No 12) Tj ET".to_vec()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// "Reads" the text line again (same place) plus a stamped amount lower down, in render pixels.
struct Stub;
impl OcrEngine for Stub {
    fn read(&self, req: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        let k = req.image.width() as f32 / 595.0;
        let line = |t: &str, x: f32, y: f32, w: f32, h: f32| OcrLine {
            text: t.into(),
            quad: [[x * k, y * k], [(x + w) * k, y * k], [(x + w) * k, (y + h) * k], [x * k, (y + h) * k]],
            conf: 0.9,
            chars: vec![],
            alternatives: vec![],
        };
        Ok(OcrPage {
            width: req.image.width(),
            height: req.image.height(),
            lines: vec![line("Contract No 12", 72.0, 64.0, 150.0, 22.0), line("보증금 30,000,000원", 72.0, 400.0, 200.0, 24.0)],
            engine: "stub",
        })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "stub"
    }
}

#[test]
fn stamped_amount_is_in_the_print_once_each() {
    let p = build_print(&text_pdf(), &Stub).unwrap();
    assert_eq!(p.version, 1);
    let texts: Vec<&str> = p.pages[0].lines.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(texts.iter().filter(|t| t.contains("Contract")).count(), 1, "{texts:?}");
    assert!(texts.contains(&"보증금 30,000,000원"), "{texts:?}");
    let l = p.pages[0].lines.iter().find(|l| l.text.contains("보증금")).unwrap();
    assert!(l.bbox[1] > 0.4 && l.bbox[1] < 0.55, "{:?}", l.bbox);
    let again = build_print(&text_pdf(), &Stub).unwrap();
    assert_eq!(p.doc_digest, again.doc_digest);
}

/// `pdf` with `xml` as its catalog's XMP.
fn with_xmp(pdf: &[u8], xml: &str) -> Vec<u8> {
    let mut doc = Document::load_mem(pdf).unwrap();
    let id = doc.add_object(Stream::new(dictionary! { "Type" => "Metadata", "Subtype" => "XML" }, xml.as_bytes().to_vec()));
    let root = doc.trailer.get(b"Root").and_then(Object::as_reference).unwrap();
    doc.get_dictionary_mut(root).unwrap().set("Metadata", id);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}
const NOTICE: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:tdm="http://www.w3.org/ns/tdmrep/"><tdm:reservation>1</tdm:reservation></rdf:Description></rdf:RDF></x:xmpmeta>"#;
fn xmp_of(pdf: &[u8]) -> String {
    sw_seal::xmp::metadata_of(&Document::load_mem(pdf).unwrap()).unwrap_or_default()
}

#[test]
fn print_keeps_the_no_ai_notice() {
    let p = build_print(&text_pdf(), &Stub).unwrap();
    let out = sw_match::xmp::put_print(&with_xmp(&text_pdf(), NOTICE), &p).unwrap();
    assert!(sw_seal::xmp::ai_notice_in(&xmp_of(&out)), "{}", xmp_of(&out));
    assert_eq!(sw_match::xmp::get_print(&out).unwrap().doc_digest, p.doc_digest);
    // a second print replaces the first and still keeps the notice
    let twice = sw_match::xmp::put_print(&out, &p).unwrap();
    assert_eq!(xmp_of(&twice).matches("<sw:print>").count(), 1);
    assert!(sw_seal::xmp::ai_notice_in(&xmp_of(&twice)));
}

#[test]
fn odd_xmp_does_not_crash_the_print() {
    // a stray </sw:print> before the sw description (someone else's tool, or a hand edit)
    let odd = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:note></sw:print></dc:note></rdf:Description><rdf:Description rdf:about="" xmlns:sw="https://sealworks.falconoon.com/ns/print/1.0/"><sw:print>AAAA</sw:print></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let p = build_print(&text_pdf(), &Stub).unwrap();
    let out = sw_match::xmp::put_print(&with_xmp(&text_pdf(), odd), &p).unwrap();
    assert_eq!(sw_match::xmp::get_print(&out).map(|h| h.doc_digest), Some(p.doc_digest), "{}", xmp_of(&out));
}

#[test]
fn a_planted_print_elsewhere_is_never_read() {
    // someone else's sw:print in another description (other prefix order, other namespaces): ours must be the
    // one read after put_print, and a file holding two prints reads as having none
    let planted = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:sw="https://sealworks.falconoon.com/ns/print/1.0/" rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>x</dc:title><sw:print>eyJ2ZXJzaW9uIjoxLCJwYWdlcyI6W10sImRvY19kaWdlc3QiOlswLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDAsMCwwLDBdfQ==</sw:print></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let p = build_print(&text_pdf(), &Stub).unwrap();
    let raw = with_xmp(&text_pdf(), planted);
    assert!(sw_match::xmp::get_print(&raw).is_some(), "the planted print reads on its own");
    let out = sw_match::xmp::put_print(&raw, &p).unwrap();
    assert_eq!(sw_match::xmp::get_print(&out).map(|h| h.doc_digest), Some(p.doc_digest), "{}", xmp_of(&out));
    assert_eq!(xmp_of(&out).matches("<sw:print>").count(), 1);
    assert!(xmp_of(&out).contains("<dc:title>x</dc:title>"), "other fields kept");
    // two prints in one file: neither is trusted
    let two = planted.replace("</rdf:RDF>", r#"<rdf:Description rdf:about="" xmlns:sw="https://sealworks.falconoon.com/ns/print/1.0/"><sw:print>AAAA</sw:print></rdf:Description></rdf:RDF>"#);
    assert!(sw_match::xmp::get_print(&with_xmp(&text_pdf(), &two)).is_none());
}
