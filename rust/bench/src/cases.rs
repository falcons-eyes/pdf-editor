//! The cases, numbered as in RESULTS.md. Each mirrors what js/bench-page.mjs or js/bench-seal.mjs times on the
//! current stack, on the same fixture, and writes the same kind of output for js/compare.mjs.

use crate::Ctx;
#[allow(unused_imports)]
use std::path::Path;
use serde_json::{json, Value};

/// (id, title, available in this build)
pub fn all() -> Vec<(&'static str, &'static str, bool)> {
    let r = cfg!(feature = "render");
    let p = cfg!(feature = "pdf");
    let s = cfg!(feature = "seal");
    vec![
        ("c1a", "Open 50-page PDF + render page 1 at 1x", r),
        ("c1b", "Open 50-page PDF + render page 1 at 2x", r),
        ("c2", "Thumbnails of all 50 pages (160 px wide)", r),
        ("c2p", "Thumbnails of all 50 pages, 12 threads", r),
        ("c3", "Place 3 items on a 10-page PDF and save", p),
        ("c4a", "Seal a 5 MB PDF", s),
        ("c4b", "Verify the sealed 5 MB PDF", s),
        ("c5r", "Cover burn-in, render part: 1 page at 200 dpi + JPEG", r),
        ("c5", "Cover burn-in: 1 page at 200 dpi + rebuild (10 pages)", p),
        ("c6r", "Text-free copy, render part: 20 pages at 200 dpi + JPEG", r),
        ("c6", "Text-free copy of a 20-page PDF", p),
        ("c7", "Make many: 100 certificates from a 1-page form", p),
        ("c8", "Hidden text scan of a 100-page PDF", r),
    ]
}

pub fn features() -> Vec<&'static str> {
    let mut f = vec![];
    if cfg!(feature = "render") {
        f.push("render");
    }
    if cfg!(feature = "pdf") {
        f.push("pdf");
    }
    if cfg!(feature = "seal") {
        f.push("seal");
    }
    f
}

pub fn run(case: &str, ctx: &Ctx) -> (Vec<f64>, Value) {
    match case {
        #[cfg(feature = "render")]
        "c1a" => render::first_page(ctx, 1.0, "c1a-page1-1x.png"),
        #[cfg(feature = "render")]
        "c1b" => render::first_page(ctx, 2.0, "c1b-page1-2x.png"),
        #[cfg(feature = "render")]
        "c2" => render::thumbs(ctx, 1),
        #[cfg(feature = "render")]
        "c2p" => render::thumbs(ctx, 12),
        #[cfg(feature = "render")]
        "c5r" => render::cover_render(ctx),
        #[cfg(feature = "render")]
        "c6r" => render::text_free_render(ctx),
        #[cfg(feature = "render")]
        "c8" => render::hidden(ctx),
        #[cfg(feature = "pdf")]
        "c3" => pdf::place3(ctx),
        #[cfg(feature = "pdf")]
        "c5" => pdf::cover(ctx),
        #[cfg(feature = "pdf")]
        "c6" => pdf::text_free(ctx),
        #[cfg(feature = "pdf")]
        "c7" => pdf::make_many(ctx),
        #[cfg(feature = "seal")]
        "c4a" => seal::seal(ctx),
        #[cfg(feature = "seal")]
        "c4b" => seal::verify(ctx),
        _ => unreachable!("case {case} not built"),
    }
}

#[cfg(feature = "render")]
pub mod render {
    use super::*;
    use sw_render::{encode_jpeg, CoverBox, CoverColor, RenderDoc};

    /// open (parse) + render page 1, the bytes copied in as the app hands them over
    pub fn first_page(ctx: &Ctx, scale: f32, file: &str) -> (Vec<f64>, Value) {
        let bytes = ctx.read("text50.pdf");
        let (times, img) = ctx.bench(|| {
            let doc = RenderDoc::open(bytes.clone()).expect("open");
            doc.render(0, scale).expect("render")
        });
        ctx.png(file, &img);
        (times, json!({ "png": file, "w": img.width(), "h": img.height() }))
    }

