// Scan with the camera, web side (docs/superpowers/specs/2026-12-16-scan-camera-design.md, S2 web and S4), driven
// through web/pdf-editor.html with the dev server's stand-in for the desktop app. desktop.scanPages, scanFind and
// scanFlatten are stubbed in the page (the Android app, the iOS app and Electron give the real ones); OCR is the
// same stub as test/workflows-scan.mjs (two lines at known pixels).
//
// Checks:
//   - the camera (desktop.scanPages): shown only where it exists, never in sign here mode; two scans → two pages at
//     the end, one photo each, each with its OCR layer; the find bar finds a word of theirs; the hidden text check
//     calls their text a scan's (maybe), nothing hidden; cancel ([]) does nothing; from the Library home it makes a
//     new document ("Scan 2026-12-16 14.05.pdf") that opens ready to sign
//   - photos from disk straightened (desktop.scanFind / scanFlatten, Electron): the corner sheet shows the found
//     corners, a corner is dragged (a loupe while dragging), moved with the arrow keys, never made concave; the
//     document look and a quarter turn reach the flattening; several photos step back and forth; Esc changes
//     nothing; the pages come out one photo each, read like any photo page; from the home it makes a new document;
//     when the addon and the browser read a photo's orientation differently, both get the photo as shown
//   - scans are never dropped: pages busy past the wait, or another document opened while they're read, and they
//     become a new document with a toast saying so, read like any scan (their OCR layer, found by the find bar)
//   - with the real addon (desktop/native/sw_ocr.node exporting findPaper) and test/fixtures/scan/paper-photo.jpg:
//     the sheet finds the paper, and the page comes out flattened, A4-shaped and upright (the real engine reads it)
// Desktop mode (1360 × 900) and Android mode (412 × 880, touch) for the camera; desktop only for the corner sheet.
//
//   node test/workflows-scan-camera.mjs                     both modes
//   node test/workflows-scan-camera.mjs --mode android      one mode (--mode none --electron: only the Electron part)
//   node test/workflows-scan-camera.mjs --shots DIR         also screenshots for review (light/dark, wide/390 px)
// Needs what test/workflows-scan.mjs needs. Screenshots go to test/out/workflows-scan-camera/.
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { easyOff } from "./support/easy.mjs";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const OUT = path.join(DESKTOP, "test", "out", "workflows-scan-camera");
const { chromium } = require("playwright");
const { PDFDocument, StandardFonts } = require("pdf-lib");

const argv = process.argv.slice(2);
const flag = (n) => { const i = argv.indexOf(n); return i >= 0 ? argv[i + 1] : undefined; };
const MODES = flag("--mode") ? [flag("--mode")].filter((m) => m !== "none") : ["desktop", "android"];
const SHOTS = flag("--shots") ? path.resolve(flag("--shots")) : null;
const NATIVE = path.join(DESKTOP, "native", "sw_ocr.node");
const PAPER = path.join(DESKTOP, "test", "fixtures", "scan", "paper-photo.jpg");

