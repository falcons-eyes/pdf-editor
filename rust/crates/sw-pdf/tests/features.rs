//! Feature tests with made-up fixtures. Sample outputs go to rust/fixtures/out/ for a visual check.
mod common;
use common::*;
use lopdf::{dictionary, Document, Object, Stream};
use sw_pdf::geom::Placement;
use sw_pdf::*;

fn all_stream_text(bytes: &[u8]) -> String {
    let doc = Document::load_mem(bytes).unwrap();
    let mut s = String::new();
    for o in doc.objects.values() {
        if let Object::Stream(st) = o {
            let data = st.decompressed_content().unwrap_or_else(|_| st.content.clone());
            s.push_str(&String::from_utf8_lossy(&data));
        }
    }
    s + &String::from_utf8_lossy(bytes)
}

fn assets() -> AssetMap {
    let mut m = AssetMap::new();
    m.insert("sign", ImageKind::Png, fixture("sign.png"));
    m.insert("photo", ImageKind::Jpeg, fixture("photo.jpg"));
    m.insert("stamp", ImageKind::Jpeg, fixture("asset-stamp.jpg"));
    m
}

fn item(asset: &str, page: usize, x: f64, y: f64, w: f64, h: f64, rot: f64) -> Item {
    Item { id: format!("{asset}-{page}-{x}"), asset_id: Some(asset.into()), page, x, y, w, h, rot, ..Default::default() }
}

fn white(doc: &PdfDoc, i: usize) -> (usize, image::RgbaImage) {
    let (w, h) = doc.page_size_f64(i);
    let s = build::picture_scale(w, h);
    (i, image::RgbaImage::from_pixel((w * s).ceil() as u32, (h * s).ceil() as u32, image::Rgba([255, 255, 255, 255])))
}

/// A two-page PDF whose MediaBox, Rotate and Resources sit on the page tree node (inherited), with a link on
/// page 1 to page 2 and a SECRET line on page 2.
fn inherited_doc() -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    let res = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font } });
    let c1 = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 18 Tf 72 700 Td (VISIBLE FIRST PAGE) Tj ET".to_vec()));
    let c2 = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 18 Tf 72 700 Td (SECRET 900101) Tj ET".to_vec()));
    let p2 = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => c2 });
    let link = doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
        "Dest" => vec![p2.into(), "Fit".into()] });
    let p1 = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "Contents" => c1, "Annots" => vec![link.into()] });
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! {
        "Type" => "Pages", "Kids" => vec![p1.into(), p2.into()], "Count" => 2,
        "MediaBox" => vec![0.into(), 0.into(), 500.into(), 300.into()], "Rotate" => 90, "Resources" => res,
    }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    let mut out = vec![];
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn open_sizes_and_inheritance() {
    let doc = PdfDoc::open(inherited_doc()).unwrap();
    assert_eq!(doc.page_count(), 2);
    assert_eq!(doc.page_size(0), (300.0, 500.0)); // turned a quarter
    let it = item("sign", 0, 20.0, 30.0, 120.0, 40.0, 0.0);
    let out = build(&doc, &[it.clone()], &assets(), &BuildOptions::default()).unwrap();
    save_out("feat-inherited.pdf", &out);
    let p = inspect(&out);
    let want = Placement::of(it.x, it.y, it.w, it.h, it.rot, doc.page_geom(0), false).matrix();
    assert!(corner_diff(&p[0].draws[0].m, &want) < 1e-6);
    // the shared /Resources isn't touched: page 2 has no picture names
    let d = Document::load_mem(&out).unwrap();
    let pages: Vec<_> = d.get_pages().values().copied().collect();
    let res2 = d.get_page_resources(pages[1]).unwrap();
    let has_x = res2.0.map(|r| r.has(b"XObject")).unwrap_or(false)
        || res2.1.iter().any(|id| d.get_dictionary(*id).map(|r| r.has(b"XObject")).unwrap_or(false));
    assert!(!has_x, "page 2 resources changed");
}

