// The current stack, cases 1-3 and 5-8: web/pdf-editor.html (pdf.js 3.11.174 + pdf-lib 1.17.1, as the desktop app
// ships it) in headless Chrome for Testing, driven through the page's own functions (window.__pdfe.buildPdf,
// __pdfeSeal.openScanDoc / scanHiddenText). Timings are taken inside the page with performance.now(), so the
// automation round trip is not counted. Each case gets a freshly loaded page; RSS of the browser's process tree is
// sampled during the case.
//
//   node rust/bench/js/bench-page.mjs [--runs 10] [--warmup 2] [--only c1a,c3] [--headed]
//
// Writes out/js/<case>.json (timings, memory) and the outputs used by compare.mjs (out/js/*.png, *.pdf).
import fs from "node:fs";
import path from "node:path";
import { FIX, OUT, startServer, launch, openApp, fromPage, stats, rssSampler, treeOf, writeJson, flag, has, sleep, versionOf, chromeVersion, machine } from "./common.mjs";

const RUNS = +flag("--runs", 10), WARMUP = +flag("--warmup", 2);
const ONLY = flag("--only", "") ? new Set(flag("--only").split(",")) : null;
const JS_OUT = path.join(OUT, "js");
fs.mkdirSync(JS_OUT, { recursive: true });
const readJson = (f) => JSON.parse(fs.readFileSync(path.join(FIX, f), "utf8"));
const pngOut = async (page, expr, file) => { const b = await fromPage(page, expr); fs.writeFileSync(path.join(JS_OUT, file), b); return b.length; };

// in-page helpers, installed once per page
const HELPERS = `(() => {
  const B = window.__bench = {};
  B.fx = {};
  B.load = async (name) => (B.fx[name] ??= new Uint8Array(await (await fetch("/fixtures/" + name)).arrayBuffer()));
  B.canvas = (w, h) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return c; };
  // render one page as the editor does (renderPage: alpha:false canvas, forms drawn) and force rasterization
  B.renderInto = async (pg, scale, annotationMode = pdfjsLib.AnnotationMode.ENABLE_FORMS) => {
    const vp = pg.getViewport({ scale }), c = B.canvas(Math.ceil(vp.width), Math.ceil(vp.height)), g = c.getContext("2d", { alpha: false });
    await pg.render({ canvasContext: g, viewport: vp, annotationMode }).promise;
    g.getImageData(0, 0, 1, 1); // Chrome records canvas drawing and rasterizes lazily: read a pixel so the time includes it
    return c;
  };
  B.png = async (c) => new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/png"))).arrayBuffer());
  B.dataUrl = async (name, mime) => { const u8 = await B.load(name); let s = ""; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode(...u8.subarray(i, i + 0x8000)); return "data:" + mime + ";base64," + btoa(s); };
  B.uid = () => Math.random().toString(36).slice(2);
  // a document opened through the editor's own path (openPdfBytes), with no items
  B.openInEditor = async (name) => {
    const u8 = await B.load(name);
    const ok = await window.__pdfe.openPdfBytes(u8.slice(), name, { quiet: true });
    if (!ok) throw new Error("openPdfBytes failed for " + name);
    await new Promise((r) => setTimeout(r, 300));
    window.__pdfe.S.overlays = [];
    return window.__pdfe.S.pages.length;
  };
})()`;