const results = [];
let prefix = "";
const check = (name, ok, detail = "") => {
  results.push({ name: prefix + name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${prefix}${name}${!ok && detail !== "" ? ` — ${typeof detail === "string" ? detail : JSON.stringify(detail)}` : ""}`);
  return !!ok;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function inMode(page, mode) {
  const bar = await page.evaluate(() => (getComputedStyle(document.getElementById("mode-bar")).display !== "none" ? "#mode-bar" : "#mode-switch"));
  const keep = await page.evaluate((m) => window.__pdfe.S.mode === m && !!window.__pdfe.SHEET?.side, mode);
  if (!keep) await page.click(`${bar} [data-mode-btn=${mode}]`);
  await page.waitForFunction((m) => window.__pdfe.S.mode === m, mode);
  await sleep(150);
}
async function panelBtn(page, mode, sel) {
  await inMode(page, mode);
  await page.evaluate((s) => document.querySelector(s)?.scrollIntoView({ block: "nearest" }), sel);
  await page.click(sel);
}
const visible = (page, sel) => page.evaluate((s) => { const n = document.querySelector(s); return !!n && n.getClientRects().length > 0 && getComputedStyle(n).visibility !== "hidden"; }, sel);

/* ---------- fixtures ---------- */
const CRC = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc32 = (buf) => { let c = 0xffffffff; for (const b of buf) c = CRC[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function png(w, h, paint) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 3 + 1)] = 0; for (let x = 0; x < w; x++) { const [r, g, b] = paint(x, y); const i = y * (w * 3 + 1) + 1 + x * 3; raw[i] = r; raw[i + 1] = g; raw[i + 2] = b; } }
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc32(td)); return Buffer.concat([len, td, c]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}
async function notesPdf(title) { // the title keeps copies apart (the app knows a document by its bytes)
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.setTitle(title);
  const p = doc.addPage([595.28, 841.89]);
  p.drawText("The total is due on Friday.", { x: 60, y: 770, size: 14, font });
  return doc.save();
}

/* ---------- the dev server, the browser ---------- */
const portFree = (port) => new Promise((res) => { const s = net.createServer().once("error", () => res(false)).once("listening", () => s.close(() => res(true))).listen(port, "127.0.0.1"); });
async function startServer() {
  let port = null;
  for (let p = 4591; p <= 4600 && !port; p++) if (await portFree(p)) port = p;
  if (!port) throw new Error("no free port in 4591 to 4600");
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-wf-scancam-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for test/workflows-scan-camera.mjs\n");
  easyOff(home); // these test the editor and the Library, not the phone's steps
  for (const d of ["Documents", "Downloads", "Desktop", "Pictures"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  for (const n of ["notes-cam", "notes-event", "notes-cancel", "notes-flat", "notes-flat-esc", "notes-kiosk", "notes-shots", "notes-orient", "notes-busy", "notes-switch-a", "notes-switch-b"]) fs.writeFileSync(path.join(home, "Documents", `${n}.pdf`), await notesPdf(n));
  fs.writeFileSync(path.join(home, "Pictures", "receipt.png"), png(1200, 900, (x, y) => [235 - (y % 20), 232, 228 - (x % 25)]));
  fs.writeFileSync(path.join(home, "Pictures", "second.png"), png(600, 800, (x, y) => [225, 230 - (x % 20), 236 - (y % 30)]));
  if (fs.existsSync(PAPER)) fs.copyFileSync(PAPER, path.join(home, "Pictures", "paper-photo.jpg"));
  const proc = spawn("python3", [path.join(ROOT, "web", "dev_server.py"), String(port)], { env: { ...process.env, PDFE_DEV_HOME: home }, stdio: "ignore" });
  for (let i = 0; i < 50; i++) {
    try { const r = await fetch(`http://localhost:${port}/vendor/pdfjs/LICENSE.txt`); if (r.ok) break; } catch {}
    await sleep(100);
  }
  return { port, home, stop: () => { proc.kill(); fs.rmSync(home, { recursive: true, force: true }); } };
}
function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const cache = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  if (!fs.existsSync(cache)) return undefined;
  for (const d of fs.readdirSync(cache).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse()) {
    for (const arch of ["chrome-mac-arm64", "chrome-mac", "chrome-mac-x64"]) {
      const p = path.join(cache, d, arch, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
      if (fs.existsSync(p)) return p;
    }
  }
  return undefined;
}
const LIBS = {
  "pdf.min.js": path.join(DESKTOP, "node_modules", "pdfjs-dist", "build", "pdf.min.js"),
  "pdf-lib.min.js": path.join(DESKTOP, "node_modules", "pdf-lib", "dist", "pdf-lib.min.js"),
};
async function openApp(browser, port, mode, { width, height, dark = false, lang = "en" } = {}) {
  const android = mode === "android";
  const ctx = await browser.newContext({
    ...(android
      ? { viewport: { width: width || 412, height: height || 880 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true }
      : { viewport: { width: width || 1360, height: height || 900 }, deviceScaleFactor: SHOTS ? 2 : 1 }),
    locale: lang === "ko" ? "ko-KR" : "en-US", colorScheme: dark ? "dark" : "light",
  });
  await ctx.route("**/*", (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${port}/`)) return route.continue();
    const lib = Object.keys(LIBS).find((k) => u.startsWith("https://cdnjs.cloudflare.com/") && u.endsWith("/" + k));
    if (lib) return route.fulfill({ status: 200, contentType: "application/javascript", headers: { "access-control-allow-origin": "*" }, body: fs.readFileSync(LIBS[lib]) });
    return route.abort();
  });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !/net::ERR_FAILED|Failed to load resource/.test(m.text())) errors.push(m.text()); });
  const q = android ? "desktop=1&standalone=1&sandboxed=1&os=android&mobile=1" : "desktop=1&standalone=1";
  await page.goto(`http://localhost:${port}/?${q}`);
  await page.waitForFunction(() => window.__pdfe && window.__pdfeSend && window.__pdfeScan && window.__pdfe.S.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  await page.evaluate((l) => window.__pdfe.setLang(l), lang);
  return { ctx, page, errors };
}

/* ---------- stubs ---------- */
const STUB_TEXT = "카페 새솔 영수증\nReceipt total 14,000";
async function stubOcr(page) {
  await page.evaluate((text) => {
    window.__ocrCalls = [];
    window.__pdfeSend.OCR.off = false;
    window.__pdfe.S.desktop.ocrPage = async (png) => {
      const bmp = await createImageBitmap(new Blob([png], { type: "image/png" }));
      if (bmp.width <= 64 && bmp.height <= 64) return { engine: "stub", width: bmp.width, height: bmp.height, text: "", boxes: [] };
      window.__ocrCalls.push({ w: bmp.width, h: bmp.height });
      const boxes = []; let line = 0, col = 0;
      for (const c of text) {
        if (c === "\n") { boxes.push(null); line++; col = 0; continue; }
        const x = 100 + col * 20, y = 100 + line * 200; col++;
        boxes.push([x, y, x + 20, y, x + 20, y + 40, x, y + 40]);
      }
      return { engine: "stub", width: bmp.width, height: bmp.height, text, boxes };
    };
  }, STUB_TEXT);
}
// desktop.scanPages: `n` flattened JPEGs (base64), as the Android, iOS and Mac flows hand them over; [] = cancelled
async function stubCamera(page, n = 2) {
  await page.evaluate(async (n) => {
    const shots = [];
    for (let k = 0; k < n; k++) {
      const c = document.createElement("canvas"); c.width = 1240; c.height = 1754;
      const g = c.getContext("2d"); g.fillStyle = "#fbfaf6"; g.fillRect(0, 0, c.width, c.height);
      g.fillStyle = "#333"; for (let y = 160; y < 1600; y += 70) g.fillRect(120, y, 700 + ((y * 7 + k * 90) % 300), 18);
      const url = c.toDataURL("image/jpeg", 0.9);
      shots.push({ jpeg: url.slice(url.indexOf(",") + 1), w: c.width, h: c.height });
    }
    window.__scanCalls = 0; window.__scanNext = shots;
    window.__pdfe.S.desktop.scanPages = async () => { window.__scanCalls++; const r = window.__scanNext; return r; };
    window.__pdfeScan.sync();
  }, n);
}
// desktop.scanFind / scanFlatten: a found quad inside the photo; the flattening is a plain white A4-ish JPEG
async function stubFlat(page, { found = true, looks = true } = {}) {
  await page.evaluate(([found, looks]) => {
    window.__findCalls = []; window.__flatCalls = [];
    const S = window.__pdfe.S;
    S.desktop.scanFind = async (bytes) => {
      const bmp = await createImageBitmap(new Blob([bytes]));
      const W = bmp.width, H = bmp.height;
      window.__findCalls.push({ W, H, n: bytes.length });
      return { width: W, height: H, quad: found ? [[0.1 * W, 0.08 * H], [0.9 * W, 0.1 * H], [0.88 * W, 0.92 * H], [0.12 * W, 0.9 * H]] : null };
    };
    S.desktop.scanLooks = looks; // an addon with flattenLook: the four looks and the sliders
    S.desktop.scanFlatten = async (bytes, quad, opts) => {
      const bmp = await createImageBitmap(new Blob([bytes]));
      window.__flatCalls.push({ W: bmp.width, H: bmp.height, quad: JSON.parse(JSON.stringify(quad)), opts: { ...opts } });
      const c = document.createElement("canvas"); c.width = 1000; c.height = 1414;
      const g = c.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, 1000, 1414); g.fillStyle = "#222"; g.fillRect(100, 120, 600, 20);
      return new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/jpeg", 0.9))).arrayBuffer());
    };
    window.__pdfeScan.sync();
  }, [found, looks]);
}

const waitPages = (page, n) => page.waitForFunction((n) => window.__pdfe.S.pages.length === n && !document.querySelector("#pg-list[aria-busy]"), n, { timeout: 30000 });
async function openDoc(page, mode, name, pages = 1) {
  await page.evaluate((n) => { for (const d of document.querySelectorAll("dialog[open]")) d.close(); window.__pdfe.showHome(); window.__shimDialogNext = [`~/Documents/${n}`]; }, name);
  await page.click(mode === "android" ? "#bb-open" : "#btn-open");
  await page.waitForFunction(([n, k]) => window.__pdfe.S.doc?.name === n && window.__pdfe.S.pages.length === k && window.__pdfe.S.rec && window.__pdfe.S.view === "editor", [name, pages], { timeout: 20000 });
}
async function goHome(page) {
  await page.evaluate(() => { for (const d of document.querySelectorAll("dialog[open]")) d.close(); window.__pdfe.closeSheet?.(false); window.__pdfe.showHome(); });
  await sleep(200);
}
const pageText = (page, i) => page.evaluate(async (i) => { const P = window.__pdfe.S.pages[i]; return (await window.__pdfeSend.pageText(P.pg, P.vp)).text.replace(/\s+/g, " "); }, i);
async function save(page) {
  await page.evaluate(() => { window.__pdfeLastExport = null; window.__pdfe.openSaveDialog(); });
  await page.waitForSelector("#dlg-save[open]");
  await page.click("#save-ok");
  await page.waitForFunction(() => window.__pdfeLastExport && !document.querySelector("#btn-done .spinner"), null, { timeout: 30000 });
  await page.evaluate(() => { const d = document.getElementById("dlg-save"); if (d.open) d.close(); });
}
// each page: how many pictures it draws and the size of the first (the saved bytes, read with pdf-lib)
async function pictures(bytes) {
  const doc = await PDFDocument.load(bytes), out = [];
  for (const p of doc.getPages()) {
    const xo = p.node.Resources()?.lookup?.(require("pdf-lib").PDFName.of("XObject"));
    const imgs = xo ? xo.keys().map((k) => xo.lookup(k)).filter((s) => String(s?.dict?.get(require("pdf-lib").PDFName.of("Subtype"))) === "/Image") : [];
    out.push({ n: imgs.length, w: imgs[0] ? +String(imgs[0].dict.get(require("pdf-lib").PDFName.of("Width"))) : 0, h: imgs[0] ? +String(imgs[0].dict.get(require("pdf-lib").PDFName.of("Height"))) : 0 });
  }
  return out;
}
async function shot(page, name) {
  fs.mkdirSync(OUT, { recursive: true });
  await sleep(300);
  await page.screenshot({ path: path.join(OUT, name + ".png") });
}

/* ---------- the camera (S2, web side) ---------- */
async function entryPoints(page, mode) {
  await openDoc(page, mode, "notes-kiosk.pdf");
  // without desktop.scanPages: nothing to see
  await page.evaluate(() => { delete window.__pdfe.S.desktop.scanPages; delete window.__pdfe.S.desktop.scanFind; delete window.__pdfe.S.desktop.scanFlatten; window.__pdfeScan.sync(); });
  await inMode(page, "pages");
  check("no desktop.scanPages: no camera button in the pages panel", !(await visible(page, "#mp-pages-scan")));
  await page.evaluate(() => window.__pdfe.openPagesDlg?.() ?? document.getElementById("mp-pages-open").click());
  await page.waitForSelector("#dlg-pages[open]");
  check("no desktop.scanPages: none in 쪽 정리 either", !(await visible(page, "#pg-scan")) && !(await visible(page, "#pg-flat")));
  await page.evaluate(() => document.getElementById("dlg-pages").close());
  await goHome(page);
  check("no desktop.scanPages: no scan card on the home", !(await visible(page, "#scan-entry-btn")));
  // with it
  await stubCamera(page);
  check("desktop.scanPages: the scan card on the home", await visible(page, "#scan-entry-btn"));
  await openDoc(page, mode, "notes-kiosk.pdf");
  await inMode(page, "pages");
  check("desktop.scanPages: 'Scan with camera' in the pages panel", await visible(page, "#mp-pages-scan"));
  const lbl = await page.evaluate(() => document.getElementById("mp-pages-scan").textContent.trim());
  check("the button says what it does", lbl === "Scan with camera", lbl);
  await page.evaluate(() => document.getElementById("mp-pages-open").click());
  await page.waitForSelector("#dlg-pages[open]");
  check("desktop.scanPages: next to 'Add pages from images' in 쪽 정리", await visible(page, "#pg-scan") && await page.evaluate(() => document.getElementById("pg-add-img").nextElementSibling?.id === "pg-scan"));
  check("no scanFind/scanFlatten: no 'straighten' button", !(await visible(page, "#pg-flat")));
  await page.evaluate(() => document.getElementById("dlg-pages").close());
  // sign here mode hides them, and the camera never starts there
  const ks = await page.evaluate(async () => {
    const K = window.__pdfeKiosk.KIOSK; K.on = true; document.documentElement.classList.add("ks-on");
    const seen = ["#mp-pages-scan", "#pg-scan", "#scan-entry-btn"].map((s) => { const n = document.querySelector(s); return !!n && n.getClientRects().length > 0; });
    const before = window.__scanCalls; await window.__pdfeScan.scanWithCamera();
    const r = { seen, called: window.__scanCalls - before };
    K.on = false; document.documentElement.classList.remove("ks-on");
    return r;
  });
  check("sign here mode: no scan button anywhere, and the camera doesn't start", ks.seen.every((x) => !x) && ks.called === 0, ks);
}

async function camera(page, mode) {
  await openDoc(page, mode, "notes-cam.pdf");
  await stubOcr(page); await stubCamera(page, 2);
  await page.evaluate(() => { window.__pdfe.S.prefs.sheetPer = 4; }); // a receipts sheet preference: scans still go one a page
  await page.evaluate(() => { window.__toasts = []; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.classList?.contains("toast")) window.__toasts.push(n.textContent); }).observe(document.body, { childList: true, subtree: true }); });
  await panelBtn(page, "pages", "#mp-pages-scan");
  await waitPages(page, 3);
  await page.waitForFunction(() => window.__toasts.some((x) => /Added 2 scanned pages/.test(x)), null, { timeout: 5000 }).catch(() => {});
  const st = await page.evaluate(() => ({ calls: window.__scanCalls, ocr: window.__ocrCalls.length, sizes: window.__ocrCalls, toasts: window.__toasts, name: window.__pdfe.S.doc.name, mode: window.__pdfe.S.mode }));
  check("two scans → two pages at the end of the open document", st.calls === 1 && st.name === "notes-cam.pdf", st);
  check("each scan is read once, at its own size", st.ocr === 2 && st.sizes.every((s) => s.w === 1240 && s.h === 1754), st.sizes);
  check("a toast says what was added", st.toasts.some((x) => /Added 2 scanned pages at the end/.test(x)), st.toasts);
  const t1 = await pageText(page, 1), t2 = await pageText(page, 2), t0 = await pageText(page, 0);
  check("each scanned page carries its OCR layer", t1.includes("카페 새솔 영수증") && t2.includes("Receipt total 14,000"), { t1, t2 });
  check("the document's own page is as it was", /The total is due on Friday\./.test(t0) && !t0.includes("새솔"), t0);
  // one photo a page (never the sheet grid), A4 portrait, even when the grid preference says 4
  await save(page);
  const pics = await pictures(await page.evaluate(() => Array.from(window.__pdfeLastExport)).then((a) => Uint8Array.from(a)));
  check("one picture a page, whatever 'photos per page' says", pics.length === 3 && pics[1].n === 1 && pics[2].n === 1 && pics[1].w === 1240 && pics[1].h === 1754, pics);
  const hid = await page.evaluate(async () => (await window.__pdfeSeal.scanHiddenText(window.__pdfeLastExport.slice())).findings.map((f) => ({ page: f.page, kind: f.kind, sev: f.sev })));
  check("the hidden text check: their text is a scan's (maybe), nothing hidden", hid.length >= 1 && hid.every((f) => (f.page === 2 || f.page === 3) && f.kind === "scan" && f.sev === "maybe"), hid);
  // the find bar
  if (mode === "desktop") {
    await page.evaluate(() => { const s = document.getElementById("stage"); s.scrollTop = 0; s.focus(); });
    await page.keyboard.press("Control+f");
  } else await page.evaluate(() => window.__pdfeFindBar.open());
  await page.waitForFunction(() => !document.getElementById("fbar").hidden, null, { timeout: 5000 });
  await page.fill("#fbar-q", "새솔");
  await page.waitForFunction(() => document.getElementById("fbar-count")?.textContent.trim() === "1/2", null, { timeout: 8000 }).catch(() => {});
  const fb = await page.evaluate(() => ({ count: document.getElementById("fbar-count").textContent.trim(), pages: [...document.querySelectorAll(".fbar-mark")].map((n) => +n.closest(".page")?.dataset.i) }));
  check("the find bar finds a word on both scanned pages", fb.count === "1/2" && JSON.stringify(fb.pages.sort()) === "[1,2]", fb);
  await shot(page, `${mode}-scanned-pages`);
  await page.evaluate(() => { window.__pdfeFindBar.close(); window.__pdfe.S.prefs.sheetPer = 1; });
}

async function cancel(page, mode) {
  await openDoc(page, mode, "notes-cancel.pdf");
  await stubOcr(page); await stubCamera(page, 1);
  await page.evaluate(() => { window.__scanNext = []; window.__toastsC = []; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.classList?.contains("toast")) window.__toastsC.push(n.textContent); }).observe(document.body, { childList: true, subtree: true }); });
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  await panelBtn(page, "pages", "#mp-pages-scan");
  await sleep(800);
  const st = await page.evaluate(() => ({ calls: window.__scanCalls, pages: window.__pdfe.S.pages.length, docs: window.__pdfe.S.docs.length, ocr: window.__ocrCalls.length, toasts: window.__toastsC, name: window.__pdfe.S.doc.name, hist: window.__pdfe.S.history.length }));
  check("cancel ([]): nothing added, nothing read, no message, no undo step", st.calls === 1 && st.pages === 1 && st.docs === docs0 && st.ocr === 0 && !st.toasts.length && st.hist === 0 && st.name === "notes-cancel.pdf", st);
  // from the home too: no new document
  await goHome(page);
  await page.click("#scan-entry-btn");
  await sleep(800);
  check("cancel from the home: no new document, still home", await page.evaluate((d0) => window.__pdfe.S.docs.length === d0 && window.__pdfe.S.view === "home", docs0));
}