#[test]
fn encrypted_is_refused() {
    let mut doc = Document::load_mem(&fixture("mixed.pdf")).unwrap();
    let enc = doc.add_object(dictionary! { "Filter" => "Standard", "V" => 1, "R" => 2, "P" => -4,
        "O" => Object::String(vec![1; 32], lopdf::StringFormat::Hexadecimal), "U" => Object::String(vec![2; 32], lopdf::StringFormat::Hexadecimal) });
    doc.trailer.set("Encrypt", enc);
    let mut b = vec![];
    doc.save_to(&mut b).unwrap();
    let r = PdfDoc::open(b);
    assert!(matches!(r, Err(Error::Encrypted)), "{:?}", r.err());
}

#[test]
fn cover_box_removes_what_was_under_it() {
    let doc = PdfDoc::open(inherited_doc()).unwrap();
    let cover = Item { id: "c".into(), page: 1, x: 10.0, y: 10.0, w: 200.0, h: 50.0, cover: Some(CoverFill::Black), ..Default::default() };
    let mut opts = BuildOptions::default();
    opts.cover_pages = vec![white(&doc, 1)];
    let out = build(&doc, &[cover.clone()], &assets(), &opts).unwrap();
    save_out("feat-cover.pdf", &out);
    let text = all_stream_text(&out);
    assert!(!text.contains("SECRET"), "covered page text leaked (directly or through the link on page 1)");
    assert!(text.contains("VISIBLE FIRST PAGE"));
    let p = inspect(&out);
    assert_eq!(p.len(), 2);
    assert_eq!((p[1].geom.rotate, p[1].geom.size()), (0, (300.0, 500.0)));
    // the box is burned into the picture: decode the page's JPEG and look at the box centre
    let d = Document::load_mem(&out).unwrap();
    let pid = *d.get_pages().get(&2).unwrap();
    let res = d.get_page_resources(pid).unwrap().0.unwrap().clone();
    let xo = res.get(b"XObject").unwrap().as_dict().unwrap();
    let (_, r) = xo.iter().next().unwrap();
    let jpeg = d.get_object(r.as_reference().unwrap()).unwrap().as_stream().unwrap().content.clone();
    let img = image::load_from_memory(&jpeg).unwrap().to_rgba8();
    let s = build::picture_scale(300.0, 500.0);
    let px = img.get_pixel(((10.0 + 100.0) * s) as u32, ((10.0 + 25.0) * s) as u32).0;
    assert!(px[0] < 30 && px[1] < 30 && px[2] < 30, "box centre {px:?}");
    let outside = img.get_pixel(((10.0 + 100.0) * s) as u32, (100.0 * s) as u32).0;
    assert!(outside[0] > 225, "outside {outside:?}");
    // without a picture of the page, nothing is written
    assert!(matches!(build(&doc, &[cover], &assets(), &BuildOptions::default()), Err(Error::MissingRaster(1))));
}

#[test]
fn stray_page_copy_behind_a_link_is_dropped() {
    // files edited by the Electron app can hold a copy of a linked page outside the page tree (pdf-lib's copyPages
    // makes one); point page 1's link at such a copy and check the covered page's text still doesn't come along
    let mut d = Document::load_mem(&inherited_doc()).unwrap();
    let pages = d.get_pages();
    let (p1, p2) = (*pages.get(&1).unwrap(), *pages.get(&2).unwrap());
    let mut stray = d.get_dictionary(p2).unwrap().clone();
    stray.remove(b"Parent");
    let stray_id = d.add_object(lopdf::Object::Dictionary(stray));
    let annots = d.get_dictionary(p1).unwrap().get(b"Annots").unwrap().as_array().unwrap().clone();
    let mut linked = false;
    for a in annots {
        let id = a.as_reference().unwrap();
        let ad = d.get_dictionary_mut(id).unwrap();
        if let Ok(dest) = ad.get_mut(b"Dest").and_then(|o| o.as_array_mut()) {
            dest[0] = lopdf::Object::Reference(stray_id);
            linked = true;
        }
    }
    assert!(linked, "fixture has a link with /Dest on page 1");
    let mut bytes = vec![];
    d.save_to(&mut bytes).unwrap();
    let doc = PdfDoc::open(bytes).unwrap();
    let cover = Item { id: "c".into(), page: 1, x: 10.0, y: 10.0, w: 200.0, h: 50.0, cover: Some(CoverFill::Black), ..Default::default() };
    let mut opts = BuildOptions::default();
    opts.cover_pages = vec![white(&doc, 1)];
    let out = build(&doc, &[cover], &assets(), &opts).unwrap();
    let text = all_stream_text(&out);
    assert!(!text.contains("SECRET"), "the stray page copy behind the link leaked the covered text");
    assert!(text.contains("VISIBLE FIRST PAGE"));
}

