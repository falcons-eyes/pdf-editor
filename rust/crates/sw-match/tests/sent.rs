use std::collections::HashSet;
use sw_match::sent::{all_sent, cleanup, keep_sent, on_export, sent_for, SentEntry};
use sw_model::Prefs;
use sw_ocr::{FieldRead, FieldRequest, OcrEngine, OcrPage, OcrRequest};

fn home() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let d = std::env::temp_dir().join(format!("sw-match-sent-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::env::set_var("PDFE_HOME_OVERRIDE", &d);
    d
}

fn prefs(json: &str) -> Prefs {
    serde_json::from_str(json).unwrap()
}

struct Blind;
impl OcrEngine for Blind {
    fn read(&self, r: &OcrRequest) -> sw_ocr::Result<OcrPage> {
        Ok(OcrPage { width: r.image.width(), height: r.image.height(), lines: vec![], engine: "blind" })
    }
    fn read_field(&self, _: &FieldRequest) -> sw_ocr::Result<FieldRead> {
        Ok(FieldRead::default())
    }
    fn name(&self) -> &'static str {
        "blind"
    }
}

fn pdf() -> Vec<u8> {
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
fn keeps_and_lists_a_copy_once() {
    let h = home();
    let p = prefs("{}");
    let e = keep_sent(&h, &p, "doc1", b"%PDF-one", false, Some("한빛카페")).unwrap().unwrap();
    assert!(h.join("sent").join(format!("{}.pdf", e.sha256)).exists());
    keep_sent(&h, &p, "doc1", b"%PDF-one", false, None).unwrap();
    assert_eq!(sent_for(&h, "doc1").len(), 1);
    assert_eq!(sent_for(&h, "doc1")[0].to.as_deref(), Some("한빛카페"));
}

#[test]
fn keep_sent_off_writes_nothing() {
    let h = home();
    assert!(keep_sent(&h, &prefs(r#"{"keepSent": false}"#), "d", b"x", false, None).unwrap().is_none());
    assert!(!h.join("sent").exists());
}

#[test]
fn cleanup_drops_old_and_orphaned() {
    let h = home();
    let p = prefs("{}");
    keep_sent(&h, &p, "live", b"a", false, None).unwrap();
    keep_sent(&h, &p, "gone", b"b", false, None).unwrap();
    // age one entry by rewriting its time
    let idx = h.join("sent").join("index.json");
    let mut list: Vec<SentEntry> = serde_json::from_slice(&std::fs::read(&idx).unwrap()).unwrap();
    list[0].at_unix -= 400 * 86_400;
    std::fs::write(&idx, serde_json::to_vec(&list).unwrap()).unwrap();
    let live: HashSet<String> = ["live".to_string()].into();
    let removed = cleanup(&h, 365, &live).unwrap();
    assert_eq!(removed, 2, "the 400-day-old one and the one whose doc is gone");
    assert!(all_sent(&h).is_empty());
}

#[test]
fn on_export_keeps_copy_and_print() {
    let h = home();
    let e = on_export(&h, &prefs("{}"), "doc9", &pdf(), true, None, &Blind).unwrap().unwrap();
    assert!(e.sealed);
    let k = sw_index::index_key(&h).unwrap();
    assert_eq!(sw_match::records::load_records(&h, &k).len(), 1);
}

#[test]
fn keep_sent_pref_is_read_and_kept() {
    use sw_match::sent::keep_sent_enabled;
    assert!(keep_sent_enabled(&prefs(r#"{"lang":"ko"}"#)));
    let off = prefs(r#"{"lang":"ko","keepSent":false}"#);
    assert!(!keep_sent_enabled(&off));
    assert!(serde_json::to_string(&off).unwrap().contains(r#""keepSent":false"#));
}