async function newDoc(page, mode) {
  await stubOcr(page); await stubCamera(page, 2);
  await goHome(page);
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  await shot(page, `${mode}-home-scan-card`);
  await page.click("#scan-entry-btn");
  await page.waitForFunction((d0) => window.__pdfe.S.view === "editor" && window.__pdfe.S.docs.length === d0 + 1 && window.__pdfe.S.pages.length === 2, docs0, { timeout: 30000 });
  const st = await page.evaluate(() => ({ name: window.__pdfe.S.doc.name, rec: window.__pdfe.S.rec?.name, sample: window.__pdfe.S.doc.isSample, mode: window.__pdfe.S.mode, ocr: window.__ocrCalls.length, first: window.__pdfe.S.docs[0]?.name }));
  check("from the home: a new document of the two scans, in the Library", st.rec === st.name && !st.sample && st.first === st.name && st.ocr === 2, st);
  check("named like 'Scan 2026-12-16 14.05.pdf'", /^Scan \d{4}-\d{2}-\d{2} \d{2}\.\d{2}\.pdf$/.test(st.name), st.name);
  check("it opens ready to sign (서명·도장)", st.mode === "sign", st.mode);
  const t1 = await pageText(page, 1);
  check("its pages carry their OCR layer", t1.includes("Receipt total 14,000"), t1);
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  await goHome(page);
  await stubCamera(page, 1);
  await page.click("#scan-entry-btn");
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 1, null, { timeout: 30000 });
  const ko = await page.evaluate(() => window.__pdfe.S.doc.name);
  check("in Korean: '스캔 2026-12-16 14.05.pdf'", /^스캔 \d{4}-\d{2}-\d{2} \d{2}\.\d{2}\.pdf$/.test(ko), ko);
  await page.evaluate(() => window.__pdfe.setLang("en"));
}