/// The JPEG of a page picture in a built file (the first image XObject of page `n`, 1-based).
fn page_jpeg(out: &[u8], n: u32) -> Vec<u8> {
    let d = Document::load_mem(out).unwrap();
    let pid = *d.get_pages().get(&n).unwrap();
    let res = d.get_page_resources(pid).unwrap().0.unwrap().clone();
    let xo = res.get(b"XObject").unwrap().as_dict().unwrap();
    let (_, r) = xo.iter().next().unwrap();
    d.get_object(r.as_reference().unwrap()).unwrap().as_stream().unwrap().content.clone()
}

#[test]
fn cover_jpegs_are_used_as_given_and_boxes_still_burned() {
    let doc = PdfDoc::open(inherited_doc()).unwrap();
    let (_, pic0) = white(&doc, 0);
    let (_, pic1) = white(&doc, 1);
    let j0 = embed::jpeg_bytes(&pic0, 90).unwrap();
    let j1 = embed::jpeg_bytes(&pic1, 90).unwrap();
    // text-free copy from JPEGs: a page without a box keeps the given bytes
    let opts = BuildOptions { text_free: true, cover_jpegs: vec![(0, j0.clone()), (1, j1.clone())], ..Default::default() };
    let out = build(&doc, &[], &assets(), &opts).unwrap();
    assert!(!all_stream_text(&out).contains("SECRET"));
    assert_eq!(page_jpeg(&out, 1), j0);
    assert_eq!(page_jpeg(&out, 2), j1);
    // a cover box on page 2: its JPEG is decoded, the box burned in and encoded again
    let cover = Item { id: "c".into(), page: 1, x: 10.0, y: 10.0, w: 200.0, h: 50.0, cover: Some(CoverFill::Black), ..Default::default() };
    let opts = BuildOptions { cover_jpegs: vec![(1, j1.clone())], ..Default::default() };
    let out = build(&doc, &[cover.clone()], &assets(), &opts).unwrap();
    let img = image::load_from_memory(&page_jpeg(&out, 2)).unwrap().to_rgba8();
    let s = build::picture_scale(300.0, 500.0);
    let px = img.get_pixel(((10.0 + 100.0) * s) as u32, ((10.0 + 25.0) * s) as u32).0;
    assert!(px[0] < 30 && px[1] < 30 && px[2] < 30, "box centre {px:?}");
    // RGBA wins over a JPEG of the same page; a page in neither is refused
    let opts = BuildOptions { cover_pages: vec![(1, pic1)], cover_jpegs: vec![(1, b"not a jpeg".to_vec())], ..Default::default() };
    assert!(build(&doc, &[cover.clone()], &assets(), &opts).is_ok());
    let opts = BuildOptions { cover_jpegs: vec![(0, j0)], ..Default::default() };
    assert!(matches!(build(&doc, &[cover], &assets(), &opts), Err(Error::MissingRaster(1))));
}

