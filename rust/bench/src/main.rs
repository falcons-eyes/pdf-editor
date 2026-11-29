//! sw-bench: the Rust side of the benchmarks in RESULTS.md. One case per process (so `/usr/bin/time -l` gives the
//! case's peak memory), warm-up runs, then timed runs; writes `out/rust/<case>.json` and the outputs that
//! `js/compare.mjs` checks against the current app's (PNGs, PDFs, findings).
//!
//! ```text
//! cargo build --release -p sw-bench --features render,pdf,seal
//! target/release/sw-bench <case> [--runs 10] [--warmup 2] [--fixtures rust/bench/fixtures] [--out rust/bench/out/rust]
//! target/release/sw-bench list
//! target/release/sw-bench wait-window --pid N   # macOS: prints the epoch ms when process N shows a window
//! ```
//! No network, no data store: inputs come from the fixtures folder only.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;

mod cases;
#[cfg(target_os = "macos")]
mod winwait;

pub struct Ctx {
    pub fixtures: PathBuf,
    pub out: PathBuf,
    pub runs: usize,
    pub warmup: usize,
}

impl Ctx {
    pub fn read(&self, name: &str) -> Vec<u8> {
        let p = self.fixtures.join(name);
        std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e} (run js/gen-fixtures.mjs first)", p.display()))
    }
    pub fn json(&self, name: &str) -> Value {
        serde_json::from_slice(&self.read(name)).expect("fixture json")
    }
    pub fn write(&self, name: &str, bytes: &[u8]) -> usize {
        let p = self.out.join(name);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(&p, bytes).unwrap();
        bytes.len()
    }
    pub fn png(&self, name: &str, img: &image::RgbaImage) {
        let p = self.out.join(name);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        img.save(&p).unwrap();
    }
    /// Warm-up runs, then timed runs (milliseconds); returns the times and the last result.
    pub fn bench<T>(&self, mut f: impl FnMut() -> T) -> (Vec<f64>, T) {
        for _ in 0..self.warmup {
            std::hint::black_box(f());
        }
        let mut times = Vec::with_capacity(self.runs);
        let mut last = None;
        for _ in 0..self.runs.max(1) {
            let t0 = Instant::now();
            let r = std::hint::black_box(f());
            times.push(t0.elapsed().as_secs_f64() * 1000.0);
            last = Some(r);
        }
        (times, last.unwrap())
    }
}

pub fn stats(xs: &[f64]) -> Value {
    let mut s = xs.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    let median = if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 };
    let rank = |p: f64| s[((p * n as f64).ceil() as usize).clamp(1, n) - 1]; // nearest rank, as js/common.mjs
    json!({ "n": n, "median": median, "p95": rank(0.95), "min": s[0], "max": s[n - 1], "mean": s.iter().sum::<f64>() / n as f64 })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let ctx = Ctx {
        fixtures: flag("--fixtures").map(PathBuf::from).unwrap_or_else(|| here.join("fixtures")),
        out: flag("--out").map(PathBuf::from).unwrap_or_else(|| here.join("out").join("rust")),
        runs: flag("--runs").and_then(|v| v.parse().ok()).unwrap_or(10),
        warmup: flag("--warmup").and_then(|v| v.parse().ok()).unwrap_or(2),
    };
    let case = args.first().map(String::as_str).unwrap_or("list");
    #[cfg(target_os = "macos")]
    if case == "wait-window" {
        std::process::exit(winwait::main(&args[1..]));
    }
    if case == "roundtrip" {
        #[cfg(feature = "ocr")]
        {
            let files = sw_ocr::paddle::models::ModelFiles::in_dir(&sw_ocr::paddle::models::ModelFiles::default_dir());
            let e = sw_ocr::paddle::PaddleEngine::load(&files, Default::default()).expect("paddle models (run crates/sw-ocr/fetch-models.sh)");
            let seed = flag("--seed").and_then(|v| v.parse().ok()).unwrap_or(2);
            let outs = sw_bench::ocr::roundtrip::run_cases(&e, seed, &ctx.out.join("roundtrip"));
            let (md, json) = sw_bench::ocr::roundtrip::report(&outs);
            println!("{md}");
            ctx.write("roundtrip.json", serde_json::to_string_pretty(&json).unwrap().as_bytes());
            return;
        }
        #[cfg(not(feature = "ocr"))]
        {
            eprintln!("roundtrip: build with --features ocr");
            std::process::exit(3);
        }
    }
    if case == "ocr" {
        #[cfg(feature = "ocr")]
        {
            let (md, json) = sw_bench::ocr::run(flag("--seed").and_then(|v| v.parse().ok()).unwrap_or(1));
            println!("{md}");
            ctx.write("ocr.json", serde_json::to_string_pretty(&json).unwrap().as_bytes());
            return;
        }
        #[cfg(not(feature = "ocr"))]
        {
            eprintln!("ocr: build with --features ocr");
            std::process::exit(3);
        }
    }
    let all = cases::all();
    if case == "list" {
        for (id, title, avail) in &all {
            println!("{id:5} {} {title}", if *avail { "yes" } else { "no " });
        }
        return;
    }
    let Some((_, title, avail)) = all.iter().find(|(id, _, _)| *id == case) else {
        eprintln!("unknown case {case}; try `sw-bench list`");
        std::process::exit(2);
    };
    if !avail {
        eprintln!("{case}: the crate it needs is not enabled (build with --features render,pdf,seal)");
        std::process::exit(3);
    }
    std::fs::create_dir_all(&ctx.out).unwrap();
    let (times, out) = cases::run(case, &ctx);
    let st = stats(&times);
    println!(
        "{case:5} median {:>9.1} ms  p95 {:>9.1} ms  {title}",
        st["median"].as_f64().unwrap(),
        st["p95"].as_f64().unwrap()
    );
    let mut res = json!({
        "case": case, "title": title, "side": "rust", "times": times, "out": out,
        "env": { "profile": if cfg!(debug_assertions) { "debug" } else { "release" }, "runs": ctx.runs, "warmup": ctx.warmup,
                 "features": cases::features() },
    });
    for (k, v) in st.as_object().unwrap() {
        res[k] = v.clone();
    }
    ctx.write(&format!("{case}.json"), serde_json::to_string_pretty(&res).unwrap().as_bytes());
}