const CASES = {
  // 1. open a 50-page text PDF and render page 1 (time to first page): getDocument (new worker, as each open does),
  // getPage(1), render at the scale into a fresh canvas, rasterized
  c1a: { title: "Open 50-page PDF + render page 1 at 1x", input: "text50.pdf", run: ttfp(1), out: firstPage(1, "c1a-page1-1x.png") },
  c1b: { title: "Open 50-page PDF + render page 1 at 2x", input: "text50.pdf", run: ttfp(2), out: firstPage(2, "c1b-page1-2x.png") },
  // 2. all 50 pages as ~160 px wide thumbnails, one after another (as pumpThumbs does), incl. opening the document
  c2: {
    title: "Thumbnails of all 50 pages (160 px wide)", input: "text50.pdf",
    run: `async () => { const B = window.__bench, u8 = await B.load("text50.pdf"); const t0 = performance.now();
      const pdf = await window.__pdfeSeal.openScanDoc(u8);
      for (let i = 1; i <= pdf.numPages; i++) { const pg = await pdf.getPage(i); const c = await B.renderInto(pg, 160 / pg.getViewport({ scale: 1 }).width, pdfjsLib.AnnotationMode.ENABLE); c.width = 0; }
      const t = performance.now() - t0; pdf.loadingTask.destroy(); return t; }`,
    out: async (page) => {
      fs.mkdirSync(path.join(JS_OUT, "c2-thumbs"), { recursive: true });
      const n = await page.evaluate(async () => { const B = window.__bench, pdf = await window.__pdfeSeal.openScanDoc(await B.load("text50.pdf")); B.thumbs = [];
        for (let i = 1; i <= pdf.numPages; i++) { const pg = await pdf.getPage(i); B.thumbs.push(await B.png(await B.renderInto(pg, 160 / pg.getViewport({ scale: 1 }).width, pdfjsLib.AnnotationMode.ENABLE))); }
        pdf.loadingTask.destroy(); return B.thumbs.length; });
      for (let i = 0; i < n; i++) await pngOut(page, `async (i) => window.__bench.thumbs[${i}]`, `c2-thumbs/${String(i + 1).padStart(2, "0")}.png`);
      return { thumbs: n };
    },
  },
  // 3. place a drawn signature (ink colour), a stamp PNG with alpha (rotated, 90 %) and a text stamp on a 10-page
  // document, and build the new PDF with the page's buildPdf (performSave's core; the file write is left out).
  // Fresh asset ids each run, so the image processing cache (fxCache) starts empty as on a first save.
  c3: {
    title: "Place 3 items on a 10-page PDF and save", input: "doc10.pdf + 3 PNGs",
    setup: async (page) => {
      const spec = readJson("items-place3.json");
      await page.evaluate(async (spec) => {
        const B = window.__bench; await B.openInEditor(spec.doc); B.spec = spec;
        for (const a of spec.assets) a.src = await B.dataUrl(a.file, a.mime);
        B.place = () => { const P = window.__pdfe, ids = {};
          for (const a of spec.assets) { const id = "bench-" + B.uid(); ids[a.id] = id; P.S.assets.set(id, { ...a, id, created: Date.now() }); }
          P.S.overlays = spec.overlays.map((o) => ({ ...o, id: B.uid(), assetId: ids[o.assetId], fx: { ...o.fx } })); };
      }, spec);
    },
    run: `async () => { const B = window.__bench; B.place(); const t0 = performance.now(); B.last = await window.__pdfe.buildPdf(); return performance.now() - t0; }`,
    out: async (page) => ({ bytes: await savePdf(page, "c3-place3.pdf") }),
  },
  // 5. a cover box on page 1 of the 10-page document: the page is rendered at 200 dpi with the box burned in,
  // JPEG-encoded and the PDF rebuilt (rebuildForSave copies the other 9 pages)
  c5: {
    title: "Cover burn-in: 1 page at 200 dpi + rebuild (10 pages)", input: "doc10.pdf",
    setup: async (page) => {
      const spec = readJson("items-cover.json");
      await page.evaluate(async (spec) => { const B = window.__bench; await B.openInEditor(spec.doc); window.__pdfe.S.overlays = spec.overlays.map((o) => ({ ...o, fx: { ...o.fx } })); }, spec);
    },
    run: `async () => { const B = window.__bench; const t0 = performance.now(); B.last = await window.__pdfe.buildPdf(); return performance.now() - t0; }`,
    out: async (page) => ({ bytes: await savePdf(page, "c5-cover.pdf") }),
  },
  // 6. text-free copy of a 20-page document: every page as a 200 dpi JPEG picture
  c6: {
    title: "Text-free copy of a 20-page PDF", input: "doc20.pdf",
    setup: async (page) => { await page.evaluate(async () => { await window.__bench.openInEditor("doc20.pdf"); }); },
    run: `async () => { const B = window.__bench; const t0 = performance.now(); B.last = await window.__pdfe.buildPdf({ textFree: true }); return performance.now() - t0; }`,
    out: async (page) => ({ bytes: await savePdf(page, "c6-textfree.pdf") }),
  },
  // 7. make many: 100 certificates from a 1-page form with two field stamps ({이름}, {과정}) and a 100-row list.
  // Per row: buildPdf({ src }) exactly as runMany calls it (the text is drawn on a canvas, PNG, embedded); the file
  // write and the seal log are left out on both sides.
  c7: {
    title: "Make many: 100 certificates from a 1-page form", input: "form1.pdf + list100.csv",
    setup: async (page) => {
      const spec = readJson("items-many.json"), csv = fs.readFileSync(path.join(FIX, spec.list), "utf8").trim().split("\n").map((l) => l.split(","));
      await page.evaluate(async ([spec, csv]) => {
        const B = window.__bench, P = window.__pdfe; await B.openInEditor(spec.doc);
        const blank = B.canvas(8, 8).toDataURL("image/png");
        for (const a of spec.assets) P.S.assets.set(a.id, { ...a, src: blank, mime: "image/png", w: 8, h: 8, hasAlpha: true, autoRemoveBg: false, created: Date.now() });
        P.S.overlays = spec.overlays.map((o) => ({ ...o, fx: { ...o.fx } }));
        const head = csv[0];
        B.rows = csv.slice(1).map((r) => Object.fromEntries(head.map((h, i) => [h, r[i] ?? ""])));
        B.base = { bytes: P.S.doc.bytes, pdf: P.S.doc.pdf, pages: P.S.pages, overlays: P.S.overlays.map((o) => ({ ...o, fx: { ...o.fx } })) };
      }, [spec, csv]);
    },
    run: `async () => { const B = window.__bench; let total = 0; B.outs = [];
      const t0 = performance.now();
      for (let i = 0; i < B.rows.length; i++) { const bytes = await window.__pdfe.buildPdf({ src: { ...B.base, fields: B.rows[i] } }); total += bytes.length; if (i === 0 || i === B.rows.length - 1) B.outs.push(bytes); }
      const t = performance.now() - t0; B.total = total; return t; }`,
    out: async (page) => {
      const first = await fromPage(page, "async () => window.__bench.outs[0]"), last = await fromPage(page, "async () => window.__bench.outs[1]");
      fs.writeFileSync(path.join(JS_OUT, "c7-row001.pdf"), first); fs.writeFileSync(path.join(JS_OUT, "c7-row100.pdf"), last);
      const drawn = await page.evaluate(() => window.__pdfeForms.drawn());
      return { totalBytes: await page.evaluate(() => window.__bench.total), lastDrawn: drawn };
    },
  },
  // 8. the hidden text check over a 100-page document (scanHiddenText: getOperatorList per page)
  c8: {
    title: "Hidden text scan of a 100-page PDF", input: "doc100-hidden.pdf",
    run: `async () => { const B = window.__bench, u8 = await B.load("doc100-hidden.pdf"); const t0 = performance.now(); B.last = await window.__pdfeSeal.scanHiddenText(u8); return performance.now() - t0; }`,
    out: async (page) => {
      const r = await page.evaluate(() => { const h = window.__bench.last; return { pages: h.pages, scanned: h.scanned, failed: h.failed, findings: h.findings.map((f) => ({ page: f.page, kind: f.kind, sev: f.sev, text: String(f.text || f.excerpt || "").slice(0, 80) })) }; });
      writeJson(path.join(JS_OUT, "c8-findings.json"), r);
      return { findings: r.findings.length, pagesWithFindings: [...new Set(r.findings.map((f) => f.page))] };
    },
  },
};
function ttfp(scale) {
  return `async () => { const B = window.__bench, u8 = await B.load("text50.pdf"); const t0 = performance.now();
    const pdf = await window.__pdfeSeal.openScanDoc(u8); const pg = await pdf.getPage(1); const c = await B.renderInto(pg, ${scale});
    const t = performance.now() - t0; c.width = 0; pdf.loadingTask.destroy(); return t; }`;
}
function firstPage(scale, file) {
  return async (page) => {
    const n = await pngOut(page, `async () => { const B = window.__bench, pdf = await window.__pdfeSeal.openScanDoc(await B.load("text50.pdf")); const c = await B.renderInto(await pdf.getPage(1), ${scale}); const png = await B.png(c); pdf.loadingTask.destroy(); return png; }`, file);
    return { png: file, bytes: n };
  };
}
async function savePdf(page, file) { const b = await fromPage(page, "async () => window.__bench.last"); fs.writeFileSync(path.join(JS_OUT, file), b); return b.length; }

