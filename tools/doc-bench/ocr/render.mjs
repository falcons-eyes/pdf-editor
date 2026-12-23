// node tools/doc-bench/ocr/render.mjs: the candidate pages drawn as the app draws a scan for reading (readScan in
// web/pdf-editor.html: 300 dpi, long side at most 4096), as PNG in $DATA/out/ocr/clean/, with <page>.json beside each:
// { s, w, h, glyphs: [[x, y, em]] (where pdf.js put each letter, in pixels), pics: [[x0, y0, x1, y1]] (pictures) }
import fs from "node:fs";
import path from "node:path";
import { DATA, docUrl, openBench, overDocs } from "../app.mjs";

const out = path.join(DATA, "out/ocr/clean"); fs.mkdirSync(out, { recursive: true });
const byDoc = new Map();
for (const c of JSON.parse(fs.readFileSync(path.join(DATA, "out/ocr/candidates.json"), "utf8"))) {
  if (fs.existsSync(path.join(out, `${c.doc}_${c.page}.json`))) continue;
  byDoc.set(c.doc, [...(byDoc.get(c.doc) || []), c.page]);
}
const draw = async ([url, n]) => {
  const { openScanDoc } = window.__pdfeSeal, O = pdfjsLib.OPS, U = pdfjsLib.Util, r1 = (x) => Math.round(x * 10) / 10;
  if (window.__doc?.url !== url) { await window.__doc?.pdf.loadingTask.destroy(); window.__doc = { url, pdf: await openScanDoc(new Uint8Array(await (await fetch(url)).arrayBuffer())) }; }
  const pg = await window.__doc.pdf.getPage(n + 1), v1 = pg.getViewport({ scale: 1 });
  const s = Math.min(300 / 72, 4096 / Math.max(v1.width, v1.height)), vp = pg.getViewport({ scale: s });
  const c = document.createElement("canvas"); c.width = Math.max(1, Math.floor(vp.width)); c.height = Math.max(1, Math.floor(vp.height));
  const g = c.getContext("2d", { alpha: false }), glyphs = [];
  for (const k of ["fillText", "strokeText"]) {
    const was = g[k];
    g[k] = function (t, x, y, ...a) {
      const m = this.getTransform(), em = parseFloat(/([\d.]+)px/.exec(this.font)?.[1] || 0) * Math.hypot(m.c, m.d);
      glyphs.push([r1(m.a * x + m.c * y + m.e), r1(m.b * x + m.d * y + m.f), r1(em)]); return was.call(this, t, x, y, ...a);
    };
  }
  await pg.render({ canvasContext: g, viewport: vp }).promise;
  const ops = await pg.getOperatorList(), pics = []; let m = vp.transform; const st = [];
  ops.fnArray.forEach((f, k) => {
    const a = ops.argsArray[k];
    if (f === O.save) st.push(m);
    else if (f === O.restore) m = st.pop() || m;
    else if (f === O.transform) m = U.transform(m, a);
    else if (f === O.paintFormXObjectBegin) { st.push(m); if (a?.[0]) m = U.transform(m, a[0]); }
    else if (f === O.paintFormXObjectEnd) m = st.pop() || m;
    else if (f === O.paintImageXObject || f === O.paintInlineImageXObject || f === O.paintImageMaskXObject) {
      const p = [[0, 0], [1, 0], [0, 1], [1, 1]].map(([x, y]) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]), x = p.map((q) => q[0]), y = p.map((q) => q[1]);
      pics.push([Math.min(...x), Math.min(...y), Math.max(...x), Math.max(...y)].map(r1));
    }
  });
  const b = await new Promise((r) => c.toBlob(r, "image/png")), url64 = await new Promise((r) => { const f = new FileReader(); f.onload = () => r(f.result); f.readAsDataURL(b); });
  const o = { png: url64.slice(url64.indexOf(",") + 1), meta: { s, w: c.width, h: c.height, glyphs, pics } };
  c.width = c.height = 0; pg.cleanup(); return o;
};
const bench = await openBench(), errors = {};
const r = await overDocs(bench, [...byDoc], async (page, [id, pages], err) => {
  if (err) { errors[err.slice(0, 60)] = (errors[err.slice(0, 60)] || 0) + 1; return; }
  for (const n of pages) {
    const v = await page.evaluate(`(${draw})(${JSON.stringify([docUrl(id), n])})`), f = path.join(out, `${id}_${n}`);
    fs.writeFileSync(`${f}.png`, Buffer.from(v.png, "base64")); fs.writeFileSync(`${f}.json`, JSON.stringify(v.meta));
  }
}, { n: Number(process.env.TABS || 5), ms: 120000 });
await bench.stop();
console.log(r, errors);
process.exit(0);
