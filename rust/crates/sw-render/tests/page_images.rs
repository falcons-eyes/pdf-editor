use lopdf::{dictionary, Document, Object, Stream};

/// A one-page A4 PDF with a 4×2 RGB image (top-left pixel red, the rest white) drawn 200×100 pt at (100, 500).
pub fn one_image_pdf() -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let mut px = vec![255u8; 4 * 2 * 3];
    px[0..3].copy_from_slice(&[255, 0, 0]);
    let img = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 4, "Height" => 2, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        px,
    ));
    let content = doc.add_object(Stream::new(dictionary! {}, b"q 200 0 0 100 100 500 cm /Im1 Do Q".to_vec()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => content, "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => img } },
    });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn finds_the_photo_and_where_it_sits() {
    let imgs = sw_render::page_images(&one_image_pdf(), 0).unwrap();
    assert_eq!(imgs.len(), 1);
    let im = &imgs[0];
    assert_eq!((im.width, im.height), (4, 2));
    assert_eq!(&im.bytes[0..4], &[255, 0, 0, 255]);
    let q = im.view_quad;
    let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5;
    assert!(near(q[0], [100.0, 242.0]), "{q:?}");
    assert!(near(q[2], [300.0, 342.0]), "{q:?}");
}

#[test]
fn text_only_page_has_no_images() {
    let mut doc = Document::with_version("1.7");
    let content = doc.add_object(Stream::new(dictionary! {}, b"".to_vec()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => content });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    assert!(sw_render::page_images(&out, 0).unwrap().is_empty());
}
