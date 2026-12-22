// Output checks: are the Rust outputs valid and visually equivalent to the current app's, for the same inputs?
// Images (case 1 pages, case 2 thumbnails) are compared pixel by pixel. PDFs (cases 3, 5, 6, 7, the sealed file) are
// opened with the current app's pdf.js and pdf-lib, every page rendered by pdf.js at 1x for both outputs and compared,
// and checked for what the case requires (no text in a text-free copy, no text left on a covered page, the field
// text drawn). The hidden text findings are compared by page and kind. Writes out/compare.json.
//
//   node rust/bench/js/compare.mjs
//
// Metric per image pair: MAD = mean absolute difference per channel (0-255) and "px>32" = share of pixels whose
// largest channel difference exceeds 32. Different renderers anti-alias text differently, so small MADs (< ~3) and
// a few percent of edge pixels are expected; a missing or misplaced item shows up as a large local difference.
import fs from "node:fs";
import path from "node:path";
import { OUT, startServer, launch, openApp, writeJson } from "./common.mjs";

const J = (f) => path.join(OUT, "js", f), R = (f) => path.join(OUT, "rust", f);
const exists = (f) => fs.existsSync(f);
const url = (f) => "/out/" + path.relative(OUT, f).split(path.sep).join("/");

const HELPERS = `(() => {
  const C = window.__cmp = {};
  C.img = (u) => new Promise((res, rej) => { const i = new Image(); i.onload = () => res(i); i.onerror = rej; i.src = u + "?" + Math.random(); });
  C.pixels = (src) => { const c = document.createElement("canvas"); c.width = src.width; c.height = src.height; const g = c.getContext("2d", { willReadFrequently: true }); g.drawImage(src, 0, 0); return g.getImageData(0, 0, c.width, c.height); };
  C.diff = (a, b) => {
    if (a.width !== b.width || a.height !== b.height) return { sizeA: [a.width, a.height], sizeB: [b.width, b.height], sameSize: false };
    let sum = 0, over = 0; const n = a.width * a.height, x = a.data, y = b.data;
    for (let i = 0; i < x.length; i += 4) { const d0 = Math.abs(x[i] - y[i]), d1 = Math.abs(x[i + 1] - y[i + 1]), d2 = Math.abs(x[i + 2] - y[i + 2]); sum += d0 + d1 + d2; if (Math.max(d0, d1, d2) > 32) over++; }
    return { size: [a.width, a.height], sameSize: true, mad: sum / (n * 3), over32: over / n };
  };
  // |a - b| x4, inverted (white = same), as a PNG data URL, for looking at where two renders differ
  C.diffPng = async (ua, ub) => {
    const a = C.pixels(await C.img(ua)), b = C.pixels(await C.img(ub)); if (a.width !== b.width || a.height !== b.height) return null;
    const c = document.createElement("canvas"); c.width = a.width; c.height = a.height; const g = c.getContext("2d"), o = g.createImageData(a.width, a.height);
    for (let i = 0; i < a.data.length; i += 4) for (let k = 0; k < 3; k++) o.data[i + k] = 255 - Math.min(255, 4 * Math.abs(a.data[i + k] - b.data[i + k]));
    for (let i = 3; i < o.data.length; i += 4) o.data[i] = 255;
    g.putImageData(o, 0, 0); return c.toDataURL("image/png");
  };
  C.imgPair = async (ua, ub) => C.diff(C.pixels(await C.img(ua)), C.pixels(await C.img(ub)));
  C.bytes = async (u) => new Uint8Array(await (await fetch(u)).arrayBuffer());
  // every page at 1x through pdf.js (the editor's loader), plus its text and pdf-lib's view
  C.pdf = async (u) => {
    const u8 = await C.bytes(u), info = { bytes: u8.length };
    try { const d = await window.PDFLib.PDFDocument.load(u8, { updateMetadata: false }); info.pdfLibPages = d.getPageCount(); } catch (e) { info.pdfLibError = String(e); }
    const pdf = await window.__pdfeSeal.openScanDoc(u8); info.pages = pdf.numPages; info.text = []; info.imgs = [];
    for (let i = 1; i <= pdf.numPages; i++) {
      const pg = await pdf.getPage(i), vp = pg.getViewport({ scale: 1 }), c = document.createElement("canvas");
      c.width = Math.ceil(vp.width); c.height = Math.ceil(vp.height);
      const g = c.getContext("2d", { alpha: false, willReadFrequently: true });
      await pg.render({ canvasContext: g, viewport: vp, annotationMode: pdfjsLib.AnnotationMode.ENABLE }).promise;
      info.imgs.push(g.getImageData(0, 0, c.width, c.height));
      info.text.push((await pg.getTextContent()).items.map((t) => t.str).join("").length);
    }
    pdf.loadingTask.destroy();
    return info;
  };
  C.pdfPair = async (ua, ub) => {
    const [a, b] = [await C.pdf(ua), await C.pdf(ub)];
    const pages = []; for (let i = 0; i < Math.min(a.pages, b.pages); i++) pages.push(C.diff(a.imgs[i], b.imgs[i]));
    const strip = (x) => ({ bytes: x.bytes, pages: x.pages, pdfLibPages: x.pdfLibPages, pdfLibError: x.pdfLibError, textChars: x.text });
    return { a: strip(a), b: strip(b), pages, worstMad: Math.max(...pages.map((p) => p.mad ?? 255)), worstOver32: Math.max(...pages.map((p) => p.over32 ?? 1)) };
  };
})()`;

