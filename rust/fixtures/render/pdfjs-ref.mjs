// DEV TOOL ONLY (not part of the Rust app; it drives the current Electron app's pdf.js to make test references).
// Reference renders with the current app's pdf.js (web/vendor/pdfjs, opened by the page's own code, so with its packed
// cmaps and standard fonts), in headless Chromium (Playwright from desktop/node_modules). The images and results kept in
// this folder were made with the app's earlier pdf.js, 3.11.174. Also runs the app's own scanHiddenText code taken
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
const setupCode = html.slice(html.indexOf("const BASE = document.baseURI"), html.indexOf("/* ====", html.indexOf("const closePdf ="))); // how the app opens a PDF

const browser = await chromium.launch({ headless: true, executablePath: process.env.CHROME_HEADLESS || undefined });
const page = await browser.newPage();
page.on("console", (m) => { if (m.type() === "error") console.error("page:", m.text()); });
// nothing is fetched from the network: http://localhost:1 is answered from web/vendor/pdfjs
await page.route("**/*", (route) => {
  const u = new URL(route.request().url()), name = path.basename(u.pathname);
  if (u.pathname === "/") return route.fulfill({ contentType: "text/html", body: '<!doctype html><body></body><script type="module">import * as lib from "./vendor/pdfjs/pdf.min.js"; window.pdfjsLib = lib;</script>' });
  const f = path.join(ROOT, "web", "vendor", "pdfjs", name);
  return fs.existsSync(f) ? route.fulfill({ contentType: name.endsWith(".js") ? "text/javascript" : "application/json", body: fs.readFileSync(f) }) : route.abort();
});
await page.goto("http://localhost:1/");
await page.waitForFunction(() => window.pdfjsLib);
// the app's code, as is
await page.evaluate((code) => { (0, eval)(`(() => { ${code}\nwindow.scanHiddenText = scanHiddenText; window.openScanDoc = openScanDoc; })()`); }, setupCode + scanCode);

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
    pdf.loadingTask.destroy();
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
