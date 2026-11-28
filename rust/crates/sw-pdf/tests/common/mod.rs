//! Test helpers: read back where pictures and text landed in a PDF (any writer: pdf-lib or sw-pdf).
#![allow(dead_code)]
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::path::PathBuf;
use sw_pdf::geom::PageGeom;
use sw_pdf::*;

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
pub fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(root().join("fixtures/pdf").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}
pub fn out_dir() -> PathBuf {
    let d = root().join("fixtures/out");
    std::fs::create_dir_all(&d).unwrap();
    d
}
pub fn save_out(name: &str, bytes: &[u8]) {
    std::fs::write(out_dir().join(name), bytes).unwrap();
}

#[derive(Debug, Clone)]
pub struct Draw {
    pub m: [f64; 6],
    pub px: (i64, i64),
    pub ca: f64,
    pub smask: bool,
    pub filter: String,
    /// decoded samples of a Flate image (RGB) and its SMask (alpha)
    pub rgb: Option<Vec<u8>>,
    pub alpha: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct TextDraw {
    pub m: [f64; 6],
    pub size: f64,
    pub bytes: Vec<u8>,
    pub font: String,
}

#[derive(Debug, Clone)]
pub struct PageInfo {
    pub geom: PageGeom,
    pub draws: Vec<Draw>,
    pub texts: Vec<TextDraw>,
}

fn num(o: &Object) -> f64 {
    match o {
        Object::Integer(i) => *i as f64,
        Object::Real(r) => *r as f64,
        _ => 0.0,
    }
}
fn mul(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}
fn deref<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).map(|x| deref(doc, x)).unwrap_or(&Object::Null),
        _ => o,
    }
}
fn resources(doc: &Document, page: ObjectId) -> Dictionary {
    let mut id = page;
    loop {
        let d = doc.get_dictionary(id).unwrap();
        if let Ok(r) = d.get(b"Resources") {
            return deref(doc, r).as_dict().cloned().unwrap_or_default();
        }
        match d.get(b"Parent").and_then(|p| p.as_reference()) {
            Ok(p) => id = p,
            Err(_) => return Dictionary::new(),
        }
    }
}
fn sub<'a>(doc: &'a Document, res: &'a Dictionary, cat: &[u8], name: &[u8]) -> Option<&'a Object> {
    let d = deref(doc, res.get(cat).ok()?).as_dict().ok()?;
    Some(deref(doc, d.get(name).ok()?))
}

pub fn inspect(bytes: &[u8]) -> Vec<PageInfo> {
    let doc = Document::load_mem(bytes).unwrap();
    let mut out = vec![];
    for (_, &pid) in doc.get_pages().iter() {
        let res = resources(&doc, pid);
        let data = doc.get_page_content(pid);
        let ops = Content::decode(&data).map(|c| c.operations).unwrap_or_default();
        let mut stack: Vec<([f64; 6], f64)> = vec![];
        let mut ctm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut ca = 1.0;
        let mut draws = vec![];
        let mut texts = vec![];
        let (mut tm, mut font, mut size) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], String::new(), 0.0);
        for op in ops {
            let a: Vec<f64> = op.operands.iter().map(num).collect();
            match op.operator.as_str() {
                "q" => stack.push((ctm, ca)),
                "Q" => {
                    if let Some((m, c)) = stack.pop() {
                        ctm = m;
                        ca = c;
                    }
                }
                "cm" => ctm = mul([a[0], a[1], a[2], a[3], a[4], a[5]], ctm),
                "gs" => {
                    let n = op.operands[0].as_name().unwrap();
                    if let Some(g) = sub(&doc, &res, b"ExtGState", n).and_then(|g| g.as_dict().ok()) {
                        if let Ok(v) = g.get(b"ca") {
                            ca = num(v);
                        }
                    }
                }
                "Tf" => {
                    font = String::from_utf8_lossy(op.operands[0].as_name().unwrap()).into_owned();
                    size = a[1];
                }
                "Tm" => tm = [a[0], a[1], a[2], a[3], a[4], a[5]],
                "Tj" => {
                    if let Object::String(b, _) = &op.operands[0] {
                        texts.push(TextDraw { m: mul(tm, ctm), size, bytes: b.clone(), font: font.clone() });
                    }
                }
                "Do" => {
                    let n = op.operands[0].as_name().unwrap();
                    if let Some(Object::Stream(s)) = sub(&doc, &res, b"XObject", n) {
                        if s.dict.get(b"Subtype").and_then(|t| t.as_name()).map(|t| t == b"Image").unwrap_or(false) {
                            let g = |k: &[u8]| s.dict.get(k).map(num).unwrap_or(0.0) as i64;
                            let filter = s.dict.get(b"Filter").ok().and_then(|f| f.as_name().ok()).map(|f| String::from_utf8_lossy(f).into_owned()).unwrap_or_default();
                            let rgb = (filter == "FlateDecode").then(|| s.decompressed_content().ok()).flatten();
                            let alpha = s.dict.get(b"SMask").ok().and_then(|r| r.as_reference().ok()).and_then(|id| doc.get_object(id).ok()?.as_stream().ok()?.decompressed_content().ok());
                            draws.push(Draw { m: ctm, px: (g(b"Width"), g(b"Height")), ca, smask: s.dict.has(b"SMask"), filter, rgb, alpha });
                        }
                    }
                }
                _ => {}
            }
        }
        out.push(PageInfo { geom: PageGeom::of(&doc, pid), draws, texts });
    }
    out
}

/// Largest distance between where the unit square's corners land under two matrices.
pub fn corner_diff(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let mut d: f64 = 0.0;
    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let pa = (a[0] * x + a[2] * y + a[4], a[1] * x + a[3] * y + a[5]);
        let pb = (b[0] * x + b[2] * y + b[4], b[1] * x + b[3] * y + b[5]);
        d = d.max(((pa.0 - pb.0).powi(2) + (pa.1 - pb.1).powi(2)).sqrt());
    }
    d
}

/// An item from the page's JSON (`S.overlays` entry).
pub fn item_of(v: &serde_json::Value) -> Item {
    let f = |k: &str| v[k].as_f64().unwrap_or(0.0);
    Item {
        id: v["id"].as_str().unwrap_or("").into(),
        asset_id: v["assetId"].as_str().map(Into::into),
        page: v["page"].as_u64().unwrap() as usize,
        x: f("x"),
        y: f("y"),
        w: f("w"),
        h: f("h"),
        rot: f("rot"),
        opacity: v["opacity"].as_f64().unwrap_or(1.0),
        fx: Fx { remove_bg: v["fx"]["removeBg"].as_bool().unwrap_or(false), ink: v["fx"]["ink"].as_str().map(Into::into) },
        gan: v.get("gan").and_then(|g| {
            Some(Gan { g: g["g"].as_str()?.into(), side: if g["side"].as_str()? == "l" { GanSide::L } else { GanSide::R } })
        }),
        cover: v["cover"].as_str().map(|c| if c == "white" { CoverFill::White } else { CoverFill::Black }),
        slot: v.get("slot").map(|s| !s.is_null()).unwrap_or(false),
    }
}
