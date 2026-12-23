//! `paper_render <jobs.tsv> <long side px>`: pages drawn to PNG for the paper bench (tools/doc-bench/paper). Each line is
//! `pdf <tab> page (0-based; past the end: the last page) <tab> out.png`. Prints counts only, never a file's name.
use std::sync::atomic::{AtomicUsize, Ordering};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let side: f32 = a[2].parse().unwrap();
    let text = std::fs::read_to_string(&a[1]).unwrap();
    let jobs: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect()).collect();
    let (next, bad) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::panic::set_hook(Box::new(|_| {}));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| while let Some(j) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                if std::path::Path::new(j[2]).exists() {
                    continue;
                }
                let ok = std::panic::catch_unwind(|| {
                    let doc = sw_render::RenderDoc::open(std::fs::read(j[0]).ok()?).ok()?;
                    let i = j[1].parse::<usize>().ok()?.min(doc.page_count().checked_sub(1)?);
                    let (w, h) = doc.page_size(i).ok()?;
                    doc.render(i, side / w.max(h).max(1.0)).ok()?.save(j[2]).ok()
                });
                if !matches!(ok, Ok(Some(()))) {
                    bad.fetch_add(1, Ordering::Relaxed);
                }
            });
        }
    });
    println!("pages {} failed {}", jobs.len(), bad.into_inner());
}
