use imageproc::geometric_transformations::Projection;
use sw_match::align::homography;
use sw_match::pair::{pair_pages, Returned};
use sw_match::print::{minhash, DocPrint, LinePrint, PagePrint};

fn lp(t: &str, i: usize) -> LinePrint {
    use sha2::Digest;
    let y = 0.05 + i as f32 * 0.04;
    LinePrint { text: t.into(), bbox: [0.1, y, 0.8, y + 0.03], digest: sha2::Sha256::digest(t.as_bytes()).into(), minhash: minhash(t) }
}

fn doc(pages: &[&[&str]]) -> DocPrint {
    DocPrint {
        version: 1,
        pages: pages.iter().enumerate().map(|(p, ls)| PagePrint { page: p, size_pt: (595.0, 842.0), lines: ls.iter().enumerate().map(|(i, t)| lp(t, i)).collect(), ink_hash: 0 }).collect(),
        doc_digest: [pages.len() as u8; 32],
    }
}

fn returned(lines: &[&str]) -> Returned {
    Returned::from_lines(lines.iter().enumerate().map(|(i, t)| (t.to_string(), [[50.0, 40.0 * i as f32], [500.0, 40.0 * i as f32], [500.0, 40.0 * i as f32 + 30.0], [50.0, 40.0 * i as f32 + 30.0]])).collect())
}

const LEASE_P1: &[&str] = &["부동산 임대차 계약서", "임대인 김하늘 임차인 이도윤", "소재지 서울특별시 종로구 세종대로 12", "보증금 30,000,000원", "월세 500,000원 매월 25일 지급"];
const LEASE_P2: &[&str] = &["특약사항", "임차인은 계약 기간 중 해지할 수 있다", "관리비는 임차인이 부담한다", "2026년 11월 29일", "임대인 서명 임차인 서명"];
const QUOTE: &[&str] = &["견적서", "공급자 새벽상점 사업자번호 123-45-67891", "품목 욕실 타일 시공", "합계 4,200,000원", "납기 2026년 12월 20일"];

#[test]
fn pairs_the_right_page() {
    let originals = [doc(&[QUOTE]), doc(&[LEASE_P1, LEASE_P2]), doc(&[&["영수증", "합계 12,000원"]])];
    let r = returned(&["특약사항", "임차인은 계약 기간 중 해지할 수 있다", "관리비는 임차인이 부담한다", "2O26년 11월 29일", "임대인 서명 임차인 서명"]);
    let (pairs, _) = pair_pages(&originals, &[r]);
    let p = pairs[0].as_ref().expect("a pair");
    assert_eq!((p.original_doc, p.original_page), (1, 1));
    assert!(p.share >= 0.8, "{}", p.share);
}

#[test]
fn right_version_among_three() {
    let mut v1 = LEASE_P1.to_vec();
    v1[3] = "보증금 20,000,000원";
    let mut v2 = LEASE_P1.to_vec();
    v2[4] = "월세 600,000원 매월 25일 지급";
    let originals = [doc(&[&v1]), doc(&[&v2]), doc(&[LEASE_P1])];
    let (pairs, _) = pair_pages(&originals, &[returned(LEASE_P1)]);
    assert_eq!(pairs[0].as_ref().unwrap().original_doc, 2);
}

#[test]
fn reordered_and_missing_pages() {
    let p3: &[&str] = &["별지 목록", "열쇠 2개", "주차 1대"];
    let originals = [doc(&[LEASE_P1, LEASE_P2, p3])];
    let (pairs, missing) = pair_pages(&originals, &[returned(LEASE_P2), returned(LEASE_P1)]);
    assert_eq!(pairs[0].as_ref().unwrap().original_page, 1);
    assert_eq!(pairs[1].as_ref().unwrap().original_page, 0);
    assert_eq!(missing, vec![(0, 2)]);
}

#[test]
fn unrelated_photo_is_nomatch() {
    let originals = [doc(&[LEASE_P1, LEASE_P2])];
    let (pairs, _) = pair_pages(&originals, &[returned(&["점심 메뉴", "김치찌개 9,000원", "된장찌개 8,000원"])]);
    assert!(pairs[0].is_none());
}

#[test]
fn homography_recovers_a_known_warp() {
    let truth = Projection::from_control_points([(0.0, 0.0), (600.0, 0.0), (600.0, 800.0), (0.0, 800.0)], [(40.0, 60.0), (630.0, 20.0), (660.0, 850.0), (10.0, 790.0)]).unwrap();
    let mut pairs = Vec::new();
    let mut s = 7u64;
    for i in 0..60 {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let p = ((s % 600) as f32, ((s >> 16) % 800) as f32);
        let q = truth * p;
        let q = if i % 5 == 0 { (q.0 + 90.0, q.1 - 70.0) } else { q }; // 20% outliers
        pairs.push(([p.0, p.1], [q.0, q.1]));
    }
    let h = homography(&pairs, 500, 3.0).expect("a fit");
    for (x, y) in [(100.0, 100.0), (500.0, 700.0), (300.0, 400.0)] {
        let (a, b) = (h * (x, y), truth * (x, y));
        assert!((a.0 - b.0).abs() <= 1.5 && (a.1 - b.1).abs() <= 1.5, "{a:?} vs {b:?}");
    }
}