#[test]
fn burn_turned_box() {
    let mut img = image::RgbaImage::from_pixel(200, 200, image::Rgba([255, 255, 255, 255]));
    let o = Item { page: 0, x: 50.0, y: 90.0, w: 100.0, h: 20.0, rot: 90.0, cover: Some(CoverFill::Black), ..Default::default() };
    build::burn_covers(&mut img, 200.0, 200.0, 0, &[o]);
    assert_eq!(img.get_pixel(100, 60).0[0], 0); // turned upright: covers x 90..110, y 50..150
    assert_eq!(img.get_pixel(60, 100).0[0], 255);
}

#[test]
fn text_free_copy_has_no_text() {
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let mut opts = BuildOptions { text_free: true, ..Default::default() };
    opts.cover_pages = (0..3).map(|i| white(&doc, i)).collect();
    let items = vec![item("sign", 1, 100.0, 100.0, 180.0, 60.0, 20.0)];
    let out = build(&doc, &items, &assets(), &opts).unwrap();
    save_out("feat-textfree.pdf", &out);
    let d = Document::load_mem(&out).unwrap();
    for o in d.objects.values() {
        if let Object::Dictionary(dd) = o {
            assert!(dd.get(b"Type").and_then(|t| t.as_name()).map(|n| n != b"Font").unwrap_or(true), "a font in a text-free copy");
        }
        if let Object::Stream(s) = o {
            if s.dict.get(b"Subtype").is_err() {
                let c = String::from_utf8_lossy(&s.decompressed_content().unwrap()).into_owned();
                assert!(!c.contains("BT"), "text operators in {c}");
            }
        }
    }
    let p = inspect(&out);
    assert!(p.iter().all(|pg| pg.geom.rotate == 0));
    assert_eq!(p[1].geom.size(), (720.0, 540.0));
    // the item lands where it is shown, on the upright picture page
    let want = Placement::of(100.0, 100.0, 180.0, 60.0, 20.0, &geom::PageGeom::upright(720.0, 540.0), true).matrix();
    assert!(corner_diff(&p[1].draws[1].m, &want) < 1e-3);
}

#[test]
fn pages_subset_and_errors() {
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let out = build(&doc, &[], &assets(), &BuildOptions { pages: Some(vec![2, 0]), ..Default::default() }).unwrap();
    let p = inspect(&out);
    assert_eq!(p.len(), 2);
    assert_eq!(p[0].geom.rotate, 270);
    assert!(PdfDoc::open(out).unwrap().title().is_none(), "a new document has no /Info, as pdf-lib's create()");
    assert!(matches!(build(&doc, &[], &assets(), &BuildOptions { pages: Some(vec![5]), ..Default::default() }), Err(Error::PageOutOfRange(5))));
}

#[test]
fn no_ai_notice_on_every_page() {
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    for (lang, name) in [(Lang::Ko, "ko"), (Lang::En, "en")] {
        let out = build(&doc, &[], &assets(), &BuildOptions { ai: Some(AiNotice { lang, line: true }), ..Default::default() }).unwrap();
        save_out(&format!("feat-ai-{name}.pdf"), &out);
        let back = PdfDoc::open(out.clone()).unwrap();
        assert!(ai::notice_in(&back.xmp().unwrap()));
        let p = inspect(&out);
        for pg in &p {
            let ours: Vec<_> = pg.texts.iter().filter(|t| t.font.starts_with("SwNoAI")).collect();
            assert_eq!(ours.len(), 1);
            // the line runs along the foot of the page as shown
            let (w, _) = pg.geom.size();
            let t = ours[0];
            let along = (t.m[0].powi(2) + t.m[1].powi(2)).sqrt();
            assert!((along - 1.0).abs() < 1e-6 && t.size <= 7.0 && t.size >= 4.0 && w > 0.0);
        }
        let all = all_stream_text(&out);
        assert_eq!(all.contains("HYGoThic-Medium"), lang == Lang::Ko);
    }
}

