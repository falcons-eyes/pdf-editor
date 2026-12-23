//! The reader of `tools/doc-bench/ocr`: page images in, what the app's OCR bridge returns out, one JSON line each.
//!
//! `cargo run --release -p sw-ocr --features vision --example ocr_bench -- --list <paths.txt> --out <out.jsonl>
//!    --engine paddle|vision|lab [--threads N]`
//!
//! `paddle` and `vision` take the bridge's path exactly (`Pipeline::run_photo`, the number candidates, the splice).
//! `lab` is the paddle engine rebuilt here from the crate's own detector maths and recognizer, with knobs, to try a
//! change or another model without editing `src`: `--det <onnx> --rec <onnx> --side N --thresh T --box B --unclip U
//! --minw W --pad P --native --spacep P --gap G --split H --stretch X --nosplice`; `--bands N` (any engine)
//! reads the page in N bands. With no knobs it is the engine as first measured: 960 px, and only the spaces that are the
//! best class. `--dettime` also times the detector alone on each page (960 px, and as the engine runs it now).

use image::{imageops, GrayImage, Luma, Rgba, RgbaImage};
use imageproc::geometry::min_area_rect;
use imageproc::point::Point;
use imageproc::region_labelling::{connected_components, Connectivity};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use sw_ocr::field::Check;
use sw_ocr::numbers::{number_candidates, splice_fields};
use sw_ocr::paddle::models::{load_dictionary, ModelFiles};
use sw_ocr::paddle::{rec, PaddleEngine};
use sw_ocr::pipeline::{PageResult, Pipeline, PipelineOptions};
use sw_ocr::types::order;
use sw_ocr::{CharBox, FieldRead, FieldRequest, OcrEngine, OcrLine, OcrPage, OcrRequest, Quad, Result};
use tract_onnx::prelude::*;

type Plan = Arc<TypedRunnableModel>;

struct Args(HashMap<String, String>);
impl Args {
    fn get(&self, k: &str) -> Option<&str> {
        self.0.get(k).map(String::as_str)
    }
    fn num(&self, k: &str, d: f32) -> f32 {
        self.get(k).map(|v| v.parse().unwrap_or_else(|_| panic!("--{k} {v}"))).unwrap_or(d)
    }
}

/// The detector with its constants as fields (`paddle/det.rs`).
struct LabDet {
    model: InferenceModel,
    plans: Mutex<HashMap<(u32, u32), Plan>>,
    side: u32,
    thresh: f32,
    box_thresh: f32,
    unclip: f32,
}

