// node tools/doc-bench/index.mjs [--force]: every document's text layer as the app itself reads it (pageText in
// web/pdf-editor.html), with what is needed to judge it, one gzipped JSON per document in $DATA/index/.
// Page: { w, h, text, runs: [[ox, oy, dx, dy, ux, uy, h, cum[], font]], map: [[run, char] | null], img (share of the
// page under its largest picture), imgs, inv (share of text drawn invisibly: an OCR layer), paths }
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { DATA, docUrl, openBench, overDocs } from "./app.mjs";

const out = path.join(DATA, "index"); fs.mkdirSync(out, { recursive: true });
const seen = new Set(), ids = [];
for (const d of JSON.parse(fs.readFileSync(path.join(DATA, "manifest.json"), "utf8"))) {
  if (d.error || seen.has(d.sha)) continue; seen.add(d.sha);
  if (process.argv.includes("--force") || !fs.existsSync(path.join(out, `${d.id}.json.gz`))) ids.push(d.id);
}
console.log(ids.length, "documents to index");
const read = async (url) => {
  const { pageText } = window.__pdfeSend, { openScanDoc } = window.__pdfeSeal, O = pdfjsLib.OPS;
  const r1 = (x) => Math.round(x * 100) / 100;
  const pdf = await openScanDoc(new Uint8Array(await (await fetch(url)).arrayBuffer()));
  const pages = [];
  for (let i = 1; i <= pdf.numPages && i <= 400; i++) {
    try {
      const pg = await pdf.getPage(i), vp = pg.getViewport({ scale: 1 }), F = await pageText(pg, vp), tc = await pg.getTextContent();
      const fonts = tc.items.filter((t) => typeof t.str === "string" && t.str).map((t) => t.fontName);
      const P = { w: r1(vp.width), h: r1(vp.height), rot: vp.rotation, text: F.text, map: F.map, runs: F.runs.map((r, k) => [r1(r.ox), r1(r.oy), r1(r.dx), r1(r.dy), r1(r.ux), r1(r.uy), r1(r.h), r.cum.map(r1), fonts[k]]), img: 0, imgs: 0, inv: 0, paths: 0 };
      if (i <= 60) {
        const ops = await pg.getOperatorList(); let m = [1, 0, 0, 1, 0, 0], mode = 0, inv = 0, all = 0; const st = [];
        ops.fnArray.forEach((f, k) => {
          const a = ops.argsArray[k];
          if (f === O.save) st.push([m, mode]);
          else if (f === O.restore) { const s = st.pop(); if (s) [m, mode] = s; }
          else if (f === O.transform) m = pdfjsLib.Util.transform(m, a);
          else if (f === O.paintFormXObjectBegin) { st.push([m, mode]); if (a?.[0]) m = pdfjsLib.Util.transform(m, a[0]); }
          else if (f === O.paintFormXObjectEnd) { const s = st.pop(); if (s) [m, mode] = s; }
          else if (f === O.setTextRenderingMode) mode = a[0];
          else if (f === O.showText) { const n = a[0]?.length || 0; all += n; if (mode === 3 || mode === 7) inv += n; }
          else if (f === O.constructPath) P.paths++;
          else if (f === O.paintImageXObject || f === O.paintInlineImageXObject || f === O.paintImageMaskXObject || f === O.paintJpegXObject) { P.imgs++; P.img = Math.max(P.img, Math.min(1, Math.abs(m[0] * m[3] - m[1] * m[2]) / (vp.width * vp.height))); }
        });
        P.inv = all ? r1(inv / all) : 0; P.img = r1(P.img);
      }
      pages.push(P); pg.cleanup();
    } catch (e) { pages.push({ error: String(e?.message || e).slice(0, 80) }); }
  }
  const n = pdf.numPages; await pdf.loadingTask.destroy();
  return JSON.stringify({ n, pages });
};
const bench = await openBench();
const r = await overDocs(bench, ids, async (page, id, err) => {
  const v = err ? JSON.stringify({ n: 0, pages: [], error: err }) : await page.evaluate(`(${read})(${JSON.stringify(docUrl(id))})`);
  fs.writeFileSync(path.join(out, `${id}.json.gz`), zlib.gzipSync(v));
}, { n: Number(process.env.TABS || 12), ms: 90000 });
await bench.stop();
console.log(r);
process.exit(0);