// scans no scanPages() call waits for (window event "pdfe:scanned": the Mac's File menu, the iPad's menu); a pending
// scanPages() locks nothing; rejections: EPERM and EBUSY quiet, the rest said
async function events(page, mode) {
  await openDoc(page, mode, "notes-event.pdf");
  await stubOcr(page); await stubCamera(page, 1);
  const fire = (n) => page.evaluate((n) => { window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: window.__scanNext.slice(0, n) })); }, n);
  await fire(1);
  await waitPages(page, 2);
  check("pdfe:scanned: the scans go into the open document", await page.evaluate(() => window.__pdfe.S.doc.name === "notes-event.pdf" && window.__ocrCalls.length === 1));
  // two batches at once: both arrive, one after the other
  await page.evaluate(() => { const d = window.__scanNext; window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: d })); window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: d })); });
  await waitPages(page, 4);
  check("two batches at once: both added, in turn", await page.evaluate(() => window.__pdfe.S.pages.length === 4));
  // sign here mode: ignored
  const ks = await page.evaluate(async () => {
    const K = window.__pdfeKiosk.KIOSK; K.on = true;
    window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: window.__scanNext }));
    await new Promise((r) => setTimeout(r, 800));
    K.on = false; return window.__pdfe.S.pages.length;
  });
  check("pdfe:scanned in sign here mode: ignored", ks === 4, ks);
  // at home: a new document
  await goHome(page);
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  await fire(1);
  await page.waitForFunction((d0) => window.__pdfe.S.view === "editor" && window.__pdfe.S.docs.length === d0 + 1, docs0, { timeout: 30000 });
  check("pdfe:scanned at home: a new document", await page.evaluate(() => /^Scan /.test(window.__pdfe.S.doc.name) && window.__pdfe.S.pages.length === 1));
  // a scanPages() that never settles (a Mac waiting on the phone) locks nothing
  await openDoc(page, mode, "notes-event.pdf", 4);
  await page.evaluate(() => { window.__pdfe.S.desktop.scanPages = () => new Promise(() => {}); window.__pdfeScan.scanWithCamera(); });
  await sleep(300);
  check("a pending scanPages() leaves the buttons usable", await page.evaluate(() => !document.getElementById("mp-pages-scan").disabled && !document.getElementById("pg-add-img").disabled && !window.__pdfeScan.SCAN.busy));
  // rejections
  const rej = await page.evaluate(async () => {
    const out = {};
    for (const code of ["EPERM", "EBUSY", "failed"]) {
      const n0 = document.querySelectorAll(".toast.err").length;
      window.__pdfe.S.desktop.scanPages = async () => { const e = new Error(`${code}: no`); e.code = code; throw e; };
      await window.__pdfeScan.scanWithCamera();
      out[code] = document.querySelectorAll(".toast.err").length - n0;
    }
    return out;
  });
  check("rejections: EPERM and EBUSY stay quiet, a failure is said", rej.EPERM === 0 && rej.EBUSY === 0 && rej.failed === 1, rej);
}

