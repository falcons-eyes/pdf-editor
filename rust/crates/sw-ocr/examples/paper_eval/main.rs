//! `cargo run --release -p sw-ocr --example paper_eval -- <manifest.csv>... [--fails out.csv] [--one]`: how well
//! [`sw_ocr::rectify::find_paper`] finds the sheet in labelled photos. Each manifest line is
//! `path,x0,y0,x1,y1,x2,y2,x3,y3`, the true corners clockwise from the sheet's top-left, in photo pixels (EXIF
//! orientation already applied). Prints the share found, the mean IoU (a miss counts 0), the share with IoU ≥ 0.9
//! and ≥ 0.95, and the time per photo spent finding (decoding excluded).

use std::time::Instant;

type Quad = [[f32; 2]; 4];

mod iou;
use iou::iou;

struct Row {
    path: String,
    score: f32,
    found: Option<Quad>,
    ms: f64,
}

fn run(path: &str, truth: &Quad) -> Option<Row> {
    let img = match image::open(path) {
        Ok(i) => i.into_rgba8(),
        Err(e) => {
            eprintln!("{path}: {e}");
            return None;
        }
    };
    let t = Instant::now();
    let got = sw_ocr::rectify::find_paper(&img);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    Some(Row { path: path.to_string(), score: got.as_ref().map(|q| iou(q, truth)).unwrap_or(0.0), found: got, ms })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let fails = args.iter().position(|a| a == "--fails").map(|i| args[i + 1].clone());
    let manifests: Vec<&String> = args.iter().enumerate().filter(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--fails")).map(|(_, a)| a).collect();
    // one photo at a time: the time a phone takes, not the most photos a second
    let one = args.iter().any(|a| a == "--one");
    let mut bad = String::new();
    for m in manifests {
        let jobs: Vec<(String, Quad)> = std::fs::read_to_string(m).expect("manifest").lines().filter(|l| !l.trim().is_empty()).map(|line| {
            let f: Vec<&str> = line.split(',').collect();
            let v: Vec<f32> = f[1..9].iter().map(|s| s.trim().parse().unwrap()).collect();
            (f[0].to_string(), [[v[0], v[1]], [v[2], v[3]], [v[4], v[5]], [v[6], v[7]]])
        }).collect();
        let threads = if one { 1 } else { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) };
        let next = std::sync::atomic::AtomicUsize::new(0);
        let rows = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((p, t)) = jobs.get(i) else { break };
                    if let Some(r) = run(p, t) {
                        rows.lock().unwrap().push(r);
                    }
                });
            }
        });
        let rows = rows.into_inner().unwrap();
        let n = rows.len().max(1) as f64;
        let pct = |k: usize| 100.0 * k as f64 / n;
        let mut ms: Vec<f64> = rows.iter().map(|r| r.ms).collect();
        ms.sort_by(|a, b| a.total_cmp(b));
        println!("{m}\n  photos {}  found {:.1}%  mean IoU {:.3}  IoU≥0.9 {:.1}%  IoU≥0.95 {:.1}%  time median {:.1} ms  p95 {:.1} ms (on {threads} threads at once)",
            rows.len(), pct(rows.iter().filter(|r| r.found.is_some()).count()), rows.iter().map(|r| r.score as f64).sum::<f64>() / n,
            pct(rows.iter().filter(|r| r.score >= 0.9).count()), pct(rows.iter().filter(|r| r.score >= 0.95).count()),
            ms.get(ms.len() / 2).copied().unwrap_or(0.0), ms.get(ms.len() * 95 / 100).copied().unwrap_or(0.0));
        for r in rows.iter().filter(|r| r.score < 0.9) {
            let q = r.found.map(|q| q.iter().map(|p| format!("{:.0},{:.0}", p[0], p[1])).collect::<Vec<_>>().join(",")).unwrap_or_else(|| "none".into());
            bad.push_str(&format!("{},{:.3},{q}\n", r.path, r.score));
        }
    }
    if let Some(p) = fails {
        std::fs::write(p, bad).unwrap();
    }
}