#[test]
fn page_operations() {
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let ex = pages::extract(&doc, &[2, 0]).unwrap();
    let p = inspect(&ex.bytes);
    assert_eq!((p.len(), p[0].geom.rotate, p[1].geom.rotate), (2, 270, 0));
    assert!(!all_stream_text(&ex.bytes).contains("PAGE TWO"));
    let r = pages::rotate(&doc, 0).unwrap();
    assert_eq!(inspect(&r.bytes)[0].geom.rotate, 90);
    let r2 = pages::rotate(&PdfDoc::open(r.bytes).unwrap(), 0).unwrap();
    assert_eq!(inspect(&r2.bytes)[0].geom.rotate, 180);
    let pics: Vec<Vec<u8>> = (1..=5).map(|n| fixture(&format!("receipt{n}.png"))).collect();
    let six = pages::images_per_page(&doc, &pics, 6).unwrap();
    save_out("feat-sheet6.pdf", &six.bytes);
    let p = inspect(&six.bytes);
    assert_eq!(p.len(), 4);
    assert_eq!(p[3].draws.len(), 5);
    for d in &p[3].draws {
        // inside the margin
        let m = &d.m;
        assert!(m[4] >= pages::PAGE_MARGIN - 1e-6 && m[5] >= pages::PAGE_MARGIN - 1e-6);
        assert!(m[4] + m[0] <= pages::A4.0 - pages::PAGE_MARGIN + 1e-6);
    }
    let ext = PdfDoc::open(fixture("extra.pdf")).unwrap();
    let ins = pages::insert_pdf(&doc, &ext).unwrap();
    save_out("feat-insert.pdf", &ins.bytes);
    assert_eq!(PdfDoc::open(ins.bytes).unwrap().page_count(), 5);
    assert!(pages::delete(&doc, &[0, 1, 2]).is_err());
}

#[test]
fn seal_across_pages_halves() {
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let sizes: Vec<(f64, f64)> = (0..3).map(|i| doc.page_size_f64(i)).collect();
    let g = pages::GanGroup { asset_id: "stamp".into(), full_w: 40.0 * pages::PT_PER_MM, y_frac: 0.42, fx: Fx { remove_bg: true, ink: Some("#c62a22".into()) }, opacity: 1.0 };
    let mut n = 0;
    let pieces = pages::gan_pieces(&g, 240.0, 240.0, &sizes, || { n += 1; format!("g{n}") });
    let out = build(&doc, &pieces, &assets(), &BuildOptions::default()).unwrap();
    save_out("feat-gan.pdf", &out);
    let p = inspect(&out);
    assert_eq!(p[0].draws.len(), 1);
    assert_eq!(p[1].draws.len(), 2);
    assert_eq!(p[1].draws[0].px, (120, 240));
}

#[test]
fn signature_placeholder_and_fill() {
    let pdf = fixture("mixed.pdf");
    let o = sign::SealPlaceholder { contents_len: 4096, signing_time: "D:20261128093000Z".into(), name: Some("Jordan Lee".into()), reason: Some("봉인".into()), app_version: Some("0.1.0".into()), ..Default::default() };
    let prep = sign::prepare_for_signature(&pdf, &o).unwrap();
    let [a, b, c, d] = prep.byte_range;
    assert_eq!(a, 0);
    assert_eq!(c + d, prep.bytes.len());
    assert_eq!(prep.bytes[b], b'<');
    assert_eq!(prep.bytes[c - 1], b'>');
    assert_eq!(prep.contents_hex_len, 8192);
    assert_eq!(prep.covered().len(), prep.bytes.len() - (c - b));
    let signed = prep.clone().fill(&[0x30, 0x82, 0x01, 0x02]).unwrap();
    save_out("feat-sealed-placeholder.pdf", &signed);
    let doc = Document::load_mem(&signed).unwrap();
    let cat = doc.catalog().unwrap();
    assert!(cat.get(b"Perms").is_ok());
    let sig = doc.get_dictionary(prep.sig_obj).unwrap();
    let br: Vec<i64> = sig.get(b"ByteRange").unwrap().as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect();
    assert_eq!(br, vec![0, b as i64, c as i64, d as i64]);
    let contents = sig.get(b"Contents").unwrap().as_str().unwrap();
    assert_eq!(&contents[..4], &[0x30, 0x82, 0x01, 0x02]);
    assert!(contents[4..].iter().all(|&x| x == 0));
    let form = doc.get_dictionary(cat.get(b"AcroForm").unwrap().as_reference().unwrap()).unwrap();
    assert_eq!(form.get(b"SigFlags").unwrap().as_i64().unwrap(), 3);
    assert!(doc.version.as_str() >= "1.7");
    // sealing a sealed file again: the earlier seal is dropped, one field remains
    let again = sign::prepare_for_signature(&signed, &o).unwrap();
    let d2 = Document::load_mem(&again.bytes).unwrap();
    let f2 = d2.get_dictionary(d2.catalog().unwrap().get(b"AcroForm").unwrap().as_reference().unwrap()).unwrap();
    assert_eq!(f2.get(b"Fields").unwrap().as_array().unwrap().len(), 1);
    let sigs = d2.objects.values().filter(|o| o.as_dict().map(|d| d.has(b"ByteRange")).unwrap_or(false)).count();
    assert_eq!(sigs, 1);
}