impl LabDet {
    fn detect(&self, img: &RgbaImage) -> Vec<Quad> {
        const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
        const STD: [f32; 3] = [0.229, 0.224, 0.225];
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return vec![];
        }
        let ratio = self.side as f32 / w.max(h) as f32;
        let r32 = |v: u32| (((v as f32 * ratio) / 32.0).round() as u32 * 32).max(32);
        let (rw, rh) = (r32(w), r32(h));
        let small = imageops::resize(img, rw, rh, imageops::FilterType::Triangle);
        let plane = (rw * rh) as usize;
        let mut data = vec![0f32; 3 * plane];
        for (i, p) in small.pixels().enumerate() {
            for (c, v) in [p[2], p[1], p[0]].into_iter().enumerate() {
                data[c * plane + i] = (v as f32 / 255.0 - MEAN[c]) / STD[c];
            }
        }
        let shape = [1, 3, rh as usize, rw as usize];
        let hit = self.plans.lock().unwrap().get(&(rw, rh)).cloned();
        let plan = hit.unwrap_or_else(|| {
            let m = self.model.clone().with_input_fact(0, f32::fact(shape).into()).unwrap();
            let p = m.into_optimized().expect("detector: optimise").into_runnable().expect("detector: plan");
            self.plans.lock().unwrap().insert((rw, rh), p.clone());
            p
        });
        let out = plan.run(tvec!(Tensor::from_shape(&shape, &data).unwrap().into())).expect("detector: run");
        let v = out[0].to_plain_array_view::<f32>().unwrap();
        let (ph, pw) = (v.shape()[2] as u32, v.shape()[3] as u32);
        let prob: Vec<f32> = v.iter().copied().collect();
        let (sx, sy) = (w as f32 / pw as f32, h as f32 / ph as f32);
        self.boxes(&prob, pw, ph).into_iter().map(|q| q.map(|p| [(p[0] * sx).clamp(0.0, w as f32), (p[1] * sy).clamp(0.0, h as f32)])).collect()
    }

    fn boxes(&self, prob: &[f32], pw: u32, ph: u32) -> Vec<Quad> {
        let bitmap = GrayImage::from_fn(pw, ph, |x, y| Luma([u8::from(prob[(y * pw + x) as usize] > self.thresh) * 255]));
        let labels = connected_components(&bitmap, Connectivity::Eight, Luma([0u8]));
        let mut comps: Vec<(Vec<Point<i32>>, f32)> = Vec::new();
        for (x, y, l) in labels.enumerate_pixels() {
            let l = l[0] as usize;
            if l == 0 {
                continue;
            }
            if comps.len() < l {
                comps.resize_with(l, || (Vec::new(), 0.0));
            }
            comps[l - 1].0.push(Point::new(x as i32, y as i32));
            comps[l - 1].1 += prob[(y * pw + x) as usize];
        }
        let dist = |p: [f32; 2], q: [f32; 2]| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt();
        let mut out = Vec::new();
        for (pts, sum) in comps.into_iter().filter(|c| !c.0.is_empty()).take(3000) {
            if sum / (pts.len() as f32) < self.box_thresh || pts.len() < 4 {
                continue;
            }
            let r = min_area_rect(&pts).map(|p| [p.x as f32, p.y as f32]);
            let (a, b) = (dist(r[0], r[1]), dist(r[1], r[2]));
            if a.min(b) < 3.0 {
                continue;
            }
            let d = a * b * self.unclip / (2.0 * (a + b));
            let c = [(r[0][0] + r[2][0]) / 2.0, (r[0][1] + r[2][1]) / 2.0];
            let u = [(r[1][0] - r[0][0]) / a.max(1e-6), (r[1][1] - r[0][1]) / a.max(1e-6)];
            let v = [(r[2][0] - r[1][0]) / b.max(1e-6), (r[2][1] - r[1][1]) / b.max(1e-6)];
            let (ha, hb) = (a / 2.0 + d, b / 2.0 + d);
            let at = |su: f32, sv: f32| [c[0] + u[0] * ha * su + v[0] * hb * sv, c[1] + u[1] * ha * su + v[1] * hb * sv];
            let q = [at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0)];
            if dist(q[0], q[1]).min(dist(q[1], q[2])) < 5.0 {
                continue;
            }
            out.push(order(q));
        }
        out
    }
}

struct Lab {
    det: LabDet,
    rec: rec::Recognizer,
    /// Pad lines narrower than this (at height 48) with the network's zero, as the model's own yml does.
    minw: u32,
    /// Grow each detected line by this share of its height, all round.
    pad: f32,
    /// Warp a line at its own height (up to 192) and let the resize to 48 average it, not the warp's point samples.
    native: bool,
    /// Add a space between two letters where the network gives a space at least this probability (0: only its best class).
    spacep: f32,
    /// Add a space where a run of blank columns between two letters is wider than this share of the line's height (0: off).
    gap: f32,
    /// Lines longer than this many heights are read in halves cut at a blank column (0: off).
    split: f32,
    /// Lines are read this much wider than they are: more frames a letter.
    stretch: f32,
}