    /// open + every page 160 px wide; `threads` > 1 splits the pages over scoped threads sharing one RenderDoc
    pub fn thumbs(ctx: &Ctx, threads: usize) -> (Vec<f64>, Value) {
        let bytes = ctx.read("text50.pdf");
        let (times, imgs) = ctx.bench(|| {
            let doc = RenderDoc::open(bytes.clone()).expect("open");
            let pages: Vec<usize> = (0..doc.page_count()).collect();
            if threads <= 1 {
                return doc.thumbnails(&pages, 160).into_iter().map(|r| r.expect("thumb")).collect::<Vec<_>>();
            }
            let chunks: Vec<Vec<usize>> = (0..threads).map(|t| pages.iter().copied().filter(|p| p % threads == t).collect()).collect();
            let mut got: Vec<(usize, image::RgbaImage)> = std::thread::scope(|s| {
                let hs: Vec<_> = chunks
                    .iter()
                    .map(|c| {
                        let doc = &doc;
                        s.spawn(move || c.iter().copied().zip(doc.thumbnails(c, 160)).map(|(i, r)| (i, r.expect("thumb"))).collect::<Vec<_>>())
                    })
                    .collect();
                hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
            });
            got.sort_by_key(|(i, _)| *i);
            got.into_iter().map(|(_, im)| im).collect()
        });
        if threads <= 1 {
            for (i, im) in imgs.iter().enumerate() {
                ctx.png(&format!("c2-thumbs/{:02}.png", i + 1), im);
            }
        }
        (times, json!({ "thumbs": imgs.len(), "threads": threads }))
    }

    pub(crate) fn covers(ctx: &Ctx) -> Vec<CoverBox> {
        let spec = ctx.json("items-cover.json");
        spec["overlays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| CoverBox {
                x: o["x"].as_f64().unwrap(),
                y: o["y"].as_f64().unwrap(),
                w: o["w"].as_f64().unwrap(),
                h: o["h"].as_f64().unwrap(),
                rot: o["rot"].as_f64().unwrap_or(0.0),
                color: if o["cover"] == "white" { CoverColor::White } else { CoverColor::Black },
            })
            .collect()
    }

    /// the picture part of case 5 alone (the document is open, as in the editor): 200 dpi + box + JPEG q90
    pub fn cover_render(ctx: &Ctx) -> (Vec<f64>, Value) {
        let doc = RenderDoc::open(ctx.read("doc10.pdf")).expect("open");
        let cov = covers(ctx);
        let (times, jpg) = ctx.bench(|| encode_jpeg(&doc.page_picture(0, &cov).expect("picture"), 90).expect("jpeg"));
        ctx.write("c5r-page1.jpg", &jpg);
        (times, json!({ "jpegBytes": jpg.len() }))
    }

    /// the picture part of case 6 alone: 20 pages at 200 dpi + JPEG q90, one after another
    pub fn text_free_render(ctx: &Ctx) -> (Vec<f64>, Value) {
        let doc = RenderDoc::open(ctx.read("doc20.pdf")).expect("open");
        let pages: Vec<usize> = (0..doc.page_count()).collect();
        // each picture encoded and dropped as soon as it is drawn (as the page does), a few pages at a time
        // (sw_render::JPEG_PAGES_AT_ONCE) with the rest of the cores splitting each page; text_free_pictures would
        // hold all 20 RGBA pictures, ~300 MB, at once
        let (times, n) = ctx.bench(|| doc.text_free_jpegs(&pages, 90).into_iter().map(|j| j.expect("picture").len()).sum::<usize>());
        (times, json!({ "jpegBytes": n }))
    }

    /// open + the hidden text check over every page
    pub fn hidden(ctx: &Ctx) -> (Vec<f64>, Value) {
        let bytes = ctx.read("doc100-hidden.pdf");
        let (times, rep) = ctx.bench(|| RenderDoc::open(bytes.clone()).expect("open").hidden_text());
        let findings: Vec<Value> = rep
            .findings
            .iter()
            .map(|f| json!({ "page": f.page, "kind": f.kind.as_str(), "sev": serde_json::to_value(f.sev).unwrap(), "text": f.text.chars().take(80).collect::<String>() }))
            .collect();
        let doc = json!({ "pages": rep.pages, "scanned": rep.scanned, "failed": rep.failed, "findings": findings });
        ctx.write("c8-findings.json", serde_json::to_string_pretty(&doc).unwrap().as_bytes());
        (times, json!({ "findings": rep.findings.len() }))
    }
}

#[cfg(feature = "pdf")]
pub mod pdf {
    //! Builds with sw-pdf. As the page's buildPdf parses the source with pdf-lib on every save
    //! (`PDFDocument.load(D.bytes)`), every timed build here opens the source again (`PdfDoc::open`); the pictures
    //! of picture pages come from an sw-render document that is already open, as pdf.js's is in the editor.
    use super::*;
    use sw_pdf::{build, AssetMap, AssetSource, BuildOptions, CoverFill, DrawCtx, Fx, ImageKind, Item, PdfDoc};
    use sw_render::RenderDoc;