#[test]
fn stamps_with_the_bundled_fonts() {
    let dir = root().join("../desktop/app/fonts");
    if !dir.join("fonts.css").exists() {
        eprintln!("skipped: {} not built (npm run build:page in desktop/)", dir.display());
        return;
    }
    let fonts = stamp::FontSet::from_dir(&dir).unwrap();
    let ink = stamp::color("#1d3fb8");
    let date = stamp::render_text(&fonts, &stamp::day_text(true, 2026, 11, 28), stamp::StampFont::Sans, ink);
    let name = stamp::render_text(&fonts, "홍길동 Jordan", stamp::StampFont::Pen, stamp::color("#111318"));
    let serif = stamp::render_text(&fonts, "확인필", stamp::StampFont::Serif, stamp::color("#c62a22"));
    let boxed = stamp::render_box(&fonts, &["원본대조필", "2026. 11. 28.", "Northwind Rentals"], stamp::StampFont::Sans, stamp::color("#c62a22"));
    let mark = stamp::render_text(&fonts, "✓", stamp::StampFont::Sans, ink);
    for (n, img) in [("date", &date), ("pen", &name), ("serif", &serif), ("box", &boxed), ("mark", &mark)] {
        img.save(out_dir().join(format!("stamp-{n}.png"))).unwrap();
        let inked = img.pixels().filter(|p| p.0[3] > 128).count();
        assert!(inked > 200, "{n}: {inked} inked pixels");
        // padding stays clear
        if n != "box" {
            assert!((0..img.width()).all(|x| img.get_pixel(x, 0).0[3] == 0), "{n}: top row inked");
        }
    }
    // a 120 px line: ink height about cap height + descender, 28 px of padding
    assert!(date.height() > 100 && date.height() < 160, "date height {}", date.height());
    assert!(date.width() > 500, "date width {}", date.width());
    assert_eq!(mark.dimensions(), (240, 240));
    // a stamp goes into the file like any picture
    let doc = PdfDoc::open(fixture("mixed.pdf")).unwrap();
    let mut m = AssetMap::new();
    m.insert("date", ImageKind::Png, embed::png_bytes(&date).unwrap());
    m.insert("box", ImageKind::Png, embed::png_bytes(&boxed).unwrap());
    let w = 150.0;
    let items = vec![
        Item { id: "d".into(), asset_id: Some("date".into()), page: 0, x: 380.0, y: 700.0, w, h: w * date.height() as f64 / date.width() as f64, ..Default::default() },
        Item { id: "b".into(), asset_id: Some("box".into()), page: 0, x: 380.0, y: 560.0, w, h: w * boxed.height() as f64 / boxed.width() as f64, rot: 350.0, ..Default::default() },
    ];
    let out = build(&doc, &items, &m, &BuildOptions::default()).unwrap();
    save_out("feat-stamps.pdf", &out);
}