/// Which columns of a flat line have ink (a clear step from the line's own background, away from its top and bottom edge).
fn ink_columns(line: &RgbaImage) -> Vec<bool> {
    let (w, h) = line.dimensions();
    let luma = |x, y| { let p = line.get_pixel(x, y); (p[0] as i32 * 77 + p[1] as i32 * 150 + p[2] as i32 * 29) >> 8 };
    let mut hist = [0u32; 256];
    (0..h).for_each(|y| (0..w).for_each(|x| hist[luma(x, y) as usize] += 1));
    let mut n = 0;
    let bg = (0..256).find(|&v| { n += hist[v]; 2 * n >= w * h }).unwrap_or(255) as i32;
    (0..w).map(|x| (h / 8..h - h / 8).any(|y| (luma(x, y) - bg).abs() > 60)).collect()
}

impl Lab {
    fn load(a: &Args) -> Lab {
        let f = ModelFiles::in_dir(&ModelFiles::default_dir());
        let det = a.get("det").map(PathBuf::from).unwrap_or(f.det);
        let rec_path = a.get("rec").map(PathBuf::from).unwrap_or(f.rec);
        let model = tract_onnx::onnx().with_ignore_output_shapes(true).with_ignore_value_info(true).model_for_path(&det).expect("detector: load");
        Lab {
            det: LabDet { model, plans: Mutex::default(), side: a.num("side", 960.0) as u32, thresh: a.num("thresh", 0.3), box_thresh: a.num("box", 0.6), unclip: a.num("unclip", 1.5) },
            rec: rec::Recognizer::load(&rec_path, load_dictionary(&f.rec_yml).unwrap()).expect("recogniser: load"),
            minw: a.num("minw", 0.0) as u32,
            pad: a.num("pad", 0.0),
            native: a.get("native").is_some(),
            spacep: a.num("spacep", 0.0),
            gap: a.num("gap", 0.0),
            split: a.num("split", 0.0),
            stretch: a.num("stretch", 1.0),
        }
    }

    /// A line longer than `split` heights, cut in two at the widest blank near its middle.
    fn cut(&self, img: &RgbaImage, q: &Quad) -> Option<[Quad; 2]> {
        let (line, back) = rec::warp_line(img, q, rec::HEIGHT);
        let w = line.width() as usize;
        if self.split == 0.0 || (w as f32) < self.split * rec::HEIGHT as f32 {
            return None;
        }
        let ink = ink_columns(&line);
        let (mut best, mut at, mut run) = (0, 0, 0);
        for x in w / 3..2 * w / 3 {
            run = if ink[x] { 0 } else { run + 1 };
            if run > best {
                (best, at) = (run, x - run / 2);
            }
        }
        (best >= 6).then(|| [rec::columns_to_quad(&back, 0.0, at as f32, rec::HEIGHT), rec::columns_to_quad(&back, at as f32, w as f32, rec::HEIGHT)])
    }

    fn read_quad(&self, img: &RgbaImage, q: Quad) -> Result<Option<OcrLine>> {
        let tall = ((q[3][0] - q[0][0]).hypot(q[3][1] - q[0][1]) + (q[2][0] - q[1][0]).hypot(q[2][1] - q[1][1])) / 2.0;
        let h = if self.native { (tall.round() as u32).clamp(rec::HEIGHT, 4 * rec::HEIGHT) } else { rec::HEIGHT };
        let (line, back) = rec::warp_line(img, &q, h);
        let l = if self.stretch == 1.0 {
            self.logits(&line)?
        } else {
            self.logits(&imageops::resize(&line, (line.width() as f32 * self.stretch).round().max(1.0) as u32, h, imageops::FilterType::Triangle))?
        };
        let d = self.rec.greedy(&l);
        if d.text.trim().is_empty() {
            return Ok(None);
        }
        let stride = line.width() as f32 / l.frames.max(1) as f32;
        let (mut text, mut spans) = (String::new(), Vec::new());
        let ink = if self.gap > 0.0 { ink_columns(&line) } else { vec![] };
        let src: Vec<char> = d.text.chars().collect();
        for (i, c) in src.iter().enumerate() {
            if i > 0 && *c != ' ' && src[i - 1] != ' ' {
                let (a, b) = (d.spans[i - 1].1, d.spans[i].0);
                let mid = (a + b) / 2;
                let p = (a..=b).map(|t| l.row(t)[l.classes - 1]).fold(0.0, f32::max);
                let mut add = self.spacep > 0.0 && p >= self.spacep;
                if self.gap > 0.0 {
                    let x = |t: usize| (((t as f32 + 0.5) * stride) as usize).min(ink.len());
                    let (mut best, mut run) = (0, 0);
                    for k in &ink[x(a)..x(b).max(x(a))] {
                        run = if *k { 0 } else { run + 1 };
                        best = best.max(run);
                    }
                    add |= best as f32 > self.gap * h as f32;
                }
                if add {
                    text.push(' ');
                    spans.push((mid, mid));
                }
            }
            text.push(*c);
            spans.push(d.spans[i]);
        }
        let chars = char_columns(&spans, stride, line.width() as f32)
            .into_iter()
            .map(|(x0, x1)| CharBox { quad: rec::columns_to_quad(&back, x0, x1, h), estimated: false })
            .collect();
        Ok(Some(OcrLine { text, quad: q, conf: d.conf, chars, alternatives: vec![] }))
    }

