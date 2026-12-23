// PDF.js, which reads every PDF the app opens, and what keeps a hostile PDF from running script in it:
//   - the version: pdfjs-dist has the fixes for CVE-2024-4367 (4.2.67) and CVE-2026-16633 (6.2.108), and the copy the page
//     loads (web/vendor/pdfjs) is that version
//   - the settings: every PDF is opened through PDF_OPEN in web/pdf-editor.html (no eval, no WebAssembly)
//   - the page policies of the desktop, Android and Apple apps allow neither
//   - in the real Electron app (dev build): the CVE's proof file runs nothing, with the setting on and off
// Also what a new PDF.js version could break: the JPEG 2000, JBIG2 and fax decoders, Korean text without its font
// (across and down), and the page geometry that places signatures.
//   node test/pdfjs.mjs            (needs npm run build:page)
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { fontMatrixScript, korean, picture, turnedUserUnit } from "./support/pdfjs-fixtures.mjs";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const { _electron: electron } = require("playwright");
const { PDFDocument } = require("pdf-lib");
const read = (...p) => fs.readFileSync(path.join(ROOT, ...p), "utf8");

const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
  return !!ok;
};

/* ---------- the version, the settings and the policies, from the files ---------- */
const FIXED = [6, 2, 108];
const atLeast = (v, min) => { const n = v.split(".").map(Number); for (let i = 0; i < 3; i++) if (n[i] !== min[i]) return n[i] > min[i]; return true; };
const locked = (dir) => JSON.parse(read(dir, "package-lock.json")).packages["node_modules/pdfjs-dist"].version;
const version = locked("desktop");
check(`pdfjs-dist is ${FIXED.join(".")} or later`, atLeast(version, FIXED), version);
check("the mobile and Apple apps use the same version", locked("mobile") === version, locked("mobile"));
for (const f of ["pdf.min.js", "pdf.worker.min.js"]) {
  const text = read("web", "vendor", "pdfjs", f);
  check(`web/vendor/pdfjs/${f} is that version and makes no code from text`, text.includes(`pdfjsVersion = ${version}`) && !/\bnew Function\(|[^.\w]eval\(/.test(text));
}
const page = read("web", "pdf-editor.html");
const settings = /const PDF_OPEN = \{([\s\S]*?)\n\};/.exec(page)?.[1] || "";
check("PDFs are opened without eval and without WebAssembly", /\bisEvalSupported: false\b/.test(settings) && /\buseWasm: false\b/.test(settings));
check("every PDF is opened with those settings", (page.match(/getDocument\(/g) || []).length === 1 && page.includes("pdfjsLib.getDocument({ ...PDF_OPEN, data:"));
// calls this pdf.js no longer has, or that act otherwise: the page often catches errors, so a feature would just find nothing
check("the page has no calls of the old pdf.js, and takes page sizes through viewOf", (page.match(/\.getViewport\(/g) || []).length === 1
  && !/convertToViewportRectangle|Util\.applyTransform|paintJpegXObject|pdf\??\.destroy\(|Object\.\w+\(fo\)/.test(page));
for (const [app, ...file] of [["desktop", "desktop", "src", "main.js"], ["Android", "mobile", "scripts", "build-www.mjs"], ["Apple", "apple", "scripts", "build-www.mjs"]]) {
  const script = /"(script-src [^"]*)"/.exec(read(...file))?.[1] || "";
  check(`${app} page policy: scripts from the app only, no eval`, /^script-src 'self'/.test(script) && !/unsafe-eval|https?:|\*|blob:|data:/.test(script), script);
}

/* ---------- in the app ---------- */
async function main() {
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-pdfjs-")));
  const env = { ...process.env, PDFE_HOME_OVERRIDE: home, PDFE_TEST_NO_DIALOGS: "1" };
  delete env.ELECTRON_RUN_AS_NODE;
  const app = await electron.launch({ args: [DESKTOP], env, timeout: 90_000 });
  const problems = [];
  try {
    const page = await app.firstWindow();
    page.on("pageerror", (e) => problems.push(e.message));
    page.on("console", (m) => { if (m.type() === "error" || /fake worker/i.test(m.text())) problems.push(m.text()); });
    await page.waitForFunction(() => window.__pdfe && window.__pdfe.S.fs && window.__pdfeSeal, null, { timeout: 60_000 });
    check("the page runs that version", (await page.evaluate(() => window.pdfjsLib?.version)) === version);

    // the policy at work, from a timer: code run directly by the test driver is let past the policy
    const refused = await page.evaluate(async () => {
      await new Promise((r) => setTimeout(r, 50));
      const tries = async (f) => { try { await f(); return false; } catch { return true; } };
      return { code: await tries(() => new Function("return 1")()), wasm: await tries(() => WebAssembly.compile(Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0))) };
    });
    check("the page policy refuses code made from text, and WebAssembly", refused.code && refused.wasm, JSON.stringify(refused));
    problems.length = 0; // the two refusals above are logged as errors

    // draws page 1 at 1:1; at: points (in the picture's pixels) to read back
    const draw = (bytes, { at = [], evalSetting = null } = {}) => page.evaluate(async ({ b64, at, evalSetting }) => {
      const data = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
      delete globalThis.__pdfScriptRan;
      const pdf = evalSetting === null ? await window.__pdfeSeal.openScanDoc(data) : await window.pdfjsLib.getDocument({ data, isEvalSupported: evalSetting }).promise;
      const pg = await pdf.getPage(1), vp = pg.getViewport({ scale: 1 }), c = document.createElement("canvas");
      c.width = vp.width; c.height = vp.height;
      const g = c.getContext("2d", { alpha: false });
      await pg.render({ canvasContext: g, viewport: vp }).promise;
      const px = g.getImageData(0, 0, c.width, c.height).data;
      let ink = 0;
      for (let i = 0; i < px.length; i += 4) if (px[i] < 128) ink++;
      const text = (await pg.getTextContent()).items.map((x) => x.str).join("");
      await pdf.loadingTask.destroy();
      return { ran: globalThis.__pdfScriptRan === true, ink, text, at: at.map(([x, y]) => [...px.slice((y * c.width + x) * 4, (y * c.width + x) * 4 + 3)]) };
    }, { b64: Buffer.from(bytes).toString("base64"), at, evalSetting });

    const proof = fontMatrixScript();
    for (const [name, evalSetting] of [["as the app opens it", null], ["with isEvalSupported false", false], ["with isEvalSupported true (only in this test)", true]]) {
      const r = await draw(proof, { evalSetting });
      check(`CVE-2024-4367 proof file, ${name}: no script runs`, !r.ran && r.text === "AAAA", JSON.stringify({ ran: r.ran, text: r.text }));
    }

    const near = (a, b) => a.every((v, i) => Math.abs(v - b[i]) <= 40);
    const disc = [63, 80], box = [128, 80], paper = [92, 26]; // points on the page
    const jpx = await draw(picture("jpx"), { at: [disc, box] });
    check("JPEG 2000 picture", near(jpx.at[0], [220, 30, 40]) && near(jpx.at[1], [20, 60, 200]), JSON.stringify(jpx.at));
    for (const kind of ["jbig2", "fax"]) {
      const r = await draw(picture(kind), { at: [disc, paper] });
      check(`${kind === "fax" ? "fax" : "JBIG2"} picture`, near(r.at[0], [0, 0, 0]) && near(r.at[1], [255, 255, 255]), JSON.stringify(r.at));
    }
    for (const vertical of [false, true]) {
      const words = "계약서제1조서명", r = await draw(korean(words, vertical));
      check(`Korean text without its font, ${vertical ? "down" : "across"}`, r.text.replace(/\s/g, "") === words && r.ink > 100, `${r.text} · ${r.ink} dark pixels`);
    }

    // where a click lands in the file: the same numbers as pdf.js 3 gave
    const place = await page.evaluate(async (b64) => {
      await window.__pdfe.openPdfBytes(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)), "turned.pdf");
      const p = window.__pdfe.S.pages[0];
      return [p.w, p.h, ...p.vp.convertToPdfPoint(10, 20)];
    }, turnedUserUnit().toString("base64"));
    check("a turned page with its own unit keeps the PDF's sizes and places", JSON.stringify(place) === "[160,200,20,10]", JSON.stringify(place));
    // a filled-in form must look filled in where people sign it
    const doc = await PDFDocument.create(), sheet = doc.addPage([300, 200]), form = doc.getForm();
    const name = form.createTextField("name"), tick = form.createCheckBox("tick"), empty = form.createCheckBox("empty");
    name.setText("HONG GILDONG");
    name.addToPage(sheet, { x: 20, y: 140, width: 200, height: 24, borderWidth: 0 });
    tick.addToPage(sheet, { x: 20, y: 80, width: 40, height: 40 });
    empty.addToPage(sheet, { x: 120, y: 80, width: 40, height: 40 });
    tick.check();
    const seen = await page.evaluate(async (b64) => {
      const P = window.__pdfe;
      await P.openPdfBytes(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)), "form.pdf");
      P.showEditor();
      for (let i = 0; i < 100 && !P.S.pages[0].canvas; i++) await new Promise((r) => setTimeout(r, 100));
      const c = P.S.pages[0].canvas, k = c.width / 300, g = c.getContext("2d");
      const dark = (x, y, w, h) => { const d = g.getImageData(x * k, y * k, w * k, h * k).data; let n = 0; for (let i = 0; i < d.length; i += 4) if (d[i] < 128) n++; return n; };
      return { text: dark(22, 38, 196, 20), tick: dark(26, 86, 28, 28), empty: dark(126, 86, 28, 28) };
    }, Buffer.from(await doc.save()).toString("base64"));
    check("the editor shows a form's text and ticks", seen.text > 50 && seen.tick > 20 && seen.empty === 0, JSON.stringify(seen));
    check("no page errors, and pdf.js runs in its worker", problems.length === 0, problems.slice(0, 3).join(" | "));
  } catch (e) {
    check("run", false, e?.stack || String(e));
  } finally {
    await app.close().catch(() => {});
    fs.rmSync(home, { recursive: true, force: true });
  }
  const failed = results.filter((r) => !r.ok).length;
  console.log(`\n${results.length - failed}/${results.length} PDF.js checks passed`);
  process.exit(failed ? 1 : 0);
}
main().catch((e) => { console.error(e); process.exit(1); });
