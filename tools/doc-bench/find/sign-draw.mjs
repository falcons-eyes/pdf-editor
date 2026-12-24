// node sign-draw.mjs --side dev|held: the pages of sign-pages-<side>.json drawn for labelling (long side 1500 px), and the
// pages without text read by Vision into the OCR store. The app's findSignSpots is not called here.
import fs from "node:fs";
import path from "node:path";
import { DATA, docUrl, openBench, overDocs } from "../app.mjs";
import { PAGE_LIB, readers } from "./ocr.mjs";
const side = process.argv[process.argv.indexOf("--side") + 1], OUT = path.join(DATA, "out/find"), dir = path.join(OUT, "sign", side); fs.mkdirSync(dir, { recursive: true });
const rows = JSON.parse(fs.readFileSync(path.join(OUT, `sign-pages-${side}.json`), "utf8")), lib = readers("vision", 2), bench = await openBench(), ready = new WeakSet();
const r = await overDocs(bench, rows.map((x, k) => ({ ...x, k })), async (page, it, err) => {
  if (err) return console.log("failed", it.k, err);
  if (!ready.has(page)) { ready.add(page); await page.evaluate(PAGE_LIB); await page.exposeFunction("__benchRead", (k, b) => lib.read(k, b)); }
  const v = await page.evaluate(async ({ url, key, i, scan, done }) => {
    const { pdf, pages: [p] } = await window.__bench.open({ url, key }, [i], scan ? { done: done ? [i] : [] } : null);
    if (scan) { window.__bench.ocr(); await window.__pdfeSend.findInPages([p], { kinds: ["card"], ocr: "run" }); }
    const pg = await pdf.getPage(i + 1), s = 1500 / Math.max(p.w, p.h), vp = pg.getViewport({ scale: s }), c = document.createElement("canvas");
    c.width = Math.floor(vp.width); c.height = Math.floor(vp.height);
    await pg.render({ canvasContext: c.getContext("2d", { alpha: false }), viewport: vp }).promise;
    const b = c.toDataURL("image/png").split(",")[1]; await pdf.loadingTask.destroy();
    return { b, w: p.w, h: p.h };
  }, { url: docUrl(it.doc), key: it.doc, i: it.page, scan: it.why === "scan" || it.blank, done: lib.has(`${it.doc}-${it.page}`) });
  fs.writeFileSync(path.join(dir, `${it.k}.png`), Buffer.from(v.b, "base64")); fs.writeFileSync(path.join(dir, `${it.k}.json`), JSON.stringify({ w: v.w, h: v.h }));
}, { n: 4, ms: 240000 });
lib.stop(); await bench.stop(); console.log(side, r); process.exit(0);