    /// The line's logits and the line's width in columns.
    fn logits(&self, line: &RgbaImage) -> Result<rec::Logits> {
        let w = line.width();
        if w >= self.minw {
            return self.rec.logits(line);
        }
        let mut wide = RgbaImage::from_pixel(self.minw, line.height(), Rgba([128, 128, 128, 255]));
        imageops::replace(&mut wide, line, 0, 0);
        let mut l = self.rec.logits(&wide)?;
        l.frames = ((l.frames as f32 * w as f32 / self.minw as f32).ceil() as usize).clamp(1, l.frames);
        l.data.truncate(l.frames * l.classes);
        Ok(l)
    }
}

/// `paddle/mod.rs` `char_columns`.
fn char_columns(spans: &[(usize, usize)], stride: f32, width: f32) -> Vec<(f32, f32)> {
    let c: Vec<f32> = spans.iter().map(|&(a, b)| (a + b + 1) as f32 / 2.0 * stride).collect();
    let n = c.len();
    if n == 0 {
        return vec![];
    }
    if n == 1 {
        return vec![((c[0] - 2.0 * stride).max(0.0), (c[0] + 2.0 * stride).min(width))];
    }
    let mid: Vec<f32> = c.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
    (0..n)
        .map(|i| {
            let x0 = if i == 0 { c[0] - (mid[0] - c[0]) } else { mid[i - 1] };
            let x1 = if i == n - 1 { c[i] + (c[i] - mid[i - 1]) } else { mid[i] };
            (x0.clamp(0.0, width), x1.clamp(0.0, width))
        })
        .collect()
}

impl OcrEngine for Lab {
    fn read(&self, req: &OcrRequest) -> Result<OcrPage> {
        let (w, h) = req.image.dimensions();
        let mut lines = Vec::new();
        for q in self.det.detect(req.image) {
            let q = if self.pad > 0.0 {
                let d = |a: [f32; 2], b: [f32; 2]| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt().max(1e-6);
                let (l, t) = (d(q[0], q[1]), d(q[0], q[3]));
                let (u, v) = ([(q[1][0] - q[0][0]) / l, (q[1][1] - q[0][1]) / l], [(q[3][0] - q[0][0]) / t, (q[3][1] - q[0][1]) / t]);
                let k = self.pad * t;
                let mv = |p: [f32; 2], a: f32, b: f32| [p[0] + (u[0] * a + v[0] * b) * k, p[1] + (u[1] * a + v[1] * b) * k];
                [mv(q[0], -1.0, -1.0), mv(q[1], 1.0, -1.0), mv(q[2], 1.0, 1.0), mv(q[3], -1.0, 1.0)]
            } else {
                q
            };
            let mut todo = vec![q];
            while let Some(q) = todo.pop() {
                if let Some(cut) = self.cut(req.image, &q) {
                    todo.extend(cut);
                } else if let Some(l) = self.read_quad(req.image, q)? {
                    lines.push(l);
                }
            }
        }
        Ok(OcrPage { width: w, height: h, lines, engine: "lab" })
    }

