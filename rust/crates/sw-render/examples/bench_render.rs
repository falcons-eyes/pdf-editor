//! Rough timings: render each page at 1x and 2x, thumbnails, text runs, hidden text check, fingerprint, picture.
//!
//!   cargo run -p sw-render --release --example bench_render -- <file.pdf>...

use std::time::Instant;
use sw_render::RenderDoc;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn time<T>(n: usize, mut f: impl FnMut() -> T) -> f64 {
    let _ = f(); // warm up (fonts, CMaps, system font map)
    median((0..n).map(|_| {
        let t = Instant::now();
        std::hint::black_box(f());
        t.elapsed().as_secs_f64() * 1000.0
    }).collect())
}

fn main() {
    println!("{:<34} {:>5} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}", "file", "pages", "1x ms/pg", "2x ms/pg", "1x sess", "2x sess", "thumb/pg", "text/pg", "hidden", "picture");
    for f in std::env::args().skip(1) {
        let bytes = std::fs::read(&f).unwrap();
        let doc = RenderDoc::open(bytes.clone()).unwrap();
        let n = doc.page_count();
        let pages: Vec<usize> = (0..n.min(20)).collect();
        let k = pages.len() as f64;
        let r1 = time(5, || pages.iter().for_each(|&i| { doc.render(i, 1.0).unwrap(); })) / k;
        let r2 = time(5, || pages.iter().for_each(|&i| { doc.render(i, 2.0).unwrap(); })) / k;
        let s1 = time(5, || { let s = doc.session(); pages.iter().for_each(|&i| { s.render(i, 1.0).unwrap(); }) }) / k;
        let s2 = time(5, || { let s = doc.session(); pages.iter().for_each(|&i| { s.render(i, 2.0).unwrap(); }) }) / k;
        let th = time(5, || doc.thumbnails(&pages, 208)) / k;
        let tx = time(5, || pages.iter().for_each(|&i| { doc.text_runs(i).unwrap(); })) / k;
        let hid = time(5, || doc.hidden_text());
        let pic = time(3, || doc.page_picture(0, &[]).unwrap());
        let name = std::path::Path::new(&f).file_name().unwrap().to_string_lossy().to_string();
        println!("{:<34} {:>5} {:>9.1} {:>9.1} {:>9.1} {:>9.1} {:>9.1} {:>9.2} {:>9.1} {:>9.1}", name, n, r1, r2, s1, s2, th, tx, hid, pic);
    }
}