// scans are never dropped: a page edit that doesn't finish, or another document opened while the scans are read,
// and they become a document of their own (with a toast that says why) instead of going nowhere
const watchToasts = (page) => page.evaluate(() => { window.__toastsK = []; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.classList?.contains("toast")) window.__toastsK.push(n.textContent); }).observe(document.body, { childList: true, subtree: true }); });
async function busyFallback(page, mode) {
  await openDoc(page, mode, "notes-busy.pdf");
  // the second of two shots: once read, its document must not come out byte for byte like the next step's (the
  // Library knows a document by its bytes)
  await stubOcr(page); await stubCamera(page, 2); await watchToasts(page);
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  // a page edit that stays busy past the wait (shortened here from a minute)
  await page.evaluate(() => { const X = window.__pdfeScan; X.SCAN.waitMs = 400; X.PAGES.busy = true; window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: window.__scanNext.slice(1) })); });
  const made = await page.waitForFunction((d0) => window.__pdfe.S.docs.length === d0 + 1 && /^Scan /.test(window.__pdfe.S.doc?.name || "") && window.__pdfe.S.pages.length === 1, docs0, { timeout: 15000 }).then(() => true, () => false);
  await page.evaluate(() => { const X = window.__pdfeScan; X.PAGES.busy = false; X.SCAN.waitMs = 60000; });
  const toasts = await page.evaluate(() => window.__toastsK);
  check("pages still busy after the wait: the scans become a new document, not nothing", made, await page.evaluate(() => ({ name: window.__pdfe.S.doc?.name, docs: window.__pdfe.S.docs.length })));
  check("…and a toast says they couldn't go into the open document", toasts.some((x) => /Couldn't add the scanned page to the document that was open/.test(x)), toasts);
  // read like any scan: the new document's page carries its OCR layer, and the find bar finds a word of it
  if (made) {
    const ocr = await page.evaluate(() => window.__ocrCalls.length);
    check("…read while the pages were busy, with their OCR layer", ocr === 1 && (await pageText(page, 0)).includes("Receipt total 14,000"), { ocr, text: await pageText(page, 0) });
    await page.evaluate(() => window.__pdfeFindBar.open());
    await page.waitForFunction(() => !document.getElementById("fbar").hidden, null, { timeout: 5000 });
    await page.fill("#fbar-q", "새솔");
    await page.waitForFunction(() => document.getElementById("fbar-count")?.textContent.trim() === "1/1", null, { timeout: 8000 }).catch(() => {});
    const fb = await page.evaluate(() => ({ count: document.getElementById("fbar-count").textContent.trim(), pages: [...document.querySelectorAll(".fbar-mark")].map((n) => +n.closest(".page")?.dataset.i) }));
    check("…and the find bar finds it by its text", fb.count === "1/1" && JSON.stringify(fb.pages) === "[0]", fb);
    await page.evaluate(() => window.__pdfeFindBar.close());
  }
  await openDoc(page, mode, "notes-busy.pdf", 1);
  check("…which is as it was", await page.evaluate(() => window.__pdfe.S.pages.length === 1 && !window.__pdfe.S.history.length));
}
async function switchedWhileReading(page, mode) {
  await openDoc(page, mode, "notes-switch-a.pdf");
  await stubOcr(page); await stubCamera(page, 1); await watchToasts(page);
  // the read waits until the test lets it go
  await page.evaluate(() => {
    const f = window.__pdfe.S.desktop.ocrPage; window.__reading = false;
    const gate = new Promise((r) => { window.__gateOpen = r; });
    window.__pdfe.S.desktop.ocrPage = async (png, w) => { window.__reading = true; await gate; return f(png, w); };
    window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: window.__scanNext }));
  });
  await page.waitForFunction(() => window.__reading === true, null, { timeout: 15000 });
  await openDoc(page, mode, "notes-switch-b.pdf"); // another document comes up while the scan is read
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  await page.evaluate(() => window.__gateOpen());
  const made = await page.waitForFunction((d0) => window.__pdfe.S.docs.length === d0 + 1 && /^Scan /.test(window.__pdfe.S.doc?.name || "") && window.__pdfe.S.pages.length === 1, docs0, { timeout: 15000 }).then(() => true, () => false);
  check("another document opened while the scans were read: they become a new document, not nothing", made, await page.evaluate(() => ({ name: window.__pdfe.S.doc?.name, docs: window.__pdfe.S.docs.length })));
  if (made) check("…read, with their OCR layer", (await pageText(page, 0)).includes("Receipt total 14,000"));
  const toasts = await page.evaluate(() => window.__toastsK);
  check("…and a toast says why", toasts.some((x) => /Couldn't add the scanned page to the document that was open/.test(x)), toasts);
  await openDoc(page, mode, "notes-switch-b.pdf", 1);
  check("…the document opened meanwhile is as it was", await page.evaluate(() => window.__pdfe.S.pages.length === 1));
  await openDoc(page, mode, "notes-switch-a.pdf", 1);
  check("…and so is the one the scan started on", await page.evaluate(() => window.__pdfe.S.pages.length === 1));
}

/* ---------- photos straightened (S4, Electron) ---------- */
const flat = (page) => page.evaluate(() => window.__pdfeScan.flat.state());
const convex = (q) => q.every((p, i) => { const a = q[i], b = q[(i + 1) % 4], c = q[(i + 2) % 4]; return (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) > 0; });
async function handleAt(page, i) {
  return page.evaluate((i) => { const r = document.querySelector(`#dlg-flat .flat-h[data-c="${i}"]`).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }, i);
}
async function straighten(page, mode) {
  await openDoc(page, mode, "notes-flat.pdf");
  await page.evaluate(() => { delete window.__pdfe.S.desktop.scanPages; }); // Electron: no camera flow of its own
  await stubOcr(page); await stubFlat(page);
  await inMode(page, "pages");
  check("scanFind/scanFlatten: 'Straighten photos' in the pages panel", await visible(page, "#mp-pages-flat"));
  check("…and no camera without desktop.scanPages", !(await visible(page, "#mp-pages-scan")));
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/receipt.png", "~/Pictures/second.png"]; });
  await panelBtn(page, "pages", "#mp-pages-flat");
  await page.waitForSelector("#dlg-flat[open] .flat-h", { timeout: 15000 });
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  let s = await flat(page);
  check("the corner sheet opens on the first of two photos, with the corners found", s.i === 0 && s.n === 2 && s.found && s.w === 1200 && s.h === 900 && Math.abs(s.quad[0][0] - 120) < 1 && Math.abs(s.quad[2][1] - 828) < 1, s);
  const title = await page.evaluate(() => document.getElementById("dlg-flat-title").textContent);
  check("the title says which photo", /1 of 2/.test(title), title);
  // the handles sit on the corners
  const on = await page.evaluate(() => {
    const st = window.__pdfeScan.flat.state(), box = document.getElementById("flat-img").getBoundingClientRect();
    return [0, 1, 2, 3].map((i) => { const r = document.querySelector(`#dlg-flat .flat-h[data-c="${i}"]`).getBoundingClientRect();
      return Math.hypot(r.left + r.width / 2 - (box.left + st.quad[i][0] * box.width / st.w), r.top + r.height / 2 - (box.top + st.quad[i][1] * box.height / st.h)); });
  });
  check("the four handles sit on the found corners", on.every((d) => d < 2), on);
  const names = await page.evaluate(() => [...document.querySelectorAll("#dlg-flat .flat-h")].map((h) => h.getAttribute("aria-label")));
  check("each handle is named for its corner", JSON.stringify(names) === JSON.stringify(["Top left corner", "Top right corner", "Bottom right corner", "Bottom left corner"]), names);
  await shot(page, `${mode}-corner-sheet`);
  // drag the top left corner with the mouse: it follows, a loupe shows while dragging
  const k = await page.evaluate(() => document.getElementById("flat-img").getBoundingClientRect().width / window.__pdfeScan.flat.state().w);
  const h0 = await handleAt(page, 0);
  await page.mouse.move(h0.x, h0.y); await page.mouse.down();
  await page.mouse.move(h0.x + 15, h0.y + 10, { steps: 3 }); await page.mouse.move(h0.x + 30, h0.y + 20, { steps: 3 });
  const loupe = await visible(page, "#flat-loupe");
  await page.mouse.up();
  s = await flat(page);
  check("dragging a corner moves it (in photo pixels)", Math.abs(s.quad[0][0] - (120 + 30 / k)) < 2 / k + 1 && Math.abs(s.quad[0][1] - (72 + 20 / k)) < 2 / k + 1, { q: s.quad[0], k });
  check("a loupe shows while dragging, and goes away after", loupe && !(await visible(page, "#flat-loupe")));
  check("the sheet is still open after the drag", await page.evaluate(() => document.getElementById("dlg-flat").open));
  // drag it across the opposite corner: the outline never turns inside out
  const h0b = await handleAt(page, 0), h2 = await handleAt(page, 2);
  await page.mouse.move(h0b.x, h0b.y); await page.mouse.down();
  await page.mouse.move(h2.x + 20, h2.y + 20, { steps: 8 });
  await page.mouse.up();
  s = await flat(page);
  check("a corner can't be dragged past the others: the outline stays convex", convex(s.quad), s.quad);
  // the keyboard: arrows move the focused corner, Shift moves it further
  await page.evaluate(() => window.__pdfeScan.flat.setQuad([[120, 72], [1080, 90], [1056, 828], [144, 810]]));
  await page.focus('#dlg-flat .flat-h[data-c="1"]');
  await page.keyboard.press("ArrowLeft"); await page.keyboard.press("ArrowLeft"); await page.keyboard.press("ArrowLeft");
  s = await flat(page);
  const step = s.step;
  check("arrow keys move the focused corner", Math.abs(s.quad[1][0] - (1080 - 3 * step)) < 0.01 && s.quad[1][1] === 90 && step >= 1, { q: s.quad[1], step });
  await page.keyboard.press("Shift+ArrowDown");
  s = await flat(page);
  check("Shift + an arrow moves it further", s.quad[1][1] > 90 + step * 2, s.quad[1]);
  await page.waitForTimeout(600);
  const said = await page.evaluate(() => document.querySelector("#flat-sr")?.textContent || "");
  check("a screen reader hears where the corner is now, from inside the dialog", /(오른쪽 위 모서리|Top right corner).*\d+%.*\d+%/.test(said), said);
  await page.keyboard.press("Shift+ArrowLeft"); for (let i = 0; i < 80; i++) await page.keyboard.press("Shift+ArrowLeft");
  s = await flat(page);
  check("…and not past the others either", convex(s.quad), s.quad);
  // the look, a quarter turn
  await page.evaluate(() => window.__pdfeScan.flat.setQuad([[120, 72], [1080, 90], [1056, 828], [144, 810]]));
  const look0 = await page.evaluate(() => [...document.querySelectorAll("#flat-look button")].map((b) => [b.dataset.look, b.getAttribute("aria-pressed")]));
  check("corner sheet: four looks when the addon has them", JSON.stringify(look0.map((x) => x[0])) === '["orig","color","gray","bw"]', look0);
  check("the look starts as the original colours", look0[0][1] === "true" && look0.slice(1).every((x) => x[1] === "false") && !(await flat(page)).clean, look0);
  await page.click('#flat-look button[data-look="bw"]');
  s = await flat(page);
  check("'B&W' turns the black and white look on (clean stays true)", s.clean === true && s.look === "bw", s);
  const adj = () => page.evaluate(() => [...document.querySelectorAll("#flat-adjust input[type=range]")].map((i) => ({ hidden: !i.offsetParent, min: i.min, max: i.max, step: i.step })));
  const adjB = await adj();
  check("corner sheet: no sliders for B&W", adjB.length === 2 && adjB.every((a) => a.hidden), adjB);
  check("B&W previews as grayscale(1) contrast(1.9) brightness(1.08)", await page.evaluate(() => document.getElementById("flat-img").style.filter === "grayscale(1) contrast(1.9) brightness(1.08)"));
  await page.evaluate(() => window.__pdfeScan.flat.setLook("gray", 20, -10));
  const adjG = await adj();
  check("the sliders show for the other looks, −50 to 50 in steps of 5", adjG.length === 2 && adjG.every((a) => !a.hidden && a.min === "-50" && a.max === "50" && a.step === "5"), adjG);
  const pv = await page.evaluate(() => ({ f: document.getElementById("flat-img").style.filter, want: window.__pdfeScan.lookFilter("gray", 20, -10) }));
  check("corner sheet: the preview filter matches the look", pv.f === pv.want && /grayscale\(1\)/.test(pv.f) && /brightness\(1\.2\)/.test(pv.f), pv);
  s = await flat(page);
  check("setLook(gray, 20, −10) is in the state", s.look === "gray" && s.bright === 20 && s.contrast === -10 && s.clean === false, s);
  await page.evaluate(() => { const i = document.querySelector("#flat-adjust input[type=range]"); i.value = "30"; i.dispatchEvent(new Event("input", { bubbles: true })); });
  check("a slider moves the brightness", (await flat(page)).bright === 30);
  await page.evaluate(() => window.__pdfeScan.flat.setLook("gray", 20, -10));
  await page.click("#flat-rot");
  s = await flat(page);
  check("rotate: a quarter turn clockwise, the corners turn with the photo", s.rot === 1 && s.w === 900 && s.h === 1200 && Math.abs(s.quad[0][0] - (900 - 810)) < 0.01 && Math.abs(s.quad[0][1] - 144) < 0.01 && convex(s.quad), s);
  // the second photo, and back
  await page.click("#flat-next");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.i === 1 && window.__pdfeScan.flat.state()?.ready, null, { timeout: 10000 });
  s = await flat(page);
  check("next: the second photo with its own corners", s.i === 1 && s.w === 600 && s.h === 800 && s.rot === 0 && /2 of 2/.test(await page.evaluate(() => document.getElementById("dlg-flat-title").textContent)), s);
  check("on the last photo there's no next", await page.evaluate(() => document.getElementById("flat-next").disabled || document.getElementById("flat-next").hidden));
  await page.click("#flat-prev");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.i === 0, null, { timeout: 10000 });
  s = await flat(page);
  check("previous: the first photo as it was left (turned, corners kept)", s.rot === 1 && Math.abs(s.quad[0][0] - 90) < 0.01, s);
  const okLabel = await page.evaluate(() => document.getElementById("flat-ok").textContent.trim());
  check("the button says how many pages it makes", okLabel === "Add 2 pages", okLabel);
  await page.click("#flat-ok");
  await waitPages(page, 3);
  await page.waitForFunction(() => !document.getElementById("dlg-flat").open, null, { timeout: 5000 }).catch(() => {});
  const fc = await page.evaluate(() => window.__flatCalls);
  check("corner sheet: the look and sliders reach the flattening (each photo once, with its corners, maxSide 2400)", fc.length === 2 && fc.every((c) => c.opts.look === "gray" && c.opts.bright === 20 && c.opts.contrast === -10 && c.opts.maxSide === 2400 && c.quad.length === 4 && c.quad.every((p) => p.length === 2)), fc);
  check("the turned photo is sent turned, its corners with it", fc[0].W === 900 && fc[0].H === 1200 && Math.abs(fc[0].quad[0][0] - 90) < 0.01 && fc[1].W === 600 && fc[1].H === 800, fc);
  const r = await page.evaluate(() => ({ ocr: window.__ocrCalls.length, sizes: window.__ocrCalls, open: document.getElementById("dlg-flat").open, name: window.__pdfe.S.doc.name }));
  check("then the pages are made the scan way: read, one a page, on the open document", r.ocr === 2 && r.sizes.every((s) => s.w === 1000 && s.h === 1414) && !r.open && r.name === "notes-flat.pdf", r);
  check("the straightened pages carry their OCR layer", (await pageText(page, 2)).includes("Receipt total 14,000"));
  // the addon refuses a photo (corners too far off): shown again with a word on it; made again, it's left out
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/receipt.png", "~/Pictures/second.png"]; const f = window.__pdfe.S.desktop.scanFlatten;
    window.__pdfe.S.desktop.scanFlatten = async (bytes, quad, o) => { const b = await createImageBitmap(new Blob([bytes])); if (b.width === 600) throw new Error("failed: the corners are not a convex outline"); return f(bytes, quad, o); }; });
  const pages0 = await page.evaluate(() => window.__pdfe.S.pages.length);
  await panelBtn(page, "pages", "#mp-pages-flat");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  await page.click("#flat-ok");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.i === 1 && !window.__pdfeScan.flat.state()?.busy, null, { timeout: 15000 });
  const fh = await page.evaluate(() => ({ hint: document.getElementById("flat-hint").textContent, open: document.getElementById("dlg-flat").open, pages: window.__pdfe.S.pages.length }));
  check("a photo the addon can't flatten: the sheet stays on it and says so, nothing added yet", fh.open && /Couldn't straighten this photo/.test(fh.hint) && fh.pages === pages0, fh);
  await page.click("#flat-ok");
  await waitPages(page, pages0 + 1);
  const ft = await page.evaluate(() => [...document.querySelectorAll(".toast.err")].map((x) => x.textContent).join(" | "));
  check("made again: the others go in, and the one left out is named", /Couldn't straighten second\.png/.test(ft), ft);
  await stubFlat(page);
  // not found: inset corners and a hint; Esc closes and changes nothing
  await openDoc(page, mode, "notes-flat-esc.pdf");
  await stubFlat(page, { found: false });
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/second.png"]; });
  await panelBtn(page, "pages", "#mp-pages-flat");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  s = await flat(page);
  const hint = await page.evaluate(() => document.getElementById("flat-hint").textContent);
  check("paper not found: the corners start inset, and the hint says so", !s.found && s.quad[0][0] > 0 && s.quad[0][1] > 0 && s.quad[2][0] < 600 && s.quad[2][1] < 800 && convex(s.quad) && /Couldn't find the paper/.test(hint), { s, hint });
  check("one photo: no previous or next", await page.evaluate(() => document.getElementById("flat-prev").hidden && document.getElementById("flat-next").hidden));
  await page.keyboard.press("Escape");
  await sleep(400);
  check("Esc closes the sheet and nothing is added", await page.evaluate(() => !document.getElementById("dlg-flat").open && window.__pdfe.S.pages.length === 1 && window.__flatCalls.length === 0));
  // the looks: an older addon, sliders starting at 0, an old 문서 choice
  await stubFlat(page);
  const openSheet = async () => {
    await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/second.png"]; });
    await panelBtn(page, "pages", "#mp-pages-flat");
    await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  };
  const closeSheet = async () => { await page.keyboard.press("Escape"); await sleep(400); };
  await page.evaluate(() => { delete window.__pdfe.S.desktop.scanLooks; window.__pdfe.S.prefs = { ...window.__pdfe.S.prefs, scanLook: "gray" }; });
  await openSheet();
  const old = await page.evaluate(() => ({ looks: [...document.querySelectorAll("#flat-look button")].map((b) => b.dataset.look), adj: [...document.querySelectorAll("#flat-adjust input")].some((i) => !!i.offsetParent), look: window.__pdfeScan.flat.state().look }));
  check("corner sheet: two looks with an older addon", JSON.stringify(old.looks) === '["orig","bw"]' && !old.adj && old.look === "orig", old);
  await closeSheet();
  await page.evaluate(() => { window.__pdfe.S.desktop.scanLooks = true; });
  await openSheet();
  await page.evaluate(() => window.__pdfeScan.flat.setLook("color", 30, 15));
  await closeSheet();
  await openSheet();
  s = await flat(page);
  check("corner sheet: sliders start at 0 each time", s.bright === 0 && s.contrast === 0, s);
  const labels = () => page.evaluate(() => [...document.querySelectorAll("#flat-look button")].map((b) => [b.textContent, b.title]));
  const en = await labels();
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  const ko = await labels();
  await page.evaluate(() => window.__pdfe.setLang("en"));
  check("corner sheet: the look buttons and tips change language with the page", ko[0][0] === "원본" && ko[1][0] === "컬러 문서" && ko[2][0] === "회색조" && ko[3][0] === "흑백" && ko[1][1] === "종이는 하얗게, 색은 그대로 살려요" && en[3][0] === "B&W" && en[2][1] === "No color, sharper text", { en, ko });
  await closeSheet();
  await page.evaluate(() => { const S = window.__pdfe.S; S.prefs = { ...S.prefs, scanClean: true }; delete S.prefs.scanLook; });
  await openSheet();
  s = await flat(page);
  check("corner sheet: an old 문서 choice opens on B&W", s.look === "bw" && s.clean === true, s);
  await page.evaluate(() => window.__pdfeScan.flat.confirm());
  await page.waitForFunction(() => !document.getElementById("dlg-flat").open, null, { timeout: 15000 });
  check("…and confirming writes scanLook only", await page.evaluate(() => window.__pdfe.S.prefs.scanLook === "bw"));
  // from the home: a new document
  await stubFlat(page);
  await goHome(page);
  check("scanFind/scanFlatten: the home card straightens photos into a new document", await visible(page, "#scan-entry-btn"));
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/second.png"]; });
  await page.click("#scan-entry-btn");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  await page.evaluate(() => window.__pdfeScan.flat.confirm());
  await page.waitForFunction((d0) => window.__pdfe.S.view === "editor" && window.__pdfe.S.docs.length === d0 + 1 && window.__pdfe.S.pages.length === 1, docs0, { timeout: 30000 });
  check("…named like a scan, ready to sign", await page.evaluate(() => /^Scan \d{4}-\d{2}-\d{2} \d{2}\.\d{2}\.pdf$/.test(window.__pdfe.S.doc.name) && window.__pdfe.S.mode === "sign"));
}

// the addon and the browser disagree about which way up a photo is (a PNG's eXIf, an EXIF one of them reads and
// the other doesn't): the corners would be set on other pixels than the ones flattened. The sheet then sends the photo
// as the browser shows it (drawn on a canvas: no EXIF) to finding and to flattening alike.
async function orientationGuard(page, mode) {
  await openDoc(page, mode, "notes-orient.pdf");
  await page.evaluate(() => { delete window.__pdfe.S.desktop.scanPages; });
  await stubOcr(page);
  await page.evaluate(() => {
    window.__findCalls = []; window.__flatCalls = [];
    const S = window.__pdfe.S, info = window.__pdfeScan.jpegInfo;
    // an addon that reads no EXIF: a JPEG's stored pixels, whatever its orientation says
    const seen = async (bytes) => { const j = info(bytes); if (j) return { W: j.w, H: j.h, orient: j.orient }; const b = await createImageBitmap(new Blob([bytes])); return { W: b.width, H: b.height, orient: 1 }; };
    S.desktop.scanFind = async (bytes) => { const s = await seen(bytes); window.__findCalls.push(s); const { W, H } = s; return { width: W, height: H, quad: [[0.1 * W, 0.1 * H], [0.9 * W, 0.12 * H], [0.88 * W, 0.9 * H], [0.12 * W, 0.88 * H]] }; };
    S.desktop.scanFlatten = async (bytes, quad) => {
      window.__flatCalls.push({ ...(await seen(bytes)), quad: JSON.parse(JSON.stringify(quad)) });
      const c = document.createElement("canvas"); c.width = 500; c.height = 700; const g = c.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, 500, 700);
      return new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/jpeg", 0.9))).arrayBuffer());
    };
    window.__pdfeScan.sync();
  });
  // a portrait page stored sideways with EXIF orientation 6, as a phone writes it: 800 × 600 stored, 600 × 800 shown
  const shown = await page.evaluate(async () => {
    const c = document.createElement("canvas"); c.width = 800; c.height = 600;
    const g = c.getContext("2d"); g.fillStyle = "#ddd"; g.fillRect(0, 0, 800, 600); g.fillStyle = "#222"; g.fillRect(40, 40, 200, 100);
    const j = new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/jpeg", 0.9))).arrayBuffer());
    const tiff = [0x49, 0x49, 0x2a, 0, 8, 0, 0, 0, 1, 0, 0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0];
    const app1 = [0xff, 0xe1, 0, 2 + 6 + tiff.length, 0x45, 0x78, 0x69, 0x66, 0, 0, ...tiff];
    const bytes = new Uint8Array([...j.subarray(0, 2), ...app1, ...j.subarray(2)]);
    window.__orientBytes = bytes;
    const b = await createImageBitmap(new Blob([bytes]), { imageOrientation: "from-image" });
    return { w: b.width, h: b.height, info: window.__pdfeScan.jpegInfo(bytes) };
  });
  check("fixture: the browser shows the sideways photo upright (600 × 800, EXIF 6)", shown.w === 600 && shown.h === 800 && shown.info?.orient === 6, shown);
  await page.evaluate(() => window.__pdfeScan.flat.open([{ name: "sideways.jpg", bytes: window.__orientBytes }], { newDoc: false }));
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  const s = await flat(page), fc = await page.evaluate(() => window.__findCalls);
  check("the addon reads it the other way up: its corners are found again on the photo as shown (no EXIF)", s.w === 600 && s.h === 800 && s.found && fc.length === 2 && fc[0].orient === 6 && fc[1].orient === 1 && fc[1].W === 600 && fc[1].H === 800, { s, fc });
  check("…and the corners are where that found them", Math.abs(s.quad[1][0] - 0.9 * 600) < 0.5 && Math.abs(s.quad[1][1] - 0.12 * 800) < 0.5, s.quad);
  await page.evaluate(() => window.__pdfeScan.flat.confirm());
  await waitPages(page, 2);
  const fl = await page.evaluate(() => window.__flatCalls);
  check("…and flattening gets the very pixels the corners were set on", fl.length === 1 && fl[0].orient === 1 && fl[0].W === 600 && fl[0].H === 800 && Math.abs(fl[0].quad[1][0] - 540) < 0.5 && Math.abs(fl[0].quad[1][1] - 96) < 0.5, fl);
  // a photo both read the same way keeps its own bytes (found once, no canvas copy)
  await page.evaluate(() => { window.__findCalls = []; window.__flatCalls = []; window.__shimDialogNext = ["~/Pictures/second.png"]; });
  await panelBtn(page, "pages", "#mp-pages-flat");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 15000 });
  await page.evaluate(() => window.__pdfeScan.flat.confirm());
  await waitPages(page, 3);
  const same = await page.evaluate(() => ({ find: window.__findCalls, flat: window.__flatCalls.map((c) => ({ W: c.W, H: c.H })) }));
  check("a photo both read alike: found once, its own pixels flattened", same.find.length === 1 && same.flat.length === 1 && same.flat[0].W === 600 && same.flat[0].H === 800, same);
}

