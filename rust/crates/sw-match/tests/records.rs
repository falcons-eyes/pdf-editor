use sw_match::print::{minhash, DocPrint, LinePrint, PagePrint};
use sw_match::records::{load_records, save_record};
use sw_match::xmp::{get_print, put_print, seal_with_print};
use sw_match::Error;

fn home() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("sw-match-rec-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::env::set_var("PDFE_HOME_OVERRIDE", &d);
    d
}
fn rand_tag() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64
}

fn line(t: &str, y: f32) -> LinePrint {
    use sha2::Digest;
    LinePrint { text: t.into(), bbox: [0.1, y, 0.6, y + 0.03], digest: sha2::Sha256::digest(t.as_bytes()).into(), minhash: minhash(t) }
}

fn print() -> DocPrint {
    DocPrint {
        version: 1,
        pages: vec![PagePrint {
            page: 0,
            size_pt: (595.0, 842.0),
            lines: vec![line("임대차 계약서", 0.1), line("보증금 30,000,000원", 0.3), line("임차인 주민등록번호 900101-1234567", 0.4)],
            ink_hash: 0x0123_4567_89ab_cdef,
        }],
        doc_digest: [7; 32],
    }
}

fn one_page_pdf() -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut doc = Document::with_version("1.7");
    let c = doc.add_object(Stream::new(dictionary! {}, b"0 0 m".to_vec()));
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", cat);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn print_roundtrips_through_xmp() {
    let p = print();
    let pdf = put_print(&one_page_pdf(), &p).unwrap();
    let h = get_print(&pdf).expect("print hashes");
    assert_eq!(h.doc_digest, p.doc_digest);
    assert_eq!(h.pages[0].lines.len(), 3);
    assert_eq!(h.pages[0].lines[1].minhash, p.pages[0].lines[1].minhash);
    assert_eq!(h.pages[0].ink_hash, p.pages[0].ink_hash);
}

#[test]
fn xmp_holds_no_text() {
    let pdf = put_print(&one_page_pdf(), &print()).unwrap();
    for t in ["보증금", "900101", "임대차"] {
        let utf8 = t.as_bytes();
        let utf16: Vec<u8> = t.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
        assert!(!pdf.windows(utf8.len()).any(|w| w == utf8), "{t} in UTF-8");
        assert!(!pdf.windows(utf16.len()).any(|w| w == utf16.as_slice()), "{t} in UTF-16");
    }
}

#[test]
fn editing_the_print_breaks_the_seal() {
    let _h = home();
    let id = sw_seal::Identity::create("테스트 봉인", None, None).unwrap();
    let sealed = seal_with_print(one_page_pdf(), &id, "봉인", &print()).unwrap();
    assert_eq!(sw_seal::verify(&sealed).unwrap().status, sw_seal::Status::Intact);
    let mut bad = sealed.clone();
    let at = bad.windows(9).position(|w| w == b"sw:print>").expect("sw:print in the file") + 12;
    bad[at] = if bad[at] == b'A' { b'B' } else { b'A' };
    assert_ne!(sw_seal::verify(&bad).unwrap().status, sw_seal::Status::Intact);
}

#[test]
fn record_hides_pii_digits() {
    let h = home();
    let k = sw_index::index_key(&h).unwrap();
    let path = save_record(&h, &k, &print()).unwrap();
    let raw = std::fs::read(&path).unwrap();
    assert!(!raw.windows(6).any(|w| w == b"900101"));
    let back = load_records(&h, &k);
    assert_eq!(back.len(), 1);
    let p = back[0].as_ref().unwrap();
    let t = &p.pages[0].lines[2].text;
    assert!(!t.contains("900101") && t.contains('#'), "{t}");
    assert_eq!(p.pages[0].lines[1].text, "보증금 30,000,000원");
}

#[test]
fn tampered_print_record_is_ignored() {
    let h = home();
    let k = sw_index::index_key(&h).unwrap();
    let path = save_record(&h, &k, &print()).unwrap();
    let mut raw = std::fs::read(&path).unwrap();
    let n = raw.len();
    raw[n - 20] ^= 0x55;
    std::fs::write(&path, raw).unwrap();
    let back = load_records(&h, &k);
    assert!(matches!(back[0], Err(Error::Tampered(_))), "{:?}", back[0]);
}

#[test]
fn a_record_moved_to_another_name_does_not_open() {
    // the file name is the document digest: a record copied over another document's name must not pass as it
    let h = home();
    let k = sw_index::index_key(&h).unwrap();
    let path = save_record(&h, &k, &print()).unwrap();
    let other = path.with_file_name(format!("{}.bin", "ab".repeat(32)));
    std::fs::rename(&path, &other).unwrap();
    let back = load_records(&h, &k);
    assert_eq!(back.len(), 1);
    assert!(matches!(back[0], Err(Error::Tampered(_))), "{:?}", back[0].as_ref().map(|p| p.doc_digest));
}

#[test]
fn records_are_not_sealed_with_the_raw_index_key() {
    // the index key also keys the personal-number HMACs; records use a key derived from it for this one purpose
    use aes_gcm::aead::{Aead, KeyInit};
    let h = home();
    let k = sw_index::index_key(&h).unwrap();
    let path = save_record(&h, &k, &print()).unwrap();
    let raw = std::fs::read(&path).unwrap();
    let body = &raw[raw.iter().position(|&b| b == b'\n').unwrap() + 1..];
    let (nonce, ct) = body.split_at(12);
    let c = aes_gcm::Aes256Gcm::new((&k.0).into());
    assert!(c.decrypt(nonce.into(), ct).is_err(), "the raw index key opens the record");
}
