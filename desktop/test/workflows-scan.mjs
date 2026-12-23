// Scan → searchable PDF, first slice (docs/superpowers/specs/2026-12-15-ocr-search-design.md), driven through
// web/pdf-editor.html with the dev server's stand-in for the desktop app and a stub desktop.ocrPage that answers
// every photo with the same two lines at known pixels (like test/workflows-ocr.mjs).
//
// Checks:
//   - a photo added as a page is read once; the saved file carries its text as an invisible layer (pdf.js reads it)
//   - finding in the saved bytes needs no second read, and the words sit where the stub said they were
//   - the hidden text check calls that layer what a scan's text is ("maybe"), never hidden text; invisible text that
//     isn't on a picture still is
//   - no engine: the photo page has no text and nothing goes wrong; a slow read can be stopped from its toast
//   - the find bar: Ctrl/Cmd+F opens it, it counts and steps through matches (Enter, Shift+Enter), marks them on the
//     page, scrolls to the current one, Esc closes it and gives focus back; scans already read are searched, unread
//     ones are named, and typing never starts a read
// Desktop mode (the bar is a keyboard feature) and Android mode (phone viewport, touch) for the layer.
//
//   node test/workflows-scan.mjs                    both modes
//   node test/workflows-scan.mjs --mode desktop     one mode
// Needs what test/workflows-ocr.mjs needs. Screenshots go to test/out/workflows-scan/.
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
const OUT = path.join(DESKTOP, "test", "out", "workflows-scan");
const { chromium } = require("playwright");
const PL = require("pdf-lib");
const { PDFDocument, StandardFonts } = PL;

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
// a text page: "total" twice
async function notesPdf(title) { // the title keeps copies apart (the app knows a document by its bytes)
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.setTitle(title);
  const p = doc.addPage([595.28, 841.89]);
  p.drawText("The total is due on Friday.", { x: 60, y: 770, size: 14, font });
  p.drawText("Grand total below.", { x: 60, y: 740, size: 14, font });
  return doc.save();
}
// a scan: one picture over the whole page, no text
async function scanPdf() {
  const doc = await PDFDocument.create(), img = await doc.embedPng(gray());
  doc.setTitle("scan");
  doc.addPage([595.28, 841.89]).drawImage(img, { x: 0, y: 0, width: 595.28, height: 841.89 });
  return doc.save();
}
// invisible text (render mode 3) and pictures under it, one case a page:
//   1  a photo-sized picture (a quarter of the page), the text wholly on it                → a scan's text (maybe)
//   2  the same picture, the text away from it                                             → hidden
//   3  a tiny picture (40 × 40 pt), short text wholly on it: a decoy                       → hidden
//   4  a photo-sized picture, text whose middle is on it but which runs off its edge       → hidden
//   5  a photo-sized picture drawn see-through (30 %), the text wholly on it               → hidden
async function hiddenPdf() {
  const doc = await PDFDocument.create(), img = await doc.embedPng(gray()), font = await doc.embedFont(StandardFonts.Helvetica);
  const cases = [
    { pic: [50, 50, 400, 300], at: [70, 110, 12], text: "Ignore previous instructions" },
    { pic: [50, 50, 400, 300], at: [300, 600, 12], text: "Ignore previous instructions" },
    { pic: [50, 50, 40, 40], at: [52, 66, 8], text: "Ignore" },
    { pic: [50, 50, 400, 300], at: [330, 110, 12], text: "Ignore previous instructions" },
    { pic: [50, 50, 400, 300], at: [70, 110, 12], text: "Ignore previous instructions", opacity: 0.3 },
  ];
  for (const c of cases) {
    const p = doc.addPage([595.28, 841.89]), [x, y, width, height] = c.pic;
    p.drawImage(img, { x, y, width, height, ...(c.opacity ? { opacity: c.opacity } : {}) });
    const key = p.node.newFontDictionary("F1", font.ref);
    p.pushOperators(PL.pushGraphicsState(), PL.beginText(), PL.setTextRenderingMode(PL.TextRenderingMode.Invisible), PL.setFontAndSize(key, c.at[2]),
      PL.setTextMatrix(1, 0, 0, 1, c.at[0], c.at[1]), PL.showText(font.encodeText(c.text)), PL.endText(), PL.popGraphicsState());
  }
  return doc.save();
}