    pub(crate) fn item(o: &Value) -> Item {
        let f = |k: &str| o[k].as_f64().unwrap_or(0.0);
        Item {
            id: o["id"].as_str().unwrap_or("").into(),
            asset_id: o["assetId"].as_str().map(Into::into),
            page: o["page"].as_u64().unwrap() as usize,
            x: f("x"),
            y: f("y"),
            w: f("w"),
            h: f("h"),
            rot: f("rot"),
            opacity: o["opacity"].as_f64().unwrap_or(1.0),
            fx: Fx { remove_bg: o["fx"]["removeBg"].as_bool().unwrap_or(false), ink: o["fx"]["ink"].as_str().map(Into::into) },
            gan: None,
            cover: match o["cover"].as_str() {
                Some("white") => Some(CoverFill::White),
                Some(_) => Some(CoverFill::Black),
                None => None,
            },
            slot: false,
        }
    }
    fn items(spec: &Value) -> Vec<Item> {
        spec["overlays"].as_array().unwrap().iter().map(item).collect()
    }

    /// case 3: a signature with ink colour, a stamp with alpha (rotated, 90 %), a text stamp; 10-page document
    pub fn place3(ctx: &Ctx) -> (Vec<f64>, Value) {
        let spec = ctx.json("items-place3.json");
        let src = ctx.read(spec["doc"].as_str().unwrap());
        let mut assets = AssetMap::new();
        for a in spec["assets"].as_array().unwrap() {
            assets.insert(a["id"].as_str().unwrap(), ImageKind::Png, ctx.read(a["file"].as_str().unwrap()));
        }
        let its = items(&spec);
        let opts = BuildOptions::default();
        let (times, out) = ctx.bench(|| build(&PdfDoc::open(src.clone()).expect("open"), &its, &assets, &opts).expect("build"));
        ctx.write("c3-place3.pdf", &out);
        (times, json!({ "bytes": out.len() }))
    }

    /// case 5: page 1 with a cover box as a 200 dpi picture (sw-render), the other 9 pages copied
    pub fn cover(ctx: &Ctx) -> (Vec<f64>, Value) {
        let spec = ctx.json("items-cover.json");
        let src = ctx.read(spec["doc"].as_str().unwrap());
        let rdoc = RenderDoc::open(src.clone()).expect("open");
        let its = items(&spec);
        let assets = AssetMap::new();
        let (times, out) = ctx.bench(|| {
            // build() burns the boxes in itself (as pagePicture does), so the picture is the page as it looks
            let pic = rdoc.page_picture(0, &[]).expect("picture");
            let opts = BuildOptions { cover_pages: vec![(0, pic)], ..Default::default() };
            build(&PdfDoc::open(src.clone()).expect("open"), &its, &assets, &opts).expect("build")
        });
        ctx.write("c5-cover.pdf", &out);
        (times, json!({ "bytes": out.len() }))
    }

    /// case 6: every page of a 20-page document as a 200 dpi picture. The pictures come as JPEGs
    /// (`RenderDoc::text_free_jpegs` → `BuildOptions::cover_jpegs`), so only a couple of pages' pixels are in
    /// memory at once, as in the page (`toBlob` per page)
    pub fn text_free(ctx: &Ctx) -> (Vec<f64>, Value) {
        let src = ctx.read("doc20.pdf");
        let rdoc = RenderDoc::open(src.clone()).expect("open");
        let assets = AssetMap::new();
        let (times, out) = ctx.bench(|| {
            let pages: Vec<usize> = (0..rdoc.page_count()).collect();
            let jpegs = pages.iter().copied().zip(rdoc.text_free_jpegs(&pages, 90)).map(|(i, j)| (i, j.expect("picture"))).collect();
            let opts = BuildOptions { text_free: true, cover_jpegs: jpegs, ..Default::default() };
            build(&PdfDoc::open(src.clone()).expect("open"), &[], &assets, &opts).expect("build")
        });
        ctx.write("c6-textfree.pdf", &out);
        (times, json!({ "bytes": out.len() }))
    }

