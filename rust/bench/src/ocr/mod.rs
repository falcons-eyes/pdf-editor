//! OCR benchmark: generated fixtures, scoring against the targets, the engine report.

pub mod fixtures;
pub mod roundtrip;
pub mod score;

use score::{report, score, score_bridge, score_with_priors, Targets};

/// Every engine this build and host can run: Paddle when its models verify, Vision on Apple platforms.
pub fn engines() -> Vec<Box<dyn sw_ocr::OcrEngine>> {
    let mut out: Vec<Box<dyn sw_ocr::OcrEngine>> = Vec::new();
    #[cfg(feature = "ocr")]
    {
        let files = sw_ocr::paddle::models::ModelFiles::in_dir(&sw_ocr::paddle::models::ModelFiles::default_dir());
        match sw_ocr::paddle::PaddleEngine::load(&files, Default::default()) {
            Ok(e) => out.push(Box::new(e)),
            Err(e) => eprintln!("paddle: {e} (run crates/sw-ocr/fetch-models.sh)"),
        }
    }
    #[cfg(target_vendor = "apple")]
    match sw_ocr::vision::VisionEngine::new() {
        Ok(e) => out.push(Box::new(e)),
        Err(e) => eprintln!("vision: {e}"),
    }
    out
}

/// `sw-bench ocr`: score every engine on the clean and photo sets (seed 1); returns the Markdown report and
/// the JSON written to `out/ocr.json`.
pub fn run(seed: u64) -> (String, serde_json::Value) {
    let (clean, photo) = (fixtures::clean_set(seed), fixtures::photo_set(seed));
    let mut rows: Vec<(&'static str, Targets, score::Score)> = Vec::new();
    for e in engines() {
        for (t, set) in [(Targets::CLEAN, &clean), (Targets::PHOTO, &photo)] {
            rows.push((e.name(), t, score(e.as_ref(), set)));
            let name: &'static str = if e.name() == "paddle" { "paddle + priors" } else { "vision + priors" };
            rows.push((name, t, score_with_priors(e.as_ref(), set)));
            let name: &'static str = if e.name() == "paddle" { "paddle bridge" } else { "vision bridge" };
            rows.push((name, t, score_bridge(e.as_ref(), set)));
        }
    }
    let json = serde_json::json!(rows
        .iter()
        .map(|(e, t, s)| serde_json::json!({
            "engine": e, "set": t.name, "found": s.found, "coveredMin": s.covered_min, "coveredMean": s.covered_mean,
            "cer": s.cer, "msP50": s.ms_per_page_p50, "msMax": s.ms_per_page_max, "failedReads": s.failed_reads, "misses": s.misses,
        }))
        .collect::<Vec<_>>());
    (report(&rows), json)
}
