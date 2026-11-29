use sw_index::search::{Index, Source};
use sw_model::{CharQuad, PageText};

fn home() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("sw-index-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::env::set_var("PDFE_HOME_OVERRIDE", &d);
    d
}

fn text(lines: &[&str]) -> PageText {
    let mut t = PageText::default();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            t.push_char('\n', None);
        }
        for (k, c) in l.chars().enumerate() {
            let (x, y) = (50.0 + 10.0 * k as f32, 50.0 + 20.0 * i as f32);
            t.push_char(c, Some(CharQuad { quad: [[x, y], [x + 9.0, y], [x + 9.0, y + 14.0], [x, y + 14.0]], estimated: false }));
        }
    }
    t
}

fn sample(h: &std::path::Path) -> Index {
    let mut ix = Index::open(h).unwrap();
    ix.add_page("lease", 0, Source::Ocr, &text(&["부동산 임대차 계약서", "임대인 김하늘", "보증금 3,O00,000원", "주민등록번호 900101-1234567"]), "s1").unwrap();
    ix.add_page("quote", 0, Source::TextLayer, &text(&["Quotation for Northwind Cafe", "합계 4,200,000원"]), "s2").unwrap();
    ix
}

#[test]
fn finds_words_in_scans_and_text() {
    let h = home();
    let ix = sample(&h);
    let hits = ix.search("임대차", 10);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].doc_id, "lease");
    assert_eq!(hits[0].source, Source::Ocr);
    assert!(!hits[0].boxes.is_empty());
    assert_eq!(ix.search("northwind", 10)[0].doc_id, "quote");
}

#[test]
fn chosung_query() {
    let h = home();
    let hits = sample(&h).search("ㄱㅎㄴ", 10);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(hits[0].snippet.contains("김하늘"));
}

#[test]
fn ocr_confusion_query() {
    let h = home();
    let hits = sample(&h).search("3,000,000", 10);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].doc_id, "lease");
}

#[test]
fn full_rrn_found_prefix_not() {
    let h = home();
    let ix = sample(&h);
    assert_eq!(ix.search("900101-1234567", 10).len(), 1);
    assert!(ix.search("900101", 10).is_empty());
    let snip = &ix.search("900101-1234567", 10)[0].snippet;
    assert!(!snip.contains("1234567") && !snip.contains("900101"), "{snip}");
}

#[test]
fn index_files_hold_no_pii_plaintext() {
    let h = home();
    let mut ix = sample(&h);
    ix.save().unwrap();
    for e in std::fs::read_dir(h.join("index")).unwrap().flatten() {
        let b = std::fs::read(e.path()).unwrap();
        for needle in ["900101", "1234567"] {
            assert!(!b.windows(needle.len()).any(|w| w == needle.as_bytes()), "{needle} in {:?}", e.path());
        }
    }
}

#[test]
fn deleted_doc_leaves_no_records() {
    let h = home();
    let mut ix = sample(&h);
    ix.remove_doc("lease").unwrap();
    ix.save().unwrap();
    let ix = Index::open(&h).unwrap();
    assert!(ix.search("임대차", 10).is_empty());
    let raw = std::fs::read_to_string(h.join("index").join("pages.jsonl")).unwrap();
    assert!(!raw.contains("lease"));
}

#[test]
fn reopened_index_still_finds() {
    let h = home();
    let mut ix = sample(&h);
    ix.save().unwrap();
    assert_eq!(Index::open(&h).unwrap().search("보증금", 10).len(), 1);
}

#[test]
fn index_time_per_page() {
    let h = home();
    let mut ix = Index::open(&h).unwrap();
    let lines: Vec<String> = (0..40).map(|i| format!("제{i}조 임차인은 계약 기간 중 보증금 {i},000,000원을 지급한다 Article {i}")).collect();
    let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
    let t = text(&refs);
    let start = std::time::Instant::now();
    for p in 0..10 {
        ix.add_page("big", p, Source::TextLayer, &t, "s").unwrap();
    }
    let per = start.elapsed().as_secs_f32() * 1000.0 / 10.0;
    assert!(per <= 50.0, "{per} ms per page");
}

#[test]
fn clear_removes_everything() {
    let h = home();
    let mut ix = sample(&h);
    ix.save().unwrap();
    ix.clear().unwrap();
    assert!(Index::open(&h).unwrap().search("임대차", 10).is_empty());
}

#[test]
fn pii_found_without_spaces() {
    let spans = sw_index::pii::pii_spans("주민등록번호920315-2345678입금계좌새벽은행333-444-555666사업자123-45-67891");
    let kinds: Vec<_> = spans.iter().map(|(_, k)| *k).collect();
    assert_eq!(kinds, vec![sw_index::pii::PiiKind::Rrn, sw_index::pii::PiiKind::Account], "{spans:?}");
}