    /// case 7's stamps with fields: the filled text rendered per row (sw_pdf::stamp, the bundled fonts), fitted
    /// into the item's box at 4 px per point and handed to build() as PNG, as drawTplItem does
    struct Fields<'a> {
        fonts: &'a sw_pdf::stamp::FontSet,
        tpl: &'a std::collections::HashMap<String, (String, String, String)>, // asset id -> (text, font, color)
        vals: &'a std::collections::HashMap<String, String>,
    }
    impl AssetSource for Fields<'_> {
        fn image(&self, it: &Item, _ctx: DrawCtx) -> Option<sw_pdf::AssetImage> {
            use sw_pdf::stamp::*;
            let (text, font, color_hex) = self.tpl.get(it.asset_id.as_deref()?)?;
            let mut line = text.clone();
            for (k, v) in self.vals {
                line = line.replace(&format!("{{{k}}}"), v);
            }
            let src = render_template_line(self.fonts, line.trim(), StampFont::from_key(font), color(color_hex))?;
            let png = sw_pdf::embed::png_bytes(&fit_into(Some(&src), it.w, it.h, 4.0)).ok()?;
            Some(sw_pdf::AssetImage { id: format!("{}|{line}", it.id), kind: ImageKind::Png, bytes: png.into() })
        }
    }
    pub fn make_many(ctx: &Ctx) -> (Vec<f64>, Value) {
        let spec = ctx.json("items-many.json");
        let src = ctx.read(spec["doc"].as_str().unwrap());
        let fonts = sw_pdf::stamp::FontSet::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/app/fonts")).expect("fonts");
        let tpl = spec["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                let t = &a["tpl"];
                (a["id"].as_str().unwrap().to_string(), (t["text"].as_str().unwrap().into(), t["font"].as_str().unwrap().into(), t["color"].as_str().unwrap().into()))
            })
            .collect();
        let csv = String::from_utf8(ctx.read(spec["list"].as_str().unwrap())).unwrap();
        let mut lines = csv.lines();
        let head: Vec<String> = lines.next().unwrap().split(',').map(Into::into).collect();
        let rows: Vec<std::collections::HashMap<String, String>> =
            lines.filter(|l| !l.trim().is_empty()).map(|l| head.iter().cloned().zip(l.split(',').map(|c| c.trim().to_string())).collect()).collect();
        let its = items(&spec);
        let opts = BuildOptions::default();
        let (times, (total, first, last)) = ctx.bench(|| {
            let (mut total, mut first, mut last) = (0, vec![], vec![]);
            for (i, vals) in rows.iter().enumerate() {
                let out = build(&PdfDoc::open(src.clone()).expect("open"), &its, &Fields { fonts: &fonts, tpl: &tpl, vals }, &opts).expect("build");
                total += out.len();
                if i == 0 {
                    first = out;
                } else if i + 1 == rows.len() {
                    last = out;
                }
            }
            (total, first, last)
        });
        ctx.write("c7-row001.pdf", &first);
        ctx.write("c7-row100.pdf", &last);
        (times, json!({ "rows": rows.len(), "totalBytes": total }))
    }
}

#[cfg(feature = "seal")]
pub mod seal {
    //! sw-seal with the bench identity (fixtures/seal/id.p12, the same RSA-2048 key the JS side uses); the key is
    //! unlocked outside the timing, as desktop/src/seal.js holds it after unwrapping key.bin.
    use super::*;
    use sw_seal::{fingerprint_of, import_p12, seal_pdf, verify_pdf, SealOptions, VerifyOptions, VerifyReport};

    fn id(ctx: &Ctx) -> sw_seal::p12::P12Contents {
        import_p12(&ctx.read("seal/id.p12"), "bench").expect("p12")
    }
    fn opts() -> SealOptions {
        SealOptions { name: Some("벤치 봉인자".into()), reason: Some("Sealed with Sealworks".into()), app_name: Some("Sealworks".into()), ..Default::default() }
    }
    fn summary(r: &VerifyReport) -> Value {
        let s = r.signatures.first();
        json!({ "status": format!("{:?}", r.status), "signatures": r.signatures.len(),
                "certify": s.map(|s| s.certify), "docMdp": s.and_then(|s| s.doc_mdp), "digestOk": s.map(|s| s.digest_ok),
                "signatureOk": s.map(|s| s.signature_ok), "coversWholeFile": s.map(|s| s.covers_whole_file), "mine": s.map(|s| s.mine) })
    }
    pub fn seal(ctx: &Ctx) -> (Vec<f64>, Value) {
        let p = id(ctx);
        let input = ctx.read("big5mb.pdf");
        let (times, out) = ctx.bench(|| seal_pdf(&input, &p.key, &p.cert_der, &p.chain_ders, &opts()).expect("seal"));
        ctx.write("c4-sealed.pdf", &out);
        let v = verify_pdf(&out, &VerifyOptions { my_fingerprint: Some(fingerprint_of(&p.cert_der)), ..Default::default() }).expect("verify");
        (times, json!({ "bytes": out.len(), "inputBytes": input.len(), "selfCheck": summary(&v) }))
    }
    pub fn verify(ctx: &Ctx) -> (Vec<f64>, Value) {
        let p = id(ctx);
        let o = VerifyOptions { my_fingerprint: Some(fingerprint_of(&p.cert_der)), ..Default::default() };
        let input = ctx.read("big5mb.pdf");
        let sealed = seal_pdf(&input, &p.key, &p.cert_der, &p.chain_ders, &opts()).expect("seal");
        let (times, r) = ctx.bench(|| verify_pdf(&sealed, &o).expect("verify"));
        // cross-check: the file the current app sealed (js/bench-seal.mjs), checked by sw-seal
        let js = ctx.out.parent().map(|d| d.join("js").join("c4-sealed.pdf")).filter(|p| p.exists());
        let cross = js.map(|f| summary(&verify_pdf(&std::fs::read(f).unwrap(), &o).expect("verify js-sealed")));
        (times, json!({ "own": summary(&r), "jsSealedFile": cross }))
    }
}