    fn read_field(&self, req: &FieldRequest) -> Result<FieldRead> {
        let (line, back) = rec::warp_line(req.image, &req.region, rec::HEIGHT);
        let l = self.logits(&line)?;
        let Some((text, margin, spans)) = sw_ocr::field::constrained_decode(&l, &self.rec.dict, req.spec) else {
            return Ok(FieldRead::default());
        };
        let stride = line.width() as f32 / l.frames.max(1) as f32;
        let chars = char_columns(&spans, stride, line.width() as f32)
            .into_iter()
            .map(|(x0, x1)| CharBox { quad: rec::columns_to_quad(&back, x0, x1, rec::HEIGHT), estimated: false })
            .collect();
        // `FieldRead::from_text`, which is private to the crate
        if !req.spec.passes(&text) && matches!(req.spec.check, Check::Digits(..)) {
            return Ok(FieldRead { margin, ..FieldRead::default() });
        }
        let checked = matches!(req.spec.check, Check::Luhn | Check::BizNo) && req.spec.passes(&text);
        Ok(FieldRead { text: Some(text), margin, chars, checked, failed: false })
    }

    fn name(&self) -> &'static str {
        "lab"
    }
}

/// Any engine reading the page in `n` bands with a tenth of overlap, each line kept by the band its middle is in.
struct Bands(Box<dyn OcrEngine>, u32);

impl OcrEngine for Bands {
    fn read(&self, req: &OcrRequest) -> Result<OcrPage> {
        let (w, h) = req.image.dimensions();
        let (band, over) = (h.div_ceil(self.1), h / self.1 / 10);
        let mut lines = Vec::new();
        for y in (0..h).step_by(band as usize) {
            let (y0, y1) = (y.saturating_sub(over), (y + band + over).min(h));
            let crop = imageops::crop_imm(req.image, 0, y0, w, y1 - y0).to_image();
            for mut l in self.0.read(&OcrRequest { image: &crop, roi: None, words: req.words })?.lines {
                l.quad.iter_mut().for_each(|p| p[1] += y0 as f32);
                l.chars.iter_mut().for_each(|c| c.quad.iter_mut().for_each(|p| p[1] += y0 as f32));
                let mid = l.quad.iter().map(|p| p[1]).sum::<f32>() / 4.0;
                if mid >= y as f32 && (mid < (y + band) as f32 || y + band >= h) {
                    lines.push(l);
                }
            }
        }
        Ok(OcrPage { width: w, height: h, lines, engine: "bands" })
    }
    fn read_field(&self, req: &FieldRequest) -> Result<FieldRead> {
        self.0.read_field(req)
    }
    fn name(&self) -> &'static str {
        "bands"
    }
}

fn engine(a: &Args) -> Box<dyn OcrEngine> {
    match a.get("engine").unwrap_or("paddle") {
        "paddle" => Box::new(PaddleEngine::load(&ModelFiles::in_dir(&ModelFiles::default_dir()), Default::default()).unwrap()),
        #[cfg(all(target_vendor = "apple", feature = "vision"))]
        "vision" => Box::new(sw_ocr::vision::VisionEngine::new().unwrap()),
        "lab" => Box::new(Lab::load(a)),
        e => panic!("engine {e} is not in this build"),
    }
}