async function main() {
  const server = await startServer();
  const { browser, ctx, pid } = await launch({ origin: server.origin, headless: !has("--headed") });
  const env = { chrome: chromeVersion(), pdfjs: versionOf("pdfjs-dist"), pdfLib: versionOf("pdf-lib"), playwright: versionOf("playwright"), machine: machine(), runs: RUNS, warmup: WARMUP };
  console.log(`Chrome for Testing ${env.chrome}, pdf.js ${env.pdfjs}, pdf-lib ${env.pdfLib}; ${RUNS} runs after ${WARMUP} warm-up`);
  try {
    for (const [id, c] of Object.entries(CASES)) {
      if (ONLY && !ONLY.has(id)) continue;
      const { page, errors } = await openApp(ctx, server.origin);
      await page.evaluate(HELPERS);
      await page.evaluate(async (f) => { await window.__bench.load(f); }, (c.input.match(/[\w-]+\.pdf/) || [])[0] || "text50.pdf");
      if (c.setup) await c.setup(page);
      await sleep(500);
      const base = treeOf(pid).reduce((a, p) => a + p.rss, 0);
      const mem = rssSampler(pid);
      for (let i = 0; i < WARMUP; i++) await page.evaluate(`(${c.run})()`);
      const times = [];
      for (let i = 0; i < RUNS; i++) times.push(await page.evaluate(`(${c.run})()`));
      const peak = mem.stop();
      const out = c.out ? await c.out(page) : null;
      const s = stats(times);
      const res = { case: id, title: c.title, input: c.input, side: "js", times, ...s, memory: { baselineTreeMiB: base, peakTreeMiB: peak.treeMiB, peakRendererMiB: peak.rendererMiB }, out, errors, env };
      writeJson(path.join(JS_OUT, `${id}.json`), res);
      console.log(`${id.padEnd(4)} median ${s.median.toFixed(1).padStart(8)} ms  p95 ${s.p95.toFixed(1).padStart(8)} ms  peak tree ${peak.treeMiB.toFixed(0)} MiB (idle ${base.toFixed(0)}), renderer ${peak.rendererMiB.toFixed(0)} MiB  ${c.title}${errors.length ? "  ERRORS: " + errors.join(" | ") : ""}`);
      await page.close();
    }
  } finally { await browser.close(); await server.close(); }
}
main().catch((e) => { console.error(e); process.exit(1); });
