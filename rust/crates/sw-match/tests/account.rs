use sw_index::fields::extract_fields;
use sw_index::search::{Index, Source};
use sw_match::account::{check_accounts, message};
use sw_model::PageText;

fn home() -> std::path::PathBuf {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let d = std::env::temp_dir().join(format!("sw-match-acct-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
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
        for c in l.chars() {
            t.push_char(c, None);
        }
    }
    t
}

const BANKBOOK: &[&str] = &["한빛은행 보통예금 통장", "예금주 새벽상점", "사업자등록번호 123-45-67891", "계좌번호 110-234-567890"];

fn setup(invoice: &[&str]) -> (std::path::PathBuf, Index) {
    let h = home();
    let mut ix = Index::open(&h).unwrap();
    let f = extract_fields(&text(BANKBOOK), ix.key());
    ix.add_page("bankbook", 0, Source::Ocr, &text(BANKBOOK), "a").unwrap();
    ix.add_fields("bankbook", f, "2026-06-15T09:00:00Z").unwrap();
    let f = extract_fields(&text(invoice), ix.key());
    ix.add_fields("invoice", f, "2026-11-29T09:00:00Z").unwrap();
    (h, ix)
}

#[test]
fn changed_account_warns() {
    let inv: &[&str] = &["청구서", "공급자 새벽상점 사업자등록번호 123-45-67891", "입금계좌 새벽은행 333-444-555666", "합계 4,200,000원"];
    let (_h, ix) = setup(inv);
    let f = ix.fields("invoice").unwrap().clone();
    let w = check_accounts(&ix, "invoice", &f);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!((w[0].last4_now.as_str(), w[0].last4_before.as_str()), ("5666", "7890"));
    assert_eq!(message(&w[0]), "이 청구서의 계좌(새벽은행 …-5666)가 6월에 받은 이 거래처 통장 사본(한빛은행 …-7890)과 달라요. 송금 전에 전화로 확인하세요.");
}

#[test]
fn same_account_is_quiet() {
    let inv: &[&str] = &["청구서", "공급자 새벽상점 사업자등록번호 123-45-67891", "입금계좌 한빛은행 110-234-567890"];
    let (_h, ix) = setup(inv);
    let f = ix.fields("invoice").unwrap().clone();
    assert!(check_accounts(&ix, "invoice", &f).is_empty());
}

#[test]
fn unknown_counterparty_is_quiet() {
    let inv: &[&str] = &["청구서", "공급자 누리상사 사업자등록번호 214-86-97317", "입금계좌 누리은행 333-444-555666"];
    let (_h, ix) = setup(inv);
    let f = ix.fields("invoice").unwrap().clone();
    assert!(check_accounts(&ix, "invoice", &f).is_empty());
}

#[test]
fn fields_hold_no_plain_account() {
    let (h, mut ix) = setup(&["청구서", "입금계좌 새벽은행 333-444-555666"]);
    ix.save().unwrap();
    let raw = std::fs::read_to_string(h.join("index").join("fields.jsonl")).unwrap();
    assert!(!raw.contains("333-444-555666") && !raw.contains("110-234-567890"), "{raw}");
}
