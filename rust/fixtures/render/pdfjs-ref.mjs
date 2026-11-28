// DEV TOOL ONLY (not part of the Rust app; it drives the current Electron app's pdf.js to make test references).
// Reference renders with the current app's pdf.js (3.11.174, same packed cmaps / standard fonts as web/vendor/pdfjs),
// in headless Chromium (Playwright from desktop/node_modules). Also runs the app's own scanHiddenText code taken
// from web/pdf-editor.html, and docPrint's text normalisation. Writes <stem>-p<N>.png and results.json.
//
//   node rust/fixtures/render/pdfjs-ref.mjs <out dir> <scale> <pdf>...
//   (then: rename results.json to pdfjs-expected.json; tests use scale 1)
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { createRequire } from "node:module";

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname), "../../..");
const require = createRequire(ROOT + "/desktop/package.json");
const { chromium } = require("playwright");

const [outDir, scaleArg, ...files] = process.argv.slice(2);
const scale = +scaleArg || 1;
fs.mkdirSync(outDir, { recursive: true });
const html = fs.readFileSync(ROOT + "/web/pdf-editor.html", "utf8");
const scanCode = html.slice(html.indexOf("const HID_MAX_PAGES"), html.indexOf("// Verify: the No AI notice")); // ... scanHiddenText
const pdfjs = fs.readFileSync(ROOT + "/desktop/node_modules/pdfjs-dist/build/pdf.min.js", "utf8");
const worker = fs.readFileSync(ROOT + "/web/vendor/pdfjs/pdf.worker.min.js", "utf8");
const cmaps = JSON.parse(fs.readFileSync(ROOT + "/web/vendor/pdfjs/cmaps-ko.json", "utf8"));
const fonts = JSON.parse(fs.readFileSync(ROOT + "/web/vendor/pdfjs/standard-fonts.json", "utf8"));

const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_HEADLESS || undefined });
const page = await browser.newPage();
page.on("console", (m) => { if (m.type() === "error") console.error("page:", m.text()); });
await page.setContent("<!doctype html><body></body>");
await page.addScriptTag({ content: pdfjs });
await page.evaluate(({ worker, cmaps, fonts, scanCode }) => {
  pdfjsLib.GlobalWorkerOptions.workerSrc = URL.createObjectURL(new Blob([worker], { type: "text/javascript" }));
  const b64bytes = (s) => { const b = atob(s); const a = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) a[i] = b.charCodeAt(i); return a; };
  window.PackedCMapFactory = class { async fetch({ name }) { const s = cmaps[name]; if (!s) throw new Error(`CMap ${name} is not bundled`); return { cMapData: b64bytes(s), compressionType: pdfjsLib.CMapCompressionType.BINARY }; } };
  window.PackedFontFactory = class { async fetch({ filename }) { const s = fonts[filename]; if (!s) throw new Error(`Font ${filename} is not bundled`); return b64bytes(s); } };
  // the app's code, as is
  (0, eval)(scanCode + "\nwindow.scanHiddenText = scanHiddenText; window.openScanDoc = openScanDoc;");
}, { worker, cmaps, fonts, scanCode });

const results = {};
for (const f of files) {
  const b64 = fs.readFileSync(f).toString("base64");
  const stem = path.basename(f, ".pdf");
  const r = await page.evaluate(async ({ b64, scale }) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const pdf = await window.openScanDoc(bytes);
    const out = { pages: [], sizes: [], text: "", times: [] };
    for (let i = 1; i <= pdf.numPages; i++) {
      const pg = await pdf.getPage(i);
      const vp1 = pg.getViewport({ scale: 1 });
      out.sizes.push(`${Math.round(vp1.width)}x${Math.round(vp1.height)}`);
      const vp = pg.getViewport({ scale });
      const c = document.createElement("canvas");
      c.width = Math.ceil(vp.width); c.height = Math.ceil(vp.height);
      const t0 = performance.now();
      await pg.render({ canvasContext: c.getContext("2d", { alpha: false }), viewport: vp, annotationMode: pdfjsLib.AnnotationMode.ENABLE_FORMS }).promise;
      out.times.push(performance.now() - t0);
      out.pages.push(c.toDataURL("image/png"));
      if (i === 1) out.text = (await pg.getTextContent()).items.map((x) => x.str || "").join("");
    }
    pdf.destroy();
    const hidden = await window.scanHiddenText(bytes.slice());
    return { ...out, hidden };
  }, { b64, scale });
  r.pages.forEach((d, i) => fs.writeFileSync(path.join(outDir, `${stem}-p${i + 1}.png`), Buffer.from(d.split(",")[1], "base64")));
  const norm = r.text.normalize("NFKC").replace(/\s+/g, "").toLowerCase();
  const fp = { text: norm.length >= 8 ? crypto.createHash("sha256").update(norm, "utf8").digest("hex") : null, sizes: r.sizes.join(";") };
  results[stem] = { fp, norm, hidden: r.hidden, renderMs: r.times.map((t) => +t.toFixed(1)) };
  console.log(stem, JSON.stringify({ fp, hidden: r.hidden.findings, ms: results[stem].renderMs }));
}
fs.writeFileSync(path.join(outDir, "results.json"), JSON.stringify(results, null, 1));
await browser.close();