/// `--dump <onnx> --shape h,w --in <f32 file> --out <f32 file>`: one run in tract on raw input, to compare with another
/// runtime's output on the same numbers.
fn dump(model: &str, shape: &str, input: &str, out: &str) {
    let hw: Vec<usize> = shape.split(',').map(|v| v.parse().unwrap()).collect();
    let data: Vec<f32> = std::fs::read(input).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let shape = [1, 3, hw[0], hw[1]];
    let m = tract_onnx::onnx().with_ignore_output_shapes(true).with_ignore_value_info(true).model_for_path(model).expect("load");
    let p = m.with_input_fact(0, f32::fact(shape).into()).unwrap().into_optimized().expect("optimise").into_runnable().expect("plan");
    let r = p.run(tvec!(Tensor::from_shape(&shape, &data).unwrap().into())).expect("run");
    let v = r[0].to_plain_array_view::<f32>().unwrap();
    std::fs::write(out, v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}

fn main() {
    let mut m = HashMap::new();
    let mut it = std::env::args().skip(1).peekable();
    while let Some(k) = it.next() {
        let v = if it.peek().is_some_and(|v| !v.starts_with("--")) { it.next().unwrap() } else { "1".into() };
        m.insert(k.trim_start_matches("--").to_string(), v);
    }
    let a = Args(m);
    if let Some(model) = a.get("dump") {
        return dump(model, a.get("shape").expect("--shape h,w"), a.get("in").expect("--in"), a.get("out").expect("--out"));
    }
    let paths: Vec<String> = std::fs::read_to_string(a.get("list").expect("--list")).unwrap().lines().filter(|l| !l.is_empty()).map(String::from).collect();
    let out = Mutex::new(std::io::BufWriter::new(std::fs::File::create(a.get("out").expect("--out")).unwrap()));
    let e = engine(&a);
    let e: Box<dyn OcrEngine> = match a.num("bands", 1.0) as u32 {
        0 | 1 => e,
        n => Box::new(Bands(e, n)),
    };
    let det = a.get("dettime").map(|_| sw_ocr::paddle::det::Detector::load(&ModelFiles::in_dir(&ModelFiles::default_dir()).det).expect("detector"));
    let next = AtomicUsize::new(0);
    let splice = a.get("nosplice").is_none();
    std::thread::scope(|s| {
        for _ in 0..a.num("threads", 1.0) as usize {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(p) = paths.get(i) else { break };
                let img = image::open(p).unwrap_or_else(|_| panic!("image {i}")).to_rgba8();
                let t = Instant::now();
                let pipe = Pipeline::new(e.as_ref(), PipelineOptions::default());
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pipe.run_photo(&img, &|_, t| if splice { number_candidates(t) } else { vec![] })));
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                let id = std::path::Path::new(p).file_stem().unwrap().to_string_lossy().to_string();
                let v = match r {
                    Ok(Ok(PageResult::Read { text, fields, .. })) => {
                        let text = splice_fields(&text, &fields);
                        let boxes: Vec<Option<Vec<f32>>> = text.boxes.iter().map(|b| b.map(|q| q.quad.iter().flatten().map(|v| (v * 10.0).round() / 10.0).collect())).collect();
                        serde_json::json!({ "id": id, "ms": ms.round(), "w": img.width(), "h": img.height(), "text": text.text, "boxes": boxes, "fields": fields.len() })
                    }
                    Ok(Ok(PageResult::Failed(e))) | Ok(Err(e)) => serde_json::json!({ "id": id, "ms": ms.round(), "error": e.to_string() }),
                    Ok(Ok(_)) => serde_json::json!({ "id": id, "error": "text page" }),
                    Err(_) => serde_json::json!({ "id": id, "error": "panic" }),
                };
                let mut v = v;
                if let Some(d) = &det {
                    for side in [960, 1600] {
                        d.detect(&img, side).expect("detect"); // the first run also prepares the plan
                        let t = Instant::now();
                        d.detect(&img, side).expect("detect");
                        v[format!("det_ms_{side}")] = (t.elapsed().as_secs_f64() * 1000.0).round().into();
                    }
                }
                let mut o = out.lock().unwrap();
                writeln!(o, "{v}").unwrap();
                o.flush().unwrap();
            });
        }
    });
}