async function main() {
  const server = await startServer();
  const { browser, ctx } = await launch({ origin: server.origin });
  const res = {};
  try {
    const { page } = await openApp(ctx, server.origin);
    await page.evaluate(HELPERS);
    const img = (a, b) => page.evaluate(([x, y]) => window.__cmp.imgPair(x, y), [url(a), url(b)]);
    const pdf = (a, b) => page.evaluate(([x, y]) => window.__cmp.pdfPair(x, y), [url(a), url(b)]);
    const skip = (why) => ({ skipped: why });
    for (const [id, f] of [["c1a", "c1a-page1-1x.png"], ["c1b", "c1b-page1-2x.png"]]) {
      res[id] = exists(J(f)) && exists(R(f)) ? await img(J(f), R(f)) : skip("missing output");
      const d = !res[id].skipped && (await page.evaluate(([x, y]) => window.__cmp.diffPng(x, y), [url(J(f)), url(R(f))]));
      if (d) { fs.mkdirSync(path.join(OUT, "diff"), { recursive: true }); fs.writeFileSync(path.join(OUT, "diff", `${id}.png`), Buffer.from(d.split(",")[1], "base64")); }
    }
    if (exists(J("c2-thumbs/01.png")) && exists(R("c2-thumbs/01.png"))) {
      const per = [];
      for (let i = 1; i <= 50; i++) { const f = `c2-thumbs/${String(i).padStart(2, "0")}.png`; per.push(await img(J(f), R(f))); }
      res.c2 = { thumbs: per.length, sameSize: per.filter((p) => p.sameSize).length, worstMad: Math.max(...per.map((p) => p.mad ?? 255)), meanMad: per.reduce((s, p) => s + (p.mad ?? 255), 0) / per.length, worstOver32: Math.max(...per.map((p) => p.over32 ?? 1)), sizes: [...new Set(per.map((p) => JSON.stringify(p.size || p.sizeB)))] };
    } else res.c2 = skip("missing output");
    for (const [id, f, check] of [
      ["c3", "c3-place3.pdf", (r) => r.a.pages === 10 && r.b.pages === 10],
      ["c5", "c5-cover.pdf", (r) => r.b.pages === 10 && r.b.textChars[0] === 0 && r.a.textChars[0] === 0 && r.b.textChars.slice(1).every((n, i) => Math.abs(n - r.a.textChars[i + 1]) <= 2)],
      ["c6", "c6-textfree.pdf", (r) => r.b.pages === 20 && r.b.textChars.every((n) => n === 0)],
      ["c7-row001", "c7-row001.pdf", (r) => r.b.pages === 1],
      ["c7-row100", "c7-row100.pdf", (r) => r.b.pages === 1],
      ["c4-sealed", "c4-sealed.pdf", (r) => r.b.pages === r.a.pages],
    ]) {
      if (!exists(J(f)) || !exists(R(f))) { res[id] = skip(exists(J(f)) ? "no Rust output yet" : "no JS output"); continue; }
      const r = await pdf(J(f), R(f));
      r.ok = check(r) && !r.b.pdfLibError && r.b.pdfLibPages === r.b.pages;
      res[id] = r;
    }
    if (exists(J("c8-findings.json")) && exists(R("c8-findings.json"))) {
      const key = (f) => `${f.page}:${f.kind}:${f.sev}`;
      const a = JSON.parse(fs.readFileSync(J("c8-findings.json"), "utf8")), b = JSON.parse(fs.readFileSync(R("c8-findings.json"), "utf8"));
      const ka = new Set(a.findings.map(key)), kb = new Set(b.findings.map(key));
      res.c8 = { js: [...ka], rust: [...kb], onlyJs: [...ka].filter((k) => !kb.has(k)), onlyRust: [...kb].filter((k) => !ka.has(k)), same: ka.size === kb.size && [...ka].every((k) => kb.has(k)) };
    } else res.c8 = skip("missing output");
  } finally { await browser.close(); await server.close(); }
  writeJson(path.join(OUT, "compare.json"), res);
  for (const [k, v] of Object.entries(res)) {
    if (v.skipped) { console.log(`${k.padEnd(10)} skipped: ${v.skipped}`); continue; }
    if (k === "c8") { console.log(`${k.padEnd(10)} findings ${v.same ? "identical" : "differ"} (js ${v.js.length}, rust ${v.rust.length}; only js: ${v.onlyJs.join(" ") || "-"}; only rust: ${v.onlyRust.join(" ") || "-"})`); continue; }
    if (v.pages && v.a) { console.log(`${k.padEnd(10)} ${v.ok ? "ok  " : "FAIL"} pages ${v.a.pages}/${v.b.pages}, worst page MAD ${v.worstMad.toFixed(2)}, px>32 ${(v.worstOver32 * 100).toFixed(2)} %, bytes js ${v.a.bytes} rust ${v.b.bytes}`); continue; }
    if (k === "c2") { console.log(`${k.padEnd(10)} ${v.sameSize}/${v.thumbs} same size, worst MAD ${v.worstMad.toFixed(2)}, mean ${v.meanMad.toFixed(2)}, worst px>32 ${(v.worstOver32 * 100).toFixed(2)} %`); continue; }
    console.log(`${k.padEnd(10)} ${v.sameSize ? `MAD ${v.mad.toFixed(2)}, px>32 ${(v.over32 * 100).toFixed(2)} %` : `size differs ${v.sizeA} vs ${v.sizeB}`}`);
  }
}
main().catch((e) => { console.error(e); process.exit(1); });
