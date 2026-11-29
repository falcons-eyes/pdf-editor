mod common;
use common::*;

fn fonts() -> sw_pdf::stamp::FontSet {
    sw_pdf::stamp::FontSet::from_dir(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../desktop/app/fonts"))).unwrap()
}

fn home() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("sw-match-restore-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    std::env::set_var("PDFE_HOME_OVERRIDE", &d);
    d
}

fn names(pdf: &[u8]) -> Vec<String> {
    let doc = lopdf::Document::load_mem(pdf).unwrap();
    let cat = doc.catalog().unwrap();
    let Ok(names) = cat.get(b"Names").and_then(|o| doc.dereference(o)).and_then(|(_, o)| o.as_dict()) else { return vec![] };
    let Ok(ef) = names.get(b"EmbeddedFiles").and_then(|o| doc.dereference(o)).and_then(|(_, o)| o.as_dict()) else { return vec![] };
    let arr = ef.get(b"Names").and_then(|o| o.as_array()).unwrap();
    arr.iter().step_by(2).map(|o| String::from_utf8_lossy(o.as_str().unwrap()).into_owned()).collect()
}

fn attached(pdf: &[u8], name: &str) -> Vec<u8> {
    let doc = lopdf::Document::load_mem(pdf).unwrap();
    let cat = doc.catalog().unwrap();
    let (_, names) = doc.dereference(cat.get(b"Names").unwrap()).unwrap();
    let (_, ef) = doc.dereference(names.as_dict().unwrap().get(b"EmbeddedFiles").unwrap()).unwrap();
    let arr = ef.as_dict().unwrap().get(b"Names").unwrap().as_array().unwrap();
    let i = arr.iter().position(|o| o.as_str().map(|s| s == name.as_bytes()).unwrap_or(false)).unwrap();
    let (_, spec) = doc.dereference(&arr[i + 1]).unwrap();
    let (_, efd) = doc.dereference(spec.as_dict().unwrap().get(b"EF").unwrap()).unwrap();
    let (_, st) = doc.dereference(efd.as_dict().unwrap().get(b"F").unwrap()).unwrap();
    let s = st.as_stream().unwrap();
    s.decompressed_content().unwrap_or_else(|_| s.content.clone())
}

#[cfg(feature = "paddle-rec")]
mod with_models {
    use super::*;
    use sw_match::print::build_print;
    use sw_match::restore::restore;
    use sw_match::roundtrip::{check_returned, Original};

    fn signed_photo() -> image::RgbaImage {
        let mut signed = page(LEASE);
        stamp(&mut signed, 1050.0, 1520.0);
        photo(&signed, 1.5, 0.5, 85)
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn restored_copy_is_unsealed_and_attaches_proof() {
        let _h = home();
        let e = paddle();
        let plain = image_pdf(&page(LEASE));
        let print = build_print(&plain, &e).unwrap();
        let id = sw_seal::Identity::create("테스트 봉인", None, None).unwrap();
        let sealed = sw_match::xmp::seal_with_print(plain, &id, "봉인", &print).unwrap();
        let ph = signed_photo();
        let rt = check_returned(&e, &e, &[Original { print, pdf: Some(sealed.clone()) }], &[ph.clone()], None).unwrap();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 80).encode_image(&image::DynamicImage::ImageRgba8(ph).to_rgb8()).unwrap();
        let out = restore(&sealed, &rt, &[("photo-1.jpg".into(), jpeg)], "2026-11-29", &fonts()).unwrap();
        assert_eq!(sw_seal::verify(&out).unwrap().status, sw_seal::Status::None);
        // the restored copy is a new document: it does not carry the original's fingerprint
        assert!(sw_match::xmp::get_print(&out).is_none(), "the original's sw:print came along");
        let n = names(&out);
        assert!(n.contains(&"original.pdf".to_string()) && n.contains(&"photo-1.jpg".to_string()), "{n:?}");
        assert_eq!(sw_seal::verify(&attached(&out, "original.pdf")).unwrap().status, sw_seal::Status::Intact);
        // the stamp is on the restored page: red pixels near 504, 729.6 pt
        let r = sw_render::render_page(&out, 0, 1.0).unwrap();
        let red = (480..530).flat_map(|x| (705..755).map(move |y| (x, y))).filter(|&(x, y)| {
            let p = r.get_pixel(x, y);
            p[0] > 150 && p[1] < 100 && p[2] < 100
        }).count();
        assert!(red > 40, "{red}");
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn refuses_when_changed() {
        let e = paddle();
        let pdf = image_pdf(&page(LEASE));
        let print = build_print(&pdf, &e).unwrap();
        let mut l = LEASE.to_vec();
        l[3] = "보증금 38,000,000원";
        let rt = check_returned(&e, &e, &[Original { print, pdf: Some(pdf.clone()) }], &[photo(&page(&l), 1.0, 0.5, 85)], None).unwrap();
        assert!(matches!(restore(&pdf, &rt, &[], "2026-11-29", &fonts()), Err(sw_match::Error::Refused(_))));
    }
}
