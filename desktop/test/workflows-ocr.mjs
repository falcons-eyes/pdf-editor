// Find and cover on scanned pages (docs/superpowers/specs/2026-11-30-native-ocr-find-design.md), driven through
// web/pdf-editor.html with the dev server's stand-in for the desktop app and a stub desktop.ocrPage that answers
// every page with the same two lines at known pixels. The real engines are checked by test/ocr.mjs, test/smoke.mjs
// and mobile/test/android.mjs; this file checks what the page does with what they return.
//
// Checks:
//   - only pages without a text layer are sent; matches on them carry ocr: true, text-layer matches don't
//   - the boxes are the stub's pixels in page points, padded by max(2, 0.25 × height)
//   - the review names the pages that were read (the spec's words in Korean) and marks each item read from a scan
//   - a huge scan is sent at most 4096 px on its long side
//   - an engine that is unavailable leaves the pages listed as unread; no bridge at all: today's words
//   - reading shows progress and can be stopped; closing the dialog or opening another document drops the results
//   - the check before saving never starts a read: unread scans are "not read yet" until find has read them
//   - the copy for one use reads the photo page and proposes its number
// Desktop mode and Android mode (phone viewport, touch).
//
//   node test/workflows-ocr.mjs                    both modes
//   node test/workflows-ocr.mjs --mode android     one mode
// Needs what test/workflows-before-send.mjs needs. Screenshots go to test/out/workflows-ocr/.
import { spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const OUT = path.join(DESKTOP, "test", "out", "workflows-ocr");
const { chromium } = require("playwright");
const { PDFDocument, StandardFonts, degrees } = require("pdf-lib");

const argv = process.argv.slice(2);
const flag = (n) => { const i = argv.indexOf(n); return i >= 0 ? argv[i + 1] : undefined; };
const MODES = flag("--mode") ? [flag("--mode")] : ["desktop", "android"];

const results = [];
let prefix = "";
const check = (name, ok, detail = "") => {
  results.push({ name: prefix + name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${prefix}${name}${!ok && detail !== "" ? ` — ${typeof detail === "string" ? detail : JSON.stringify(detail)}` : ""}`);
  return !!ok;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// the editor's four modes (서명·도장 / 가리기 / 쪽 / 점검): the switch is #mode-switch on a wide window, #mode-bar on a phone.
// On the phone a mode tap opens the bottom sheet, and a tap on the mode that is already open closes it.
async function inMode(page, mode) {
  const bar = await page.evaluate(() => (getComputedStyle(document.getElementById("mode-bar")).display !== "none" ? "#mode-bar" : "#mode-switch"));
  const keep = await page.evaluate((m) => window.__pdfe.S.mode === m && !!window.__pdfe.SHEET?.side, mode);
  if (!keep) await page.click(`${bar} [data-mode-btn=${mode}]`);
  await page.waitForFunction((m) => window.__pdfe.S.mode === m, mode);
  await sleep(150);
}
// press a button of a mode's panel (on the phone it may sit below the sheet's peek)
async function panelBtn(page, mode, sel) {
  await inMode(page, mode);
  await page.evaluate((s) => document.querySelector(s)?.scrollIntoView({ block: "nearest" }), sel);
  await page.click(sel);
}
// what 완료 offered, by its words key
// (re-pointed: 완료 had a menu of these three; now 완료 itself saves as a file, and the other two are buttons in the
// 서명·도장 panel, beside the saved forms)
async function doneItem(page, key) {
  // 완료 is off once the saved file matches the work: saving again (another copy) is ⌘S, as a person would do it
  if (key === "export.btn") return (await page.$eval("#btn-done", (b) => b.disabled)) ? page.evaluate(() => window.__pdfe.openSaveDialog()) : page.click("#btn-done");
  await panelBtn(page, "sign", key === "form.saveAs" ? "#mp-form-save" : "#mp-many");
}
// open a document from the picker while one is already open: go home first
async function homeOpen(page, android) {
  await page.evaluate(() => window.__pdfe.showHome());
  await sleep(250);
  await page.click(android ? "#bb-open" : "#btn-open");
}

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
const gray = () => png(120, 160, (x, y) => [200 + (x % 30), 200, 190 + (y % 40)]);
// page 1 has text (an email address); pages 2 and 3 are scans (a picture, no text)
async function scanPdf(title = "scan") { // the title keeps two copies apart (the app knows a document by its bytes)
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica), img = await doc.embedPng(gray());
  doc.setTitle(title);
  doc.addPage([595.28, 841.89]).drawText("Email jordan.lee@example.com", { x: 60, y: 770, size: 14, font });
  for (let i = 0; i < 2; i++) doc.addPage([595.28, 841.89]).drawImage(img, { x: 0, y: 0, width: 595.28, height: 841.89 });
  return doc.save();
}
async function hugePdf() {
  const doc = await PDFDocument.create(), img = await doc.embedPng(gray());
  doc.addPage([6000, 8000]).drawImage(img, { x: 0, y: 0, width: 6000, height: 8000 });
  return doc.save();
}
// a scan whose page is turned with /Rotate 90 (portrait in the file, landscape on screen)
async function rotatedPdf() {
  const doc = await PDFDocument.create(), img = await doc.embedPng(gray());
  const p = doc.addPage([595.28, 841.89]); p.drawImage(img, { x: 0, y: 0, width: 595.28, height: 841.89 }); p.setRotation(degrees(90));
  return doc.save();
}
async function plainPdf() {
  const doc = await PDFDocument.create({ updateMetadata: false }), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.addPage([595.28, 841.89]).drawText("Meeting notes, nothing personal in here.", { x: 60, y: 770, size: 14, font });
  return doc.save();
}

/* ---------- the dev server, the browser ---------- */
const portFree = (port) => new Promise((res) => { const s = net.createServer().once("error", () => res(false)).once("listening", () => s.close(() => res(true))).listen(port, "127.0.0.1"); });
async function startServer() {
  let port = null;
  for (let p = 4571; p <= 4580 && !port; p++) if (await portFree(p)) port = p;
  if (!port) throw new Error("no free port in 4571 to 4580");
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-wf-ocr-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for test/workflows-ocr.mjs\n");
  for (const d of ["Documents", "Downloads", "Desktop", "Pictures"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  fs.writeFileSync(path.join(home, "Documents", "scan.pdf"), await scanPdf());
  fs.writeFileSync(path.join(home, "Documents", "scan2.pdf"), await scanPdf("scan2"));
  fs.writeFileSync(path.join(home, "Documents", "huge.pdf"), await hugePdf());
  fs.writeFileSync(path.join(home, "Documents", "rotated.pdf"), await rotatedPdf());
  fs.writeFileSync(path.join(home, "Documents", "plain.pdf"), await plainPdf());
  fs.writeFileSync(path.join(home, "Pictures", "idfront.png"), png(860, 540, (x, y) => [225 - (y % 30), 232, 240 - (x % 25)]));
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
async function openApp(browser, port, mode) {
  const android = mode === "android";
  const ctx = await browser.newContext(android
    ? { viewport: { width: 412, height: 880 }, deviceScaleFactor: 2, hasTouch: true, isMobile: true, locale: "en-US" }
    : { viewport: { width: 1360, height: 900 }, deviceScaleFactor: 1, locale: "en-US" });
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
  await page.waitForFunction(() => window.__pdfe && window.__pdfeSend && window.__pdfe.S.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  await page.evaluate(() => window.__pdfe.setLang("en"));
  return { ctx, page, errors };
}

/* ---------- the stub engine ---------- */
// Every page reads as these two lines: 20 px per char, line 1 at y 100–140, line 2 at y 300–340 (pixels of the PNG
// it was sent). Calls are recorded with the PNG's size; `delay` slows each read; `fail` rejects with that message.
const STUB_TEXT = "주민등록번호 900101-1234567\n휴대폰 010-1234-5678";
async function stub(page, { delay = 0, fail = null, turned = false, failOn = [], text = STUB_TEXT } = {}) {
  await page.evaluate(([text, delay, fail, turned, failOn]) => {
    const calls = (window.__ocrCalls = []);
    window.__pdfeSend.OCR.off = false; // a new engine: "unavailable" from the last one no longer holds
    window.__pdfe.S.desktop.ocrPage = async (png, words) => {
      const bmp = await createImageBitmap(new Blob([png], { type: "image/png" }));
      const warm = bmp.width <= 64 && bmp.height <= 64; // the engine warming up when the dialog opens
      (warm ? (window.__ocrWarm = (window.__ocrWarm || 0) + 1) : calls.push({ w: bmp.width, h: bmp.height, words, t: performance.now() }));
      if (warm) return { engine: "stub", width: bmp.width, height: bmp.height, text: "", boxes: [] };
      if (delay) await new Promise((r) => setTimeout(r, delay));
      if (fail) throw new Error(fail);
      if (failOn.includes(calls.length)) throw new Error("failed: this page could not be read");
      const boxes = []; let line = 0, col = 0;
      for (const c of text) {
        if (c === "\n") { boxes.push(null); line++; col = 0; continue; }
        if (turned) {
          // turned 90° clockwise: char k of line l runs down from y 100 + 20k, its 40 px height across x
          const X1 = 1000 - line * 200, X0 = X1 - 40, y = 100 + col * 20; col++;
          boxes.push([X1, y, X1, y + 20, X0, y + 20, X0, y]);
          continue;
        }
        const x = 100 + col * 20, y = 100 + line * 200; col++;
        boxes.push([x, y, x + 20, y, x + 20, y + 40, x, y + 40]);
      }
      return { engine: "stub", width: bmp.width, height: bmp.height, text, boxes };
    };
  }, [text, delay, fail, turned, failOn]);
}
const calls = (page) => page.evaluate(() => window.__ocrCalls || []);
async function openDoc(page, mode, name, pages) {
  await page.evaluate((n) => { for (const d of document.querySelectorAll("dialog[open]")) d.close(); window.__pdfe.showHome(); window.__shimDialogNext = [`~/Documents/${n}`]; }, name);
  await page.click(mode === "android" ? "#bb-open" : "#btn-open");
  // the editor shown (openPdfBytes ends with showEditor, which closes any menu opened before it)
  await page.waitForFunction(([n, k]) => window.__pdfe.S.doc?.name === n && window.__pdfe.S.pages.length === k && window.__pdfe.S.rec && window.__pdfe.S.view === "editor", [name, pages], { timeout: 20000 });
}
async function openFindDlg(page, mode) {
  await panelBtn(page, "cover", "#mp-find");
  if (mode === "android") await page.evaluate(() => window.__pdfe.closeSheet?.(false));
  await page.waitForSelector("#dlg-find[open]");
}
async function runFind(page, mode) {
  await openFindDlg(page, mode);
  await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 30000 });
}
const findRes = (page) => page.evaluate(() => {
  const R = window.__pdfeSend.FIND.res;
  return R && { matches: R.matches.map((m) => ({ page: m.page, kind: m.kind, ocr: !!m.ocr, box: m.box, boxes: m.boxes })), noText: R.noText, ocrRead: R.ocrRead || [], ocrPending: R.ocrPending || [] };
});
// the save dialog's own close button (on a phone it is a sheet: close() alone leaves the sheet's state behind)
async function closeSave(page) {
  await page.click("#dlg-save .dlg-head [data-close]");
  await page.waitForFunction(() => !document.getElementById("dlg-save").open);
}
const closeFind = (page) => page.evaluate(() => { const d = document.getElementById("dlg-find"); if (d.open) d.close(); });
async function shot(page, name) {
  fs.mkdirSync(OUT, { recursive: true });
  await sleep(300);
  await page.screenshot({ path: path.join(OUT, name + ".png") });
}

/* ---------- the checks ---------- */
async function readsScans(page, mode) {
  await openDoc(page, mode, "scan.pdf", 3);
  await stub(page);
  await runFind(page, mode);
  const c = await calls(page), R = await findRes(page);
  // only_pages_without_text_are_sent_to_ocr
  check("only the two pages without text are read", c.length === 2, c);
  const kinds = R.matches.map((m) => `${m.page}:${m.kind}:${m.ocr ? "ocr" : "text"}`).sort();
  check("matches: the email from the text layer, a registration and a mobile number on each scan", JSON.stringify(kinds) === JSON.stringify(["0:email:text", "1:mobile:ocr", "1:rrn:ocr", "2:mobile:ocr", "2:rrn:ocr"]), kinds);
  check("result names the pages read by OCR; none unread", JSON.stringify(R.ocrRead) === "[1,2]" && !R.noText.length, R);
  // ocr_boxes_are_page_points_with_padding: the registration number is chars 7..21 of line 1 → x 240–520, y 100–140 px
  const s = c[0].w / 595.28, rrn = R.matches.find((m) => m.page === 1 && m.kind === "rrn"), pad = Math.max(2, 0.25 * (40 / s));
  const want = { x: 240 / s - pad, y: 100 / s - pad, w: 280 / s + 2 * pad, h: 40 / s + 2 * pad };
  const near = (a, b) => Math.abs(a - b) < 0.6;
  check("the box is the stub's pixels in page points, padded by max(2, 0.25 × height)", rrn && rrn.boxes.length === 1 && ["x", "y", "w", "h"].every((k) => near(rrn.boxes[0][k], want[k])), { got: rrn?.boxes, want, scale: s });
  check("the scan is rendered at 300 dpi", Math.abs(s - 300 / 72) < 0.01, s);
  // the_review_names_read_pages_and_marks_items
  const body = await page.locator("#find-body").innerText();
  check("the review says pages 2 and 3 were read from the scan", /Pages 2 and 3 are scans, so their text was read to find these/.test(body), body.slice(0, 300));
  check("each item read from a scan is marked", (await page.locator("#find-body .find-ocr").count()) === 4 && /Read from the scan/.test(body));
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  const ko = await page.locator("#find-body").innerText();
  check("in Korean, the spec's words", ko.includes("2, 3쪽은 스캔이라 글자를 읽어서 찾았습니다. 잘못 읽었을 수 있으니 눈으로 한 번 확인하세요."), ko.slice(0, 300));
  await page.evaluate(() => window.__pdfe.setLang("en"));
  await shot(page, `${mode}-review`);
  // the read pages are remembered: a second find sends nothing
  await page.click("#find-foot .btn.outline");
  await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 30000 });
  check("a second find uses what was read: no new reads", (await calls(page)).length === 2);
  // apply them: the covers land on the scans
  await page.click("#find-apply");
  const covers = await page.evaluate(() => window.__pdfe.S.overlays.filter((o) => o.cover).map((o) => `${o.page}:${o.found}`).sort());
  check("applied: five cover boxes, four on the scans", covers.length === 5 && covers.filter((x) => !x.startsWith("0:")).length === 4, covers);
}

async function huge(page, mode) {
  await openDoc(page, mode, "huge.pdf", 1);
  await stub(page);
  await runFind(page, mode);
  const c = await calls(page);
  check("a huge scan is rendered at most 4096 px on its long side", c.length === 1 && Math.max(c[0].w, c[0].h) <= 4096 && Math.max(c[0].w, c[0].h) >= 4000, c);
  const R = await findRes(page);
  check("and its boxes still land inside the page", R.matches.length === 2 && R.matches.every((m) => m.box.x >= 0 && m.box.y >= 0 && m.box.x + m.box.w <= 6000 && m.box.y + m.box.h <= 8000), R.matches.map((m) => m.box));
  await closeFind(page);
}

async function unavailable(page, mode) {
  await openDoc(page, mode, "scan2.pdf", 3);
  await stub(page, { fail: "unavailable: Vision has no Korean on this system" });
  await runFind(page, mode);
  const R = await findRes(page), body = await page.locator("#find-body").innerText();
  check("an unavailable engine: the scans are listed as unread", JSON.stringify(R.noText) === "[1,2]" && !R.ocrRead.length, R);
  check("and the dialog says so in today's words", /Pages 2 and 3 have no text/.test(body), body.slice(0, 300));
  await closeFind(page);
  // no bridge at all: nothing is called, today's words
  await page.evaluate(() => { delete window.__pdfe.S.desktop.ocrPage; window.__ocrCalls = []; });
  await openDoc(page, mode, "scan.pdf", 3);
  await openFindDlg(page, mode);
  check("no bridge: the dialog says scans can't be searched", /Numbers inside photos or scans can't be found/.test(await page.locator("#find-body .find-scope").innerText()));
  await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 30000 });
  const R2 = await findRes(page);
  check("no bridge: the scans are pages without text, as before", JSON.stringify(R2.noText) === "[1,2]" && R2.matches.length === 1, R2);
  await closeFind(page);
}

async function stopAndClose(page, mode) {
  await openDoc(page, mode, "scan2.pdf", 3);
  await stub(page, { delay: 700 });
  await openFindDlg(page, mode);
  check("with a bridge: the dialog says scans are read", /scanned pages without text are read/.test(await page.locator("#find-body .find-scope").innerText()));
  await page.click("#find-go");
  await page.waitForFunction(() => (window.__ocrCalls || []).length === 1);
  const busy = await page.locator("#find-body").innerText();
  check("reading shows its progress", /Reading scanned pages \(1 of 2\)/.test(busy), busy);
  check("and a way to stop", await page.locator("#find-stop").isVisible());
  await shot(page, `${mode}-reading`);
  await page.click("#find-stop");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "setup", null, { timeout: 5000 });
  await sleep(900);
  check("stopping goes back to the choices and says so", /Stopped\. Pages already read are remembered\./.test(await page.locator("#find-body").innerText()) && (await calls(page)).length === 1);
  // closing_mid_read_drops_the_results: close while reading, open another document
  await page.click("#find-go");
  await page.waitForFunction(() => (window.__ocrCalls || []).length === 2);
  await closeFind(page);
  await openDoc(page, mode, "plain.pdf", 1);
  await sleep(1800);
  const st = await page.evaluate(() => ({ step: window.__pdfeSend.FIND.step, res: !!window.__pdfeSend.FIND.res, marks: document.querySelectorAll(".find-mark").length, open: document.getElementById("dlg-find").open }));
  check("closing mid-read and opening another document: no results, no proposed boxes", !st.res && st.step !== "review" && !st.marks && !st.open, st);
  check("and no further pages were read", (await calls(page)).length === 2, await calls(page));
}

async function presend(page, mode) {
  await openDoc(page, mode, "scan.pdf", 3);
  await stub(page);
  await doneItem(page, "export.btn");
  await page.waitForSelector("#dlg-save[open]");
  await page.waitForFunction(() => window.__pdfeSend.PRE.raw && window.__pdfeSend.preItems() && !document.querySelector("#save-check .pre-sum .spinner"), null, { timeout: 30000 });
  let keys = await page.evaluate(() => window.__pdfeSend.preItems().map((x) => x.key));
  check("the check before saving never reads: unread scans are 'not read yet'", keys.includes("pending") && !keys.includes("notext") && !keys.includes("ocr") && !(await calls(page)).length, keys);
  await closeSave(page);
  await runFind(page, mode);
  await closeFind(page);
  await doneItem(page, "export.btn");
  await page.waitForSelector("#dlg-save[open]");
  await page.waitForFunction(() => window.__pdfeSend.PRE.raw && window.__pdfeSend.preItems() && !window.__pdfeSend.preItems().some((x) => x.key === "pending"), null, { timeout: 30000 }).catch(() => {});
  keys = await page.evaluate(() => window.__pdfeSend.preItems().map((x) => x.key));
  check("after find has read them: the check names the pages read from the scan", keys.includes("ocr") && !keys.includes("pending") && (await calls(page)).length === 2, keys);
  await closeSave(page);
}

async function kit(page, mode) {
  await page.evaluate(() => window.__pdfe.showHome());
  await stub(page);
  await page.locator("#kit-entry-btn").scrollIntoViewIfNeeded();
  await page.click("#kit-entry-btn");
  await page.waitForSelector("#dlg-kit[open] .kit-kind");
  await page.click('.kit-kind[data-kind="id"]');
  await page.waitForSelector("#kit-to");
  await page.fill("#kit-to", "Northwind Bank");
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/idfront.png"]; });
  await page.click("#kit-photos");
  await page.waitForFunction(() => window.__pdfeSend.kitActive() && window.__pdfeSend.FIND.step === "review", null, { timeout: 30000 });
  const R = await findRes(page);
  check("the copy for one use reads the photo page and proposes its registration number", (await calls(page)).length === 1 && R.matches.some((m) => m.kind === "rrn" && m.ocr), R?.matches);
  await closeFind(page);
}


async function sideways(page, mode) {
  await openDoc(page, mode, "scan.pdf", 3);
  await stub(page, { turned: true });
  await runFind(page, mode);
  const c = await calls(page), R = await findRes(page), s = c[0].w / 595.28;
  const rrn = R.matches.find((m) => m.page === 1 && m.kind === "rrn"), pad = Math.max(2, 0.25 * (40 / s));
  // the registration number: chars 7..21, x 960–1000 px, y 240–520 px
  const want = { x: 960 / s - pad, y: 240 / s - pad, w: 40 / s + 2 * pad, h: 280 / s + 2 * pad };
  const near = (a, b) => Math.abs(a - b) < 0.6;
  check("a sideways read: one box per number, padded by the glyph height", rrn && rrn.boxes.length === 1 && ["x", "y", "w", "h"].every((k) => near(rrn.boxes[0][k], want[k])), { got: rrn?.boxes, want });
  await closeFind(page);
}

async function openWhileReading(page, mode) {
  await openDoc(page, mode, "scan2.pdf", 3);
  await stub(page, { delay: 900 });
  await openFindDlg(page, mode);
  await page.click("#find-go");
  await page.waitForFunction(() => (window.__ocrCalls || []).length === 1);
  // a PDF arrives from outside (a double-click in Finder, an Android VIEW intent) while the dialog reads
  await page.evaluate(() => window.__shimOpenFile("~/Documents/plain.pdf")); // the Android stand-in makes its own document path
  await page.waitForFunction(() => window.__pdfe.S.doc?.name === "plain.pdf", null, { timeout: 20000 }).catch(() => {});
  await sleep(2000);
  const st = await page.evaluate(() => ({ doc: window.__pdfe.S.doc?.name, step: window.__pdfeSend.FIND.step, res: !!window.__pdfeSend.FIND.res, open: document.getElementById("dlg-find").open, marks: document.querySelectorAll(".find-mark").length }));
  check("a document opened while reading: the reading stops, the dialog closes, nothing lands", st.doc === "plain.pdf" && !st.open && !st.res && st.step !== "busy" && !st.marks, st);
  check("and no further pages are read", (await calls(page)).length === 1, await calls(page));
}

async function kitRace(page, mode) {
  await page.evaluate(() => window.__pdfe.showHome());
  await stub(page, { delay: 1500 });
  await page.locator("#kit-entry-btn").scrollIntoViewIfNeeded();
  await page.click("#kit-entry-btn");
  await page.waitForSelector("#dlg-kit[open] .kit-kind");
  await page.click('.kit-kind[data-kind="id"]');
  await page.waitForSelector("#kit-to");
  await page.fill("#kit-to", "Northwind Bank");
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/idfront.png"]; });
  await page.click("#kit-photos");
  await page.waitForFunction(() => (window.__ocrCalls || []).length === 1, null, { timeout: 20000 });
  const toast = await page.evaluate(() => [...document.querySelectorAll(".toast span")].map((s) => s.textContent).join(" | "));
  check("the copy for one use shows its reading", /Reading scanned pages \(1 of 1\)/.test(toast), toast);
  await openDoc(page, mode, "plain.pdf", 1);
  await sleep(2200);
  const st = await page.evaluate(() => ({ doc: window.__pdfe.S.doc?.name, res: !!window.__pdfeSend.FIND.res, open: document.getElementById("dlg-find").open, marks: document.querySelectorAll(".find-mark").length }));
  check("another document opened while the copy reads: nothing lands on it", st.doc === "plain.pdf" && !st.res && !st.open && !st.marks, st);
}


async function followups(page, mode) {
  // a page whose read failed stays unreadable: the save check calls it that, not "not read yet"
  await openDoc(page, mode, "scan2.pdf", 3); // no covers on it yet
  await stub(page, { failOn: [1] });
  await runFind(page, mode);
  let R = await findRes(page);
  check("a failed read: that page is unread, the other is read", JSON.stringify(R.noText) === "[1]" && JSON.stringify(R.ocrRead) === "[2]", R);
  // cover them all, then remove one box: that number is open again (not left out on purpose), so the check flags it
  await page.evaluate(() => {
    window.__pdfeSend.applyFind();
    const P = window.__pdfe, i = P.S.overlays.findIndex((o) => o.cover && o.page === 2);
    P.act(() => { P.S.overlays.splice(i, 1); });
  });
  await doneItem(page, "export.btn");
  await page.waitForSelector("#dlg-save[open]");
  await page.waitForFunction(() => window.__pdfeSend.PRE.raw && window.__pdfeSend.preItems() && !document.querySelector("#save-check .pre-sum .spinner"), null, { timeout: 30000 });
  let keys = await page.evaluate(() => window.__pdfeSend.preItems().map((x) => x.key));
  check("the save check calls the failed page unreadable, not 'not read yet'", keys.includes("notext") && !keys.includes("pending") && keys.includes("ocr"), keys);
  // the pii fix opens the review with the "read from the scan" note
  await page.evaluate(() => window.__pdfeSend.preItems().find((x) => x.key === "pii").fix.fn());
  await page.waitForSelector("#dlg-find[open]");
  check("the save check's fix keeps the 'may be misread' note", /Page 3 is a scan, so its text was read/.test(await page.locator("#find-body").innerText()));
  await closeFind(page);
  // Stop, then Find at once: the page being read is not read again
  await openDoc(page, mode, "scan.pdf", 3);
  await stub(page, { delay: 800 });
  await openFindDlg(page, mode);
  await page.click("#find-go");
  await page.waitForFunction(() => (window.__ocrCalls || []).length === 1);
  await page.click("#find-stop");
  await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 30000 });
  check("stop then find at once: each page is read once", (await calls(page)).length === 2, await calls(page));
  await closeFind(page);
  // a page turned with /Rotate: drawn as seen (landscape), boxes inside the turned page
  await openDoc(page, mode, "rotated.pdf", 1);
  await stub(page);
  await runFind(page, mode);
  const c = await calls(page); R = await findRes(page);
  const pw = await page.evaluate(() => [window.__pdfe.S.pages[0].w, window.__pdfe.S.pages[0].h]);
  check("a /Rotate 90 page is drawn as it is seen (landscape)", c.length === 1 && c[0].w > c[0].h && pw[0] > pw[1], { c, pw });
  check("and its boxes stay inside the turned page", R.matches.length === 2 && R.matches.every((m) => m.box.x + m.box.w <= pw[0] + 0.01 && m.box.y + m.box.h <= pw[1] + 0.01), R.matches.map((m) => m.box));
  await closeFind(page);
  // the engine warms up when the dialog opens on a document with scans (not on one without)
  await openDoc(page, mode, "plain.pdf", 1);
  await page.evaluate(() => { window.__ocrWarm = 0; window.__pdfeSend.OCR.warm = false; });
  await openFindDlg(page, mode); await sleep(400); await closeFind(page);
  const coldPlain = await page.evaluate(() => window.__ocrWarm || 0);
  await openDoc(page, mode, "scan.pdf", 3);
  await openFindDlg(page, mode); await sleep(600); await closeFind(page);
  check("opening find on a scan warms the engine once; a document without scans doesn't", coldPlain === 0 && (await page.evaluate(() => window.__ocrWarm)) === 1, { coldPlain });
}

async function kitNothing(page, mode) {
  await page.evaluate(() => window.__pdfe.showHome());
  await stub(page, { text: "안녕하세요\n감사합니다" });
  await page.locator("#kit-entry-btn").scrollIntoViewIfNeeded();
  await page.click("#kit-entry-btn");
  await page.waitForSelector("#dlg-kit[open] .kit-kind");
  await page.click('.kit-kind[data-kind="other"]'); // no rough box: the toast is about the read
  await page.waitForSelector("#kit-to");
  await page.fill("#kit-to", "Northwind Bank");
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/idfront.png"]; });
  await page.click("#kit-photos");
  await page.waitForFunction(() => window.__pdfeSend.kitActive() && (window.__ocrCalls || []).length === 1, null, { timeout: 30000 });
  await sleep(600);
  const toast = await page.evaluate(() => [...document.querySelectorAll(".toast span")].map((s) => s.textContent).join(" | "));
  check("the copy, nothing found on a photo it read: the toast says it was read and may be misread", /read/.test(toast) && /misread/.test(toast), toast);
}

async function runMode(browser, mode) {
  const srv = await startServer();
  const { ctx, page, errors } = await openApp(browser, srv.port, mode);
  try {
    prefix = `[${mode}] `;
    for (const [name, fn] of [["reads scans", readsScans], ["huge", huge], ["unavailable", unavailable], ["stop and close", stopAndClose], ["presend", presend], ["sideways", sideways], ["open while reading", openWhileReading], ["followups", followups], ["kit", kit], ["kit race", kitRace], ["kit nothing", kitNothing]]) {
      try { await fn(page, mode); }
      catch (e) {
        await shot(page, `${mode}-failed-${name.replace(/\W+/g, "-")}`).catch(() => {});
        const dlgs = await page.evaluate(() => [...document.querySelectorAll("dialog[open]")].map((d) => d.id).join(",")).catch(() => "?");
        check(`${name}: ran to the end`, false, `[open: ${dlgs}] ` + String(e?.message || e).split("\n").slice(0, 2).join(" | ") + " @ " + (String(e?.stack || "").match(/workflows-ocr\.mjs:(\d+)/)?.[1] || "?"));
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
} catch (e) {
  console.error(e); check("ran to the end", false, String(e?.message || e).split("\n")[0]);
} finally { await browser.close(); }
const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} OCR find checks passed (${MODES.join(", ")})`);
process.exit(failed.length ? 1 : 0);