/* ---------- the real addon ---------- */
async function realAddon(page, mode) {
  let addon = null;
  try { addon = require(NATIVE); } catch {}
  if (!addon || typeof addon.findPaper !== "function" || typeof addon.flatten !== "function" || !fs.existsSync(PAPER)) {
    console.log(`skip the real addon: ${!addon ? "no " + NATIVE : !fs.existsSync(PAPER) ? "no " + PAPER : "findPaper/flatten not exported"}`);
    return;
  }
  try { addon.init?.(); } catch {}
  await page.exposeFunction("__realFind", async (b64) => addon.findPaper(Buffer.from(b64, "base64")));
  await page.exposeFunction("__realFlatten", async (b64, quad, clean, maxSide) => Buffer.from(await addon.flatten(Buffer.from(b64, "base64"), quad, clean, maxSide)).toString("base64"));
  await page.exposeFunction("__realRead", async (b64) => addon.readPage(Buffer.from(b64, "base64"), []));
  await page.evaluate(() => {
    const b64 = (u8) => { let s = ""; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000)); return btoa(s); };
    const u8 = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
    const D = window.__pdfe.S.desktop;
    window.__realOut = [];
    D.scanFind = async (bytes) => JSON.parse(await window.__realFind(b64(bytes)));
    D.scanFlatten = async (bytes, quad, o) => {
      const out = u8(await window.__realFlatten(b64(bytes), quad.flat(), o.look === "bw" || o.clean === true, o.maxSide));
      const bmp = await createImageBitmap(new Blob([out], { type: "image/jpeg" })); window.__realOut.push({ w: bmp.width, h: bmp.height }); return out;
    };
    D.ocrPage = async (png, words) => JSON.parse(await window.__realRead(b64(png), words));
    window.__pdfeSend.OCR.off = false;
    window.__pdfeScan.sync();
  });
  await goHome(page);
  const docs0 = await page.evaluate(() => window.__pdfe.S.docs.length);
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/paper-photo.jpg"]; });
  await page.click("#scan-entry-btn");
  await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 60000 });
  const s = await flat(page);
  check("real addon: the paper is found in the photo", s.found && s.quad.length === 4 && convex(s.quad), s);
  await shot(page, `${mode}-real-corner-sheet`);
  await page.evaluate(() => window.__pdfeScan.flat.confirm());
  await page.waitForFunction((d0) => window.__pdfe.S.view === "editor" && window.__pdfe.S.docs.length === d0 + 1 && window.__pdfe.S.pages.length === 1, docs0, { timeout: 120000 });
  const out = await page.evaluate(() => window.__realOut[0]);
  const ratio = out ? out.h / out.w : 0;
  check("real addon: the page comes out flattened, upright and A4-shaped", out && Math.abs(ratio - Math.SQRT2) < 0.08 && out.h > out.w, { out, ratio });
  const text = await pageText(page, 0);
  check("real addon: the real engine reads the flattened page the right way up (the fixture's heading and first line)", /CONTRACT/.test(text) && /계약서/.test(text) && /The parties agree/.test(text), text.slice(0, 200));
  console.log(`     read from the flattened page: ${JSON.stringify(text.slice(0, 160))}`);
  await shot(page, `${mode}-real-page`);
}

