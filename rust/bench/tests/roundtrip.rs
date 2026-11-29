#![cfg(feature = "ocr")]
use sw_bench::ocr::roundtrip::{run_cases, variants};

#[test]
fn variants_are_deterministic() {
    let (a, b) = (variants(2), variants(2));
    assert_eq!(a.len(), 5);
    assert!(a.iter().zip(&b).all(|(x, y)| x.deg == y.deg && x.sigma == y.sigma && x.ink_dx == y.ink_dx));
}

#[test]
#[ignore = "needs models: run crates/sw-ocr/fetch-models.sh"]
fn every_case_passes_on_seed_1() {
    let files = sw_ocr::paddle::models::ModelFiles::in_dir(&sw_ocr::paddle::models::ModelFiles::default_dir());
    let e = sw_ocr::paddle::PaddleEngine::load(&files, Default::default()).unwrap();
    let outs = run_cases(&e, 1, &std::env::temp_dir().join("sw-bench-rt-test"));
    let failed: Vec<_> = outs.iter().filter(|o| !o.pass).collect();
    assert!(failed.is_empty(), "{failed:#?}");
}