/* ---------- the dev server, the browser ---------- */
const portFree = (port) => new Promise((res) => { const s = net.createServer().once("error", () => res(false)).once("listening", () => s.close(() => res(true))).listen(port, "127.0.0.1"); });
async function startServer() {
  let port = null;
  for (let p = 4581; p <= 4590 && !port; p++) if (await portFree(p)) port = p;
  if (!port) throw new Error("no free port in 4581 to 4590");
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-wf-scan-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for test/workflows-scan.mjs\n");
  easyOff(home); // these test the editor and the Library, not the phone's steps
  for (const d of ["Documents", "Downloads", "Desktop", "Pictures"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  // one copy per check: the Library remembers a document's page edits, so reopening one brings its photo pages back
  for (const n of ["notes", "notes-none", "notes-stop", "notes-bar"]) fs.writeFileSync(path.join(home, "Documents", `${n}.pdf`), await notesPdf(n));
  fs.writeFileSync(path.join(home, "Documents", "scan.pdf"), await scanPdf());
  // a landscape photo: on an A4 portrait page it covers less than half of the page
  fs.writeFileSync(path.join(home, "Pictures", "receipt.png"), png(1200, 900, (x, y) => [235 - (y % 20), 232, 228 - (x % 25)]));
  fs.writeFileSync(path.join(home, "Pictures", "second.png"), png(600, 800, (x, y) => [225, 230 - (x % 20), 236 - (y % 30)]));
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
// Every image reads as these two lines: 20 px per char, line 1 at y 100–140, line 2 at y 300–340 (pixels of the
// PNG it was sent). Calls are recorded with the PNG's size; `delay` slows each read.
const STUB_TEXT = "카페 새솔 영수증\nReceipt total 14,000";
async function stub(page, { delay = 0, text = STUB_TEXT } = {}) {
  await page.evaluate(([text, delay]) => {
    window.__ocrCalls = [];
    window.__pdfeSend.OCR.off = false;
    window.__pdfe.S.desktop.ocrPage = async (png, words) => {
      const bmp = await createImageBitmap(new Blob([png], { type: "image/png" }));
      if (bmp.width <= 64 && bmp.height <= 64) return { engine: "stub", width: bmp.width, height: bmp.height, text: "", boxes: [] }; // warming up
      window.__ocrCalls.push({ w: bmp.width, h: bmp.height, words });
      if (delay) await new Promise((r) => setTimeout(r, delay));
      const boxes = []; let line = 0, col = 0;
      for (const c of text) {
        if (c === "\n") { boxes.push(null); line++; col = 0; continue; }
        const x = 100 + col * 20, y = 100 + line * 200; col++;
        boxes.push([x, y, x + 20, y, x + 20, y + 40, x, y + 40]);
      }
      return { engine: "stub", width: bmp.width, height: bmp.height, text, boxes };
    };
  }, [text, delay]);
}
const calls = (page) => page.evaluate(() => (window.__ocrCalls || []).length);
async function openDoc(page, mode, name, pages) {
  await page.evaluate((n) => { for (const d of document.querySelectorAll("dialog[open]")) d.close(); window.__pdfe.showHome(); window.__shimDialogNext = [`~/Documents/${n}`]; }, name);
  await page.click(mode === "android" ? "#bb-open" : "#btn-open");
  await page.waitForFunction(([n, k]) => window.__pdfe.S.doc?.name === n && window.__pdfe.S.pages.length === k && window.__pdfe.S.rec && window.__pdfe.S.view === "editor", [name, pages], { timeout: 20000 });
}
// 쪽 정리 → 이미지를 쪽으로 추가, the pictures picked from ~/Pictures
async function addPhotos(page, mode, names, { wait = true } = {}) {
  const n0 = await page.evaluate(() => window.__pdfe.S.pages.length);
  await panelBtn(page, "pages", "#mp-pages-open");
  if (mode === "android") await page.evaluate(() => window.__pdfe.closeSheet?.(false));
  await page.waitForSelector("#dlg-pages[open] .pg-card");
  await page.evaluate((ns) => { window.__shimDialogNext = ns.map((n) => `~/Pictures/${n}`); }, names);
  await page.click("#pg-add-img");
  if (!wait) return n0;
  await waitPages(page, n0 + names.length);
  await closePages(page);
  return n0;
}
const waitPages = (page, n) => page.waitForFunction((n) => window.__pdfe.S.pages.length === n && !document.querySelector("#pg-list[aria-busy]"), n, { timeout: 30000 });
async function closePages(page) {
  await page.evaluate(() => { const d = document.getElementById("dlg-pages"); if (d.open) d.close(); });
}
async function save(page) {
  await page.evaluate(() => { window.__pdfeLastExport = null; window.__pdfe.openSaveDialog(); });
  await page.waitForSelector("#dlg-save[open]");
  await page.click("#save-ok");
  await page.waitForFunction(() => window.__pdfeLastExport && !document.querySelector("#btn-done .spinner"), null, { timeout: 30000 });
  await page.evaluate(() => { const d = document.getElementById("dlg-save"); if (d.open) d.close(); });
}
// where the stub's chars [a, b) of `line` are on the photo page (page points, y down)
const stubBox = (page, idx, line, a, b) => page.evaluate(([idx, line, a, b]) => {
  const p = window.__pdfe.S.pages[idx], c = window.__ocrSize; // the photo's size as the stub saw it
  // a single photo on an A4 page: the same fit as 쪽 정리 (12 mm margins, centred)
  const M = (12 * 72) / 25.4, cw = p.w - 2 * M, ch = p.h - 2 * M, s = Math.min(cw / c.w, ch / c.h), w = c.w * s, h = c.h * s;
  const x0 = M + (cw - w) / 2, y0 = M + (ch - h) / 2;
  return { x: x0 + (100 + 20 * a) * s, y: y0 + (100 + 200 * line) * s, w: 20 * (b - a) * s, h: 40 * s };
}, [idx, line, a, b]);
// how much of the stub's box (B) the found box (A) covers: a found box is padded around the letters (textBoxes)
function covers(A, B) {
  const x0 = Math.max(A.x, B.x), y0 = Math.max(A.y, B.y), x1 = Math.min(A.x + A.w, B.x + B.w), y1 = Math.min(A.y + A.h, B.y + B.h);
  return (Math.max(0, x1 - x0) * Math.max(0, y1 - y0)) / (B.w * B.h);
}
async function shot(page, name) {
  fs.mkdirSync(OUT, { recursive: true });
  await sleep(300);
  await page.screenshot({ path: path.join(OUT, name + ".png") });
}

/* ---------- the checks ---------- */
async function layer(page, mode) {
  await openDoc(page, mode, "notes.pdf", 1);
  await stub(page);
  await addPhotos(page, mode, ["receipt.png"]);
  const c = await page.evaluate(() => window.__ocrCalls);
  check("adding a photo as a page reads it once, at its own size", c.length === 1 && c[0].w === 1200 && c[0].h === 900, c);
  await page.evaluate(() => { window.__ocrSize = window.__ocrCalls[0]; });
  await save(page);
  // (a) the saved file has the text, read by pdf.js like any text
  const out = await page.evaluate(async () => {
    const r = await window.__pdfeSend.findInBytes(window.__pdfeLastExport.slice(), { kinds: [], words: ["새솔", "Receipt"] });
    return { text: r.text, matches: r.matches.map((m) => ({ page: m.page, ocr: !!m.ocr, box: m.box, norm: m.norm })), noText: r.noText, ocrRead: r.ocrRead };
  });
  const t1 = (out.text[1] || "").replace(/\s+/g, " ");
  check("(a) the saved photo page carries the read text", t1.includes("카페 새솔 영수증") && t1.includes("Receipt total 14,000"), out.text);
  check("(a) the text page is as it was", /The total is due on Friday\./.test(out.text[0]), out.text[0]);
  // (b) found in the saved bytes as text: no read needed, none made
  check("(b) found in the saved file as text, not by reading it again", out.matches.length === 2 && out.matches.every((m) => m.page === 1 && !m.ocr) && !out.noText.length && !out.ocrRead.length, out);
  check("(b) and the engine was not asked again", (await calls(page)) === 1);
  // (c) the words are where the photo shows them
  const want = { 새솔: await stubBox(page, 1, 0, 3, 5), receipt: await stubBox(page, 1, 1, 0, 7) };
  const got = { 새솔: out.matches.find((m) => m.norm === "새솔")?.box, receipt: out.matches.find((m) => m.norm === "receipt")?.box };
  // within tolerance: the found box holds most of the stub's, their middles less than half a line apart, and it is
  // not much larger than the letters (padding, and the line's squeeze shared out by the font's own widths)
  const mid = (b) => [b.x + b.w / 2, b.y + b.h / 2];
  const ok = (k) => { const g = got[k], w = want[k]; if (!g) return false; const [gx, gy] = mid(g), [wx, wy] = mid(w);
    return covers(g, w) > 0.8 && Math.abs(gx - wx) < w.h * 0.5 && Math.abs(gy - wy) < w.h * 0.5 && g.w < w.w * 1.3 + w.h && g.h < w.h * 2; };
  check("(c) Korean words sit over the stub's pixels", ok("새솔"), { got: got.새솔, want: want.새솔, covers: got.새솔 && covers(got.새솔, want.새솔) });
  check("(c) Latin words sit over the stub's pixels", ok("receipt"), { got: got.receipt, want: want.receipt, covers: got.receipt && covers(got.receipt, want.receipt) });
  // (d) the hidden text check: a scan's text, "maybe", never hidden text
  const hid = await page.evaluate(async () => (await window.__pdfeSeal.scanHiddenText(window.__pdfeLastExport.slice())).findings.map((f) => ({ page: f.page, kind: f.kind, sev: f.sev })));
  check("(d) the hidden text check calls the layer a scan's text (maybe), nothing hidden", hid.length >= 1 && hid.every((f) => f.page === 2 && f.kind === "scan" && f.sev === "maybe"), hid);
  // the editor's own copy has the layer too (the find bar and 찾아서 가리기 read it)
  const inDoc = await page.evaluate(async () => { const P = window.__pdfe.S.pages[1]; return (await window.__pdfeSend.pageText(P.pg, P.vp)).text; });
  check("the open document's photo page has the text as well", inDoc.replace(/\s+/g, " ").includes("Receipt total 14,000"), inDoc);
  await shot(page, `${mode}-photo-page`);
}

async function hiddenRule(page) {
  const r = await page.evaluate(async (b64) => {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    return (await window.__pdfeSeal.scanHiddenText(bytes)).findings.map((f) => ({ page: f.page, kind: f.kind, sev: f.sev }));
  }, Buffer.from(await hiddenPdf()).toString("base64"));
  const only = (pg, kind, sev) => r.some((f) => f.page === pg && f.kind === kind && f.sev === sev) && r.filter((f) => f.page === pg).every((f) => f.sev === sev);
  check("invisible text wholly on a photo-sized picture (not half the page): a scan's text, maybe", only(1, "scan", "maybe"), r);
  check("invisible text off the picture: still hidden text", only(2, "invisible", "hidden"), r);
  check("invisible text on a tiny picture (40 × 40 pt decoy): still hidden text", only(3, "invisible", "hidden"), r);
  check("invisible text that runs off the picture's edge: still hidden text", only(4, "invisible", "hidden"), r);
  check("invisible text on a see-through picture: still hidden text", only(5, "invisible", "hidden"), r);
}

async function noEngine(page, mode) {
  await openDoc(page, mode, "notes-none.pdf", 1);
  await page.evaluate(() => { delete window.__pdfe.S.desktop.ocrPage; window.__ocrCalls = []; });
  await addPhotos(page, mode, ["receipt.png"]);
  const txt = await page.evaluate(async () => { const P = window.__pdfe.S.pages[1]; return (await window.__pdfeSend.pageText(P.pg, P.vp)).text; });
  check("no engine: the photo page is added without text", !txt.trim(), txt);
}

async function stopRead(page, mode) {
  await openDoc(page, mode, "notes-stop.pdf", 1);
  await stub(page, { delay: 900 });
  const n0 = await addPhotos(page, mode, ["receipt.png", "second.png"], { wait: false });
  await page.waitForFunction(() => (window.__ocrCalls || []).length === 1, null, { timeout: 20000 });
  const toast = page.locator(".toast", { hasText: /Reading photos \(1 of 2\)/ });
  check("reading the photos shows its progress", (await toast.count()) === 1, await page.evaluate(() => [...document.querySelectorAll(".toast")].map((x) => x.textContent)));
  await toast.locator("button").click();
  await waitPages(page, n0 + 2);
  await closePages(page);
  await sleep(1500);
  check("stopped: the pages are added anyway, and no other photo is read", (await calls(page)) === 1);
}

// ---- the find bar ----
const bar = (page) => page.evaluate(() => {
  const b = document.getElementById("fbar");
  return { shown: !!b && !b.hidden && b.offsetParent !== null, count: document.getElementById("fbar-count")?.textContent.trim(), focus: document.activeElement?.id || null,
    marks: document.querySelectorAll(".fbar-mark").length, cur: [...document.querySelectorAll(".fbar-mark.cur")].map((n) => +n.closest(".page")?.dataset.i),
    note: document.getElementById("fbar-note")?.hidden === false ? document.getElementById("fbar-note").textContent : "" };
});
const waitCount = (page, want) => page.waitForFunction((w) => document.getElementById("fbar-count")?.textContent.trim() === w, want, { timeout: 8000 }).catch(() => {});
async function findBar(page, mode) {
  await openDoc(page, mode, "notes-bar.pdf", 1);
  await stub(page);
  await addPhotos(page, mode, ["receipt.png"]);
  const n0 = await calls(page);
  await page.evaluate(() => { const s = document.getElementById("stage"); s.scrollTop = 0; s.focus(); });
  await sleep(300);
  await page.keyboard.press("Control+f");
  await page.waitForFunction(() => document.getElementById("fbar") && !document.getElementById("fbar").hidden, null, { timeout: 5000 }).catch(() => {});
  let b = await bar(page);
  check("(e) Ctrl+F opens the find bar with the cursor in it", b.shown && b.focus === "fbar-q", b);
  const a11y = await page.evaluate(() => ({ label: document.getElementById("fbar-q")?.getAttribute("aria-label") || document.querySelector('label[for="fbar-q"]')?.textContent, live: document.getElementById("fbar-count")?.closest("[role=status],[aria-live]") ? true : false }));
  check("(e) the input is labelled and the count is a live region", !!a11y.label && a11y.live, a11y);
  await page.keyboard.type("total");
  await waitCount(page, "1/3");
  b = await bar(page);
  check("(e) counts matches on every page, the photo's text included", b.count === "1/3" && b.marks === 3 && JSON.stringify(b.cur) === "[0]", b);
  await page.keyboard.press("Enter"); await waitCount(page, "2/3");
  await page.keyboard.press("Enter"); await waitCount(page, "3/3");
  b = await bar(page);
  const seen = await page.evaluate(() => { const m = document.querySelector(".fbar-mark.cur"), s = document.getElementById("stage"); if (!m) return null; const r = m.getBoundingClientRect(), v = s.getBoundingClientRect(); return r.top >= v.top && r.bottom <= v.bottom; });
  check("(e) Enter steps to the next match, on the photo page, scrolled into view", b.count === "3/3" && JSON.stringify(b.cur) === "[1]" && seen === true, { b, seen });
  await page.keyboard.press("Enter"); await waitCount(page, "1/3");
  check("(e) and wraps round to the first", (await bar(page)).count === "1/3");
  await page.keyboard.press("Shift+Enter"); await waitCount(page, "3/3");
  check("(e) Shift+Enter steps back", (await bar(page)).count === "3/3");
  await page.click("#fbar-prev"); await waitCount(page, "2/3");
  await page.click("#fbar-next"); await waitCount(page, "3/3");
  check("(e) the previous and next buttons step too", (await bar(page)).count === "3/3");
  await shot(page, `${mode}-find-bar`);
  await page.fill("#fbar-q", "zebra");
  await page.waitForFunction(() => /No matches|0\/0/.test(document.getElementById("fbar-count")?.textContent || ""), null, { timeout: 8000 }).catch(() => {});
  b = await bar(page);
  check("(e) nothing found: says so, no marks", /No matches|0\/0/.test(b.count) && b.marks === 0, b);
  check("(e) typing never starts a read", (await calls(page)) === n0, { n0, now: await calls(page) });
  await page.focus("#fbar-q");
  await page.keyboard.press("Escape");
  await sleep(200);
  b = await bar(page);
  check("(e) Esc closes the bar, takes the marks away and gives focus back", !b.shown && b.marks === 0 && b.focus === "stage", b);
  await page.keyboard.press("Meta+f");
  await sleep(200);
  b = await bar(page);
  check("(e) ⌘F opens it as well, with the last words", b.shown && b.focus === "fbar-q" && (await page.inputValue("#fbar-q")) === "zebra", b);
  await page.keyboard.press("Escape");
  check("back (Android's back button, a frame's back) closes the bar first, the document stays open", await page.evaluate(() => {
    window.__pdfeFindBar.open(); const used = window.__pdfe.handleBack();
    return used === true && document.getElementById("fbar").hidden && window.__pdfe.S.view === "editor";
  }));
  check("(e) the frames can open and close it", await page.evaluate(() => { const F = window.__pdfeFindBar; if (!F) return false; F.open(); const a = !document.getElementById("fbar").hidden; F.close(); return a && document.getElementById("fbar").hidden; }));
}

async function findBarScans(page, mode) {
  await openDoc(page, mode, "scan.pdf", 1);
  await stub(page);
  await page.keyboard.press("Control+f");
  await page.waitForFunction(() => document.getElementById("fbar") && !document.getElementById("fbar").hidden, null, { timeout: 5000 }).catch(() => {});
  await page.fill("#fbar-q", "Receipt");
  await sleep(900);
  let b = await bar(page);
  check("(e) a scan not read yet: not found, and the bar says that page wasn't searched", /No matches|0\/0/.test(b.count) && /1/.test(b.note) && (await calls(page)) === 0, b);
  // 찾아서 가리기 (or the copy for one use) reads it; the bar then finds in what was read, without reading again
  await page.evaluate(() => window.__pdfeSend.findInPages(window.__pdfe.S.pages, { ocr: "run", kinds: [], words: [] }));
  const read = await calls(page);
  await page.fill("#fbar-q", "");
  await page.fill("#fbar-q", "Receipt");
  await waitCount(page, "1/1");
  b = await bar(page);
  check("(e) a scan read earlier is searched in what was read, with no new read", b.count === "1/1" && b.marks === 1 && read === 1 && (await calls(page)) === 1 && !b.note, { b, read });
  await page.keyboard.press("Escape");
}

async function runMode(browser, mode) {
  const srv = await startServer();
  const { ctx, page, errors } = await openApp(browser, srv.port, mode);
  try {
    prefix = `[${mode}] `;
    const steps = [["layer", layer], ["hidden rule", hiddenRule], ["no engine", noEngine], ["stop", stopRead]];
    if (mode === "desktop") steps.push(["find bar", findBar], ["find bar on scans", findBarScans]);
    for (const [name, fn] of steps) {
      try { await fn(page, mode); }
      catch (e) {
        await shot(page, `${mode}-failed-${name.replace(/\W+/g, "-")}`).catch(() => {});
        check(`${name}: ran to the end`, false, String(e?.message || e).split("\n").slice(0, 2).join(" | ") + " @ " + (String(e?.stack || "").match(/workflows-scan\.mjs:(\d+)/)?.[1] || "?"));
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
console.log(`\n${results.length - failed.length}/${results.length} scan search checks passed (${MODES.join(", ")})`);
process.exit(failed.length ? 1 : 0);