/* ---------- Electron: desktop.scanFind / scanFlatten through main and preload (electron ., needs npm run build:page) ---------- */
async function electronBridge() {
  let addon = null; try { addon = require(NATIVE); } catch {}
  if (!fs.existsSync(path.join(DESKTOP, "app", "index.html")) || typeof addon?.findPaper !== "function") {
    console.log(`skip Electron: ${typeof addon?.findPaper !== "function" ? "the addon has no findPaper" : "no desktop/app (npm run build:page)"}`);
    return;
  }
  prefix = "[electron] ";
  const { _electron: electron } = require("playwright");
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-scancam-el-")));
  const env = { ...process.env, PDFE_HOME_OVERRIDE: home, PDFE_TEST_NO_DIALOGS: "1" }; delete env.ELECTRON_RUN_AS_NODE;
  const app = await electron.launch({ executablePath: require("electron"), args: [DESKTOP], env, timeout: 90_000 });
  try {
    const page = await app.firstWindow();
    await page.waitForFunction(() => window.__pdfe && window.__pdfe.S.fs && window.__pdfeScan && document.documentElement.classList.contains("has-flat"), null, { timeout: 30_000 }).catch(() => {});
    const r = await page.evaluate(async () => {
      const d = await window.claude.use("desktop");
      const out = { looks: d.scanLooks, has: typeof d.scanFind === "function" && typeof d.scanFlatten === "function", cls: document.documentElement.classList.contains("has-flat"), cam: typeof d.scanPages };
      // a photo: dark table, a white sheet turned a little, lines of "text" on it
      const c = document.createElement("canvas"); c.width = 1600; c.height = 1200;
      const g = c.getContext("2d"); g.fillStyle = "#3a3430"; g.fillRect(0, 0, 1600, 1200);
      g.translate(800, 600); g.rotate(-0.12); g.fillStyle = "#f4f2ec"; g.fillRect(-380, -520, 760, 1040);
      g.fillStyle = "#222"; for (let y = -440; y < 440; y += 60) g.fillRect(-300, y, 520, 14);
      const jpg = new Uint8Array(await (await new Promise((res) => c.toBlob(res, "image/jpeg", 0.92))).arrayBuffer());
      const err = async (f) => { try { await f(); return "resolved"; } catch (e) { return e.message; } };
      try {
        const f = await d.scanFind(jpg); out.find = f;
        if (f.quad) {
          const flat = await d.scanFlatten(jpg, f.quad, { clean: true, maxSide: 2400 });
          const bmp = await createImageBitmap(new Blob([flat], { type: "image/jpeg" }));
          out.flat = { u8: flat instanceof Uint8Array, jpeg: flat[0] === 0xff && flat[1] === 0xd8, w: bmp.width, h: bmp.height };
        }
      } catch (e) { out.error = e.message; }
      out.notImage = await err(() => d.scanFind(new Uint8Array([1, 2, 3, 4])));
      out.badQuad = await err(() => d.scanFlatten(jpg, [[0, 0], [1, 0]], { clean: false, maxSide: 2400 }));
      out.nanQuad = await err(() => d.scanFlatten(jpg, [[0, 0], [1, 0], [1, NaN], [0, 1]], { clean: false, maxSide: 2400 }));
      out.big = await err(() => d.scanFind(new Uint8Array(64 * 1024 * 1024 + 1)));
      // the largest side the addon takes is 8000: asked for more, main gives it 8000, never a number it refuses
      if (out.find?.quad) for (const m of [8000, 8192, 20000]) out["max" + m] = await err(() => d.scanFlatten(jpg, out.find.quad, { clean: false, maxSide: m }));
      return out;
    });
    check("Electron: desktop.scanFind / scanFlatten are there, and the page offers straightening (no camera flow)", r.has && r.cls && r.cam === "undefined", r);
    const q = r.find?.quad;
    check("Electron: desktop.scanLooks is true with an addon that has flattenLook", r.looks === true, r.looks);
    if (fs.existsSync(PAPER)) {
      const g = await page.evaluate(async (b64) => {
        const d = await window.claude.use("desktop");
        const jpg = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
        const f = await d.scanFind(jpg);
        const out = await d.scanFlatten(jpg, f.quad, { look: "gray", bright: 0, contrast: 0, maxSide: 2400 });
        const bmp = await createImageBitmap(new Blob([out], { type: "image/jpeg" }));
        const c = document.createElement("canvas"); c.width = bmp.width; c.height = bmp.height;
        const x = c.getContext("2d", { willReadFrequently: true }); x.drawImage(bmp, 0, 0);
        let worst = 0, n = 0;
        for (let i = 0; i < 100; i++) { const p = x.getImageData(Math.floor(((i * 37) % 100) / 100 * bmp.width), Math.floor(((i * 61) % 100) / 100 * bmp.height), 1, 1).data; worst = Math.max(worst, Math.abs(p[0] - p[1]), Math.abs(p[1] - p[2])); n++; }
        return { worst, n, w: bmp.width, h: bmp.height };
      }, fs.readFileSync(PAPER).toString("base64"));
      check("Electron: scanFlatten with look gray comes out gray (100 pixels, |r − g| ≤ 2)", g.n === 100 && g.worst <= 2, g);
    }
    check("Electron: scanFind finds the sheet in a photo", r.find?.width === 1600 && r.find?.height === 1200 && Array.isArray(q) && q.length === 4 && convex(q), r.find || r.error);
    check("Electron: scanFlatten gives a JPEG of the sheet, upright, its own shape (760 × 1040)", r.flat?.u8 && r.flat.jpeg && Math.abs(r.flat.h / r.flat.w - 1040 / 760) < 0.06, r.flat || r.error);
    check("Electron: a non-image is refused before the addon", /^EINVAL: .*JPEG or a PNG/.test(r.notImage), r.notImage);
    check("Electron: corners that aren't four finite pairs are refused", /^EINVAL: .*four \[x, y\]/.test(r.badQuad) && /^EINVAL/.test(r.nanQuad), [r.badQuad, r.nanQuad]);
    check("Electron: an image over 64 MB is refused", /^EINVAL: .*too large/.test(r.big), r.big);
    check("Electron: maxSide above the addon's largest (8000) is brought down to it, not refused", r.max8000 === "resolved" && r.max8192 === "resolved" && r.max20000 === "resolved", [r.max8000, r.max8192, r.max20000]);
  } finally { await app.close(); fs.rmSync(home, { recursive: true, force: true }); }
}

/* ---------- screenshots for review ---------- */
async function shots(browser, srv) {
  fs.mkdirSync(SHOTS, { recursive: true });
  for (const dark of [false, true]) for (const [mode, width, height] of [["desktop", 1360, 900], ["android", 390, 844]]) {
    const tag = `${dark ? "dark" : "light"}-${width}`;
    const { ctx, page } = await openApp(browser, srv.port, mode, { width, height, dark, lang: "ko" });
    try {
      await stubCamera(page, 1); await stubFlat(page);
      await page.evaluate((p) => { window.__hasPaper = p; }, fs.existsSync(PAPER));
      // the real corners on the real photo when the addon is built (the stub's are a fixed inset)
      let addon = null; try { addon = require(NATIVE); } catch {}
      if (typeof addon?.findPaper === "function" && fs.existsSync(PAPER)) {
        await page.exposeFunction("__realFind", async (b64) => addon.findPaper(Buffer.from(b64, "base64")));
        await page.evaluate(() => {
          const b64 = (u8) => { let s = ""; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000)); return btoa(s); };
          window.__pdfe.S.desktop.scanFind = async (bytes) => JSON.parse(await window.__realFind(b64(bytes)));
        });
      }
      await goHome(page);
      await page.locator("#scan-entry-btn").scrollIntoViewIfNeeded();
      await page.screenshot({ path: path.join(SHOTS, `web-home-${tag}.png`) });
      await openDoc(page, mode, "notes-shots.pdf");
      await inMode(page, "pages");
      await page.screenshot({ path: path.join(SHOTS, `web-pages-panel-${tag}.png`) });
      if (mode === "android") await page.evaluate(() => window.__pdfe.closeSheet?.(false));
      await page.evaluate(() => document.getElementById("mp-pages-open").click());
      await page.waitForSelector("#dlg-pages[open]"); await sleep(300);
      await page.screenshot({ path: path.join(SHOTS, `web-pages-dialog-${tag}.png`) });
      await page.evaluate(() => document.getElementById("dlg-pages").close());
      await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/" + (window.__hasPaper ? "paper-photo.jpg" : "receipt.png"), "~/Pictures/second.png"]; });
      await page.evaluate(() => window.__pdfeScan.flat.pick({ newDoc: false }));
      await page.waitForFunction(() => window.__pdfeScan.flat.state()?.ready, null, { timeout: 60000 });
      await sleep(400);
      await page.screenshot({ path: path.join(SHOTS, `web-corner-sheet-${tag}.png`) });
      if (mode === "desktop") {
        const h = await handleAt(page, 1);
        await page.mouse.move(h.x, h.y); await page.mouse.down(); await page.mouse.move(h.x - 18, h.y + 12, { steps: 4 });
        await page.screenshot({ path: path.join(SHOTS, `web-corner-sheet-loupe-${tag}.png`) });
        await page.mouse.up();
      }
      await page.evaluate(() => window.__pdfeScan.flat.cancel());
    } finally { await ctx.close(); }
  }
  console.log(`screenshots in ${SHOTS}`);
}

async function runMode(browser, mode) {
  const srv = await startServer();
  const { ctx, page, errors } = await openApp(browser, srv.port, mode);
  try {
    prefix = `[${mode}] `;
    const steps = [["entry points", entryPoints], ["camera", camera], ["cancel", cancel], ["new document", newDoc], ["scans that arrive", events],
      ["pages busy too long", busyFallback], ["another document while reading", switchedWhileReading]];
    if (mode === "desktop") steps.push(["straighten", straighten], ["orientation disagreement", orientationGuard], ["real addon", realAddon]);
    for (const [name, fn] of steps) {
      try { await fn(page, mode); }
      catch (e) {
        await shot(page, `${mode}-failed-${name.replace(/\W+/g, "-")}`).catch(() => {});
        check(`${name}: ran to the end`, false, String(e?.message || e).split("\n").slice(0, 2).join(" | ") + " @ " + (String(e?.stack || "").match(/workflows-scan-camera\.mjs:(\d+)/)?.[1] || "?"));
        await page.evaluate(() => { for (const d of document.querySelectorAll("dialog[open]")) d.close(); window.__pdfe.setLang("en"); }).catch(() => {});
      }
    }
    check("no page errors", !errors.length, errors.slice(0, 3).join(" | "));
  } finally {
    await ctx.close();
    srv.stop();
  }
}

const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
try {
  for (const m of MODES) await runMode(browser, m);
  if (SHOTS) { const srv = await startServer(); try { await shots(browser, srv); } catch (e) { console.log("screenshots failed:", e.message); } finally { srv.stop(); } }
  if (argv.includes("--electron") || !flag("--mode")) await electronBridge().catch((e) => check("Electron: ran to the end", false, String(e?.message || e).split("\n")[0]));
} catch (e) {
  console.error(e); check("ran to the end", false, String(e?.message || e).split("\n")[0]);
} finally { await browser.close(); }
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} scan camera checks passed (${MODES.join(", ")})`);
process.exit(failed.length ? 1 : 0);
