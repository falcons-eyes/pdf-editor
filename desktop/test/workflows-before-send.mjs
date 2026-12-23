// Sealworks 1.4 "보내기 전에" (docs/strategy/product-plan.md section 4, specs 1, 4 and 6, P0): find and cover (찾아서
// 가리기), the check before sending (보내기 전 점검) and the copy for one use (제출용 사본), driven through
// web/pdf-editor.html with the dev server's stand-ins for the desktop app and the Android app (web/dev_server.py).
//
// Checks:
//   - the patterns, as text: resident and foreigner registration numbers (and the back half only), mobile and other
//     phone numbers, email, account numbers next to bank words, card numbers (Luhn), passport and business numbers, the
//     person's own words; and what must not match: dates, order and employee numbers, invoice numbers, 13 digits with
//     no 주민/등록번호 near them, a card number that fails the check, a business number with a wrong check digit
//   - find and cover on a PDF: runs split in two still match, the page without text is named, nothing else is claimed;
//     the matches show as proposed boxes; one is left out on purpose; the rest become ordinary cover boxes (one undo)
//   - the saved file has none of the covered text anywhere: pdf.js text, and the raw objects (every stream inflated)
//     searched for the text as is, as hex and as UTF-16 hex (how pdf-lib writes strings); the place left out is named in
//     the after-save line; a box moved off its number is reported, both in the check and after saving
//   - the check before sending lists the right things: personal data not covered, hidden text (the AI trap example),
//     a field left empty, a comment from another program, a draft word, the file's title and author (cleared on request,
//     gone from the saved bytes), the seal; a plain document says "Nothing to check"; it never stops a save
//   - the copy for one use, end to end: from the Library home, kind, recipient, a photo, the pattern on the page and a
//     rough box, the bar, check and save under "{to}_{kind}_사본_{date}"; from a PDF with text the numbers are proposed;
//     two recipients make two files through make many, each read back
//   - the gallery's 1.4 cards: bankcopy (three recipients, three files), dsr (phones and emails, the requester's kept),
//     payslip (back half only), presend (the check's items)
// Desktop mode and Android mode (phone viewport, touch), in English and Korean where the words matter.
//
//   node test/workflows-before-send.mjs                    both modes
//   node test/workflows-before-send.mjs --mode android     one mode
// Needs: npm ci here (pdf-lib, pdfjs-dist, playwright), python3, and Chromium (PW_CHROMIUM, Playwright's own, or
// Chrome for Testing in ~/Library/Caches/ms-playwright). The dev server runs on a free port from 4561 to 4570 with a
// throwaway home folder; nothing is fetched from the network (cdnjs is served from node_modules).
// Screenshots go to test/out/workflows-before-send/.
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { startDevServer } from "./support/dev-server.mjs";
import { easyOff } from "./support/easy.mjs";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const OUT = path.join(DESKTOP, "test", "out", "workflows-before-send");
const { chromium } = require("playwright");
const { PDFDocument, StandardFonts, rgb, degrees } = require("pdf-lib");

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
const b64 = (u8) => Buffer.from(u8).toString("base64");

/* ---------- fixtures: made-up people and numbers ---------- */
const CRC = (() => { const t = new Uint32Array(256); for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; } return t; })();
const crc32 = (buf) => { let c = 0xffffffff; for (const b of buf) c = CRC[(c ^ b) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
function png(w, h, paint) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 3 + 1)] = 0; for (let x = 0; x < w; x++) { const [r, g, b] = paint(x, y); const i = y * (w * 3 + 1) + 1 + x * 3; raw[i] = r; raw[i + 1] = g; raw[i + 2] = b; } }
  const chunk = (type, data) => { const len = Buffer.alloc(4); len.writeUInt32BE(data.length); const td = Buffer.concat([Buffer.from(type), data]); const c = Buffer.alloc(4); c.writeUInt32BE(crc32(td)); return Buffer.concat([len, td, c]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}
// what gets covered, and what must stay found or unfound
const SECRET = {
  rrn: "900101-1234567", mobile: "010-1234-5678", email: "jordan.lee@example.com", account: "110-123-456789",
  card: "4111 1111 1111 1111", passport: "M12345678", split: ["900315-", "2000011"], keep: "010-9999-0000", word: "Northwind",
};
async function personalPdf() {
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.setTitle("Client_A_internal_review"); doc.setAuthor("Jordan Lee");
  const lines = (p, ls) => ls.forEach((s, k) => p.drawText(s, { x: 60, y: 770 - k * 30, size: 14, font, color: rgb(0.1, 0.1, 0.1) }));
  lines(doc.addPage([595.28, 841.89]), [
    `Resident registration no. ${SECRET.rrn}`, `Mobile ${SECRET.mobile}`, `Email ${SECRET.email}`, `Bank account ${SECRET.account}`,
    `Card ${SECRET.card}`, `Passport no. ${SECRET.passport}`, `Client ${SECRET.word} Trading`,
    "Order 2026-1128-0042", "Date 2026-11-28", "Invoice 202611281234567", "Ref 2611281234567", "Employee 2026-0118", "Card 4111 1111 1111 1112",
  ]);
  const p2 = doc.addPage([595.28, 841.89]);
  p2.drawText("Registration no.", { x: 60, y: 770, size: 14, font });
  const w0 = font.widthOfTextAtSize(SECRET.split[0], 14), x0 = 60 + font.widthOfTextAtSize("Registration no. ", 14);
  p2.drawText(SECRET.split[0], { x: x0, y: 770, size: 14, font }); // a number in two pieces, side by side
  p2.drawText(SECRET.split[1], { x: x0 + w0, y: 770, size: 14, font });
  p2.drawText(`Our office ${SECRET.keep}`, { x: 60, y: 730, size: 14, font });
  const img = await doc.embedPng(png(300, 200, (x, y) => [200, 180 + (x % 40), 160 + (y % 50)]));
  doc.addPage([595.28, 841.89]).drawImage(img, { x: 60, y: 400, width: 450, height: 300 }); // a photo page: no text at all
  return doc.save();
}
// S5: the numbers announced when a file opens (registration, card, passport), a phone that isn't, a second page
async function suggestPdf() {
  const doc = await PDFDocument.create({ updateMetadata: false }), font = await doc.embedFont(StandardFonts.Helvetica);
  const lines = (p, ls) => ls.forEach((s, k) => p.drawText(s, { x: 60, y: 770 - k * 30, size: 14, font }));
  lines(doc.addPage([595.28, 841.89]), [`Resident registration no. ${SECRET.rrn}`, `Card ${SECRET.card}`, `Passport no. ${SECRET.passport}`, `Mobile ${SECRET.mobile}`]);
  lines(doc.addPage([595.28, 841.89]), ["Registration no. 850505-2345678"]);
  return doc.save();
}
// a registration number on page 2 only: page edits while the suggestion is up
async function movePdf() {
  const doc = await PDFDocument.create({ updateMetadata: false }), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.addPage([595.28, 841.89]).drawText("Cover letter, nothing personal.", { x: 60, y: 770, size: 14, font });
  doc.addPage([595.28, 841.89]).drawText("Registration no. 910202-1345678", { x: 60, y: 770, size: 14, font });
  return doc.save();
}
// the same place, its content changed outside the app: an earlier version's items are offered
async function earlierPdf(line) {
  const doc = await PDFDocument.create({ updateMetadata: false }), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.addPage([595.28, 841.89]).drawText(line, { x: 60, y: 770, size: 14, font });
  return doc.save();
}
async function plainPdf() {
  const doc = await PDFDocument.create({ updateMetadata: false }), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.addPage([595.28, 841.89]).drawText("Meeting notes, nothing personal in here.", { x: 60, y: 770, size: 14, font });
  return doc.save();
}

/* ---------- the raw objects of a PDF: the file as is and every stream inflated ---------- */
function rawTexts(buf) {
  const out = [buf.toString("latin1")], s = out[0];
  let i = 0;
  for (;;) {
    const a = s.indexOf("stream", i); if (a < 0) break;
    let start = a + 6; if (s[start] === "\r") start++; if (s[start] === "\n") start++;
    const b = s.indexOf("endstream", start); if (b < 0) break;
    const chunk = buf.subarray(start, b);
    for (const f of [zlib.inflateSync, zlib.inflateRawSync]) { try { out.push(f(chunk).toString("latin1")); break; } catch {} }
    i = b + 9;
  }
  return out.join("\n");
}
const hexOf = (s) => Buffer.from(s, "latin1").toString("hex");
const utf16Hex = (s) => [...s].map((c) => c.charCodeAt(0).toString(16).padStart(4, "0")).join("");
// every way the string could sit in the file: plain, in hex (both cases), as UTF-16 hex, and its digits alone
function rawHas(raw, s) {
  const low = raw.toLowerCase(), forms = [s, hexOf(s), utf16Hex(s)];
  const d = s.replace(/\D/g, ""); if (d.length >= 7 && d !== s) forms.push(d, hexOf(d));
  return forms.some((f) => low.includes(f.toLowerCase()));
}

/* ---------- the dev server, the browser ---------- */
const portFree = (port) => new Promise((res) => { const s = net.createServer().once("error", () => res(false)).once("listening", () => s.close(() => res(true))).listen(port, "127.0.0.1"); });
async function startServer() {
  let port = null;
  for (let p = 4561; p <= 4570 && !port; p++) if (await portFree(p)) port = p;
  if (!port) throw new Error("no free port in 4561 to 4570");
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-wf-before-send-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for test/workflows-before-send.mjs\n");
  easyOff(home); // these test the editor and the Library, not the phone's steps
  for (const d of ["Documents", "Downloads", "Desktop", "Pictures", "Documents/Copies", "Documents/Bank"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  fs.writeFileSync(path.join(home, "Documents", "personal.pdf"), await personalPdf());
  fs.writeFileSync(path.join(home, "Documents", "seals.pdf"), await sealsPdf());
  fs.writeFileSync(path.join(home, "Documents", "plain.pdf"), await plainPdf());
  fs.writeFileSync(path.join(home, "Documents", "suggest.pdf"), await suggestPdf());
  fs.writeFileSync(path.join(home, "Documents", "move.pdf"), await movePdf());
  fs.writeFileSync(path.join(home, "Documents", "earlier.pdf"), await earlierPdf("Lease, first draft."));
  fs.writeFileSync(path.join(home, "Pictures", "idfront.png"), png(860, 540, (x, y) => [225 - (y % 30), 232, 240 - (x % 25)]));
  const proc = await startDevServer({ root: ROOT, port, home, ready: "/vendor/pdfjs/LICENSE.txt", tries: 50, every: 100 });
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
  await page.evaluate(async () => { const p = window.__pdfe; p.SEAL.id = (await p.S.seal.identity()) || (await p.S.seal.createIdentity({ name: "Jordan Lee" })); });
  await page.evaluate(() => window.__pdfe.setLang("en"));
  return { ctx, page, errors };
}
const inPage = (page, fn, bytes, extra) => page.evaluate(async ([s, x, f]) => {
  const u8 = Uint8Array.from(atob(s), (c) => c.charCodeAt(0));
  return (0, eval)(f)(u8, x);
}, [b64(bytes), extra ?? null, fn.toString()]);
const lastExport = async (page) => Buffer.from(await page.evaluate(() => { const u8 = window.__pdfeLastExport; let s = ""; for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode(...u8.subarray(i, i + 0x8000)); return btoa(s); }), "base64");
const pdfText = (page, bytes) => inPage(page, async (u8) => {
  const pdf = await window.__pdfeSeal.openScanDoc(u8), out = [];
  for (let i = 1; i <= pdf.numPages; i++) out.push((await (await pdf.getPage(i)).getTextContent()).items.map((x) => x.str).join(" "));
  pdf.loadingTask.destroy(); return out;
}, bytes);
async function shot(page, name) {
  fs.mkdirSync(OUT, { recursive: true });
  await sleep(450);
  const file = path.join(OUT, name + ".png");
  await page.screenshot({ path: file });
  return path.relative(DESKTOP, file);
}
const shots = [];
const clearToasts = (page) => page.evaluate(() => { for (const t of document.querySelectorAll(".toast")) t.remove(); });
const toastText = (page) => page.evaluate(() => [...document.querySelectorAll(".toast span")].map((s) => s.textContent).join(" | "));
const findState = (page) => page.evaluate(() => {
  const F = window.__pdfeSend.FIND;
  return { step: F.step, kinds: F.res?.matches.map((m) => m.kind) || [], masks: F.res?.matches.map((m) => m.mask) || [], noText: F.res?.noText || [], sel: F.sel.size, marks: document.querySelectorAll(".find-mark").length };
});
const covers = (page) => page.evaluate(() => window.__pdfe.S.overlays.filter((o) => o.cover).map((o) => ({ page: o.page, found: o.found || null, x: o.x, y: o.y, w: o.w, h: o.h, id: o.id })));
async function openFindDlg(page, android) {
  await panelBtn(page, "cover", "#mp-find");
  if (android) await page.evaluate(() => window.__pdfe.closeSheet?.(false));
  await page.waitForSelector("#dlg-find[open]");
}
async function openSave(page, android) {
  await clearToasts(page);
  await doneItem(page, "export.btn");
  await page.waitForSelector("#dlg-save[open]");
}
async function closeDlg(page, id) {
  await page.click(`#${id} .dlg-head [data-close]`);
  await page.waitForFunction((i) => !document.getElementById(i).open, id);
}
async function waitCheck(page) { await page.waitForFunction(() => window.__pdfeSend.PRE.raw && !document.querySelector("#save-check .pre-sum .spinner"), null, { timeout: 30000 }); }
const preKeys = (page) => page.evaluate(() => (window.__pdfeSend.preItems() || []).map((x) => (x.must ? "!" : "") + x.key));
async function submitSave(page, name) {
  if (name != null) await page.fill("#save-name", name);
  await page.evaluate(() => { window.__pdfeLastExport = null; window.__pdfeSend.AFTER.last = null; });
  await page.click("#save-ok");
  await page.waitForFunction(() => window.__pdfeLastExport && !document.querySelector("#btn-done .spinner"), null, { timeout: 60000 });
}
const waitAfter = (page) => page.waitForFunction(() => window.__pdfeSend.AFTER.last, null, { timeout: 30000 }).then(() => page.evaluate(() => window.__pdfeSend.AFTER.last));
const findFile = (dir, re) => { const hit = []; const walk = (d) => { for (const f of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, f.name); if (f.isDirectory()) { if (f.name !== "Library") walk(p); } else if (re.test(f.name)) hit.push(p); } }; walk(dir); return hit; };

/* ---------- 1. the patterns, as text ---------- */
async function patterns(page) {
  const run = (text, opts) => page.evaluate(([t, o]) => window.__pdfeSend.findInText(t, o).map((m) => ({ kind: m.kind, text: t.slice(m.s, m.e), part: t.slice(m.cs, m.ce) })), [text, opts || {}]);
  const kindsOf = async (text, opts) => (await run(text, opts)).map((m) => `${m.kind}:${m.text}`);
  const yes = [
    ["주민등록번호 900101-1234567", "rrn:900101-1234567"], ["주민번호 9001011234567", "rrn:9001011234567"], ["Resident 900101 1234567", "rrn:900101 1234567"],
    ["외국인등록번호 920315-5123456", "frn:920315-5123456"], ["휴대폰 010-1234-5678", "mobile:010-1234-5678"], ["Tel 01012345678", "mobile:01012345678"],
    ["+82 10-1234-5678", "mobile:+82 10-1234-5678"], ["전화 02-123-4567", "phone:02-123-4567"], ["대표번호 1588-0000", "phone:1588-0000"], ["(031) 123-4567", "phone:(031) 123-4567"],
    ["Call (555) 010-4821", "phone:(555) 010-4821"], ["메일 kim.haneul@example.co.kr 로", "email:kim.haneul@example.co.kr"],
    ["입금 계좌 한빛은행 110-123-456789", "account:110-123-456789"], ["계좌번호\t1002345678901", "account:1002345678901"], ["Account 0000-12-345678", "account:0000-12-345678"],
    ["카드 4111-1111-1111-1111", "card:4111-1111-1111-1111"], ["Amex 3782 822463 10005", "card:3782 822463 10005"],
    ["여권번호 M12345678", "passport:M12345678"], ["Passport M123A4567", "passport:M123A4567"], ["사업자등록번호 220-81-62517", "bizno:220-81-62517"],
    // an English page a scan read with one stray Hangul letter ("Qty" as "오ty") is still an English page
    ["INVOICE\nItem\n오ty\tPrice\nPhone\t(593) 921-8308", "phone:(593) 921-8308"],
  ];
  const all = { kinds: ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport", "bizno"] };
  let bad = [];
  for (const [text, want] of yes) { const got = await kindsOf(text, all); if (!got.includes(want)) bad.push(`${text} → ${got.join(",") || "nothing"}`); }
  check("patterns: twenty-one shapes are found, each as its kind", !bad.length, bad.join(" | "));
  const no = ["작성일 2026-11-28", "2026.11.28", "20261128", "주문번호 2026-1128-0042", "주문번호 202611280042", "Order 2026-1128-0042-17", "송장 6012-3456-7890",
    "Invoice 202611281234567", "Ref 2611281234567", "사원번호 2026-0118", "카드 4111 1111 1111 1112", "사업자등록번호 220-81-62518", "금액 1,234,567원",
    "Model M20261128", "버전 1.4.0", "참고번호 123.456.7890", "승인번호 30118842", "우편번호 04123", "시간 10:42", "2019-2024", "1990-2000", "단가 4,500,000"];
  bad = [];
  for (const text of no) { const got = await kindsOf(text, all); if (got.length) bad.push(`${text} → ${got.join(",")}`); }
  check("patterns: dates, order, invoice, employee and model numbers, a failed card check, money: nothing", !bad.length, bad.join(" | "));
  const named = [await kindsOf("(개인/법인) 하나은행 : 123456-12-123456", all), await kindsOf("하나은행 접수번호 123456-12-123456", all)];
  check("patterns: a bank right before a number makes it an account, whatever word came earlier; a word after the bank still counts", named[0].join().startsWith("account:") && !named[1].length, named);
  const back = await run("주민등록번호 900101-1234567", { kinds: ["rrn"], back: true });
  check("patterns: back half only covers the last seven digits", back.length === 1 && back[0].part === "1234567" && back[0].text === "900101-1234567", back);
  const words = await kindsOf("Client Northwind Trading, northwind again, North wind", { kinds: [], words: ["Northwind", "x"] });
  check("patterns: the person's word, any case; one-letter words ignored", words.length === 2 && words.every((w) => /^word:northwind$/i.test(w)), words);
  const overlap = await kindsOf("카드 4111 1111 1111 1111 계좌 은행", all);
  check("patterns: a card number isn't also an account number", overlap.length === 1 && overlap[0].startsWith("card:"), overlap);
  const masks = await page.evaluate(() => { const m = window.__pdfeSend.maskOf; return [m("rrn", "900101-1234567"), m("email", "jordan.lee@example.com"), m("mobile", "010-1234-5678")]; });
  check("patterns: the list shows numbers with their middle hidden", masks[0] === "900101-1******" && masks[1] === "jo********@example.com" && !masks[2].includes("1234"), masks);
}

/* ---------- 1a. the ways people write numbers (measured with tools/doc-bench/find; every number here is made up) ---------- */
async function writtenForms(page) {
  const all = { kinds: ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport", "bizno"] };
  const run = (text) => page.evaluate(([t, o]) => window.__pdfeSend.findInText(t, o).map((m) => `${m.kind}:${t.slice(m.s, m.e)}`), [text, all]);
  const finds = async (name, cases) => { const bad = []; for (const [text, want] of cases) { const got = await run(text); if (!got.includes(want)) bad.push(`${text} → ${got.join(",") || "nothing"}`); } check(name, !bad.length, bad.join(" | ")); };
  const nothing = async (name, cases) => { const bad = []; for (const text of cases) { const got = await run(text); if (got.length) bad.push(`${text} → ${got.join(",")}`); } check(name, !bad.length, bad.join(" | ")); };
  await finds("forms: phones with a country code, a bracket after the area code, spaced dashes, 080 and 050x", [
    ["Tel: +82-2-6123-4567 | Fax", "phone:+82-2-6123-4567"], ["TEL +82.31.123.4567", "phone:+82.31.123.4567"], ["T. +82 (0)2 123 4567", "phone:+82 (0)2 123 4567"], ["휴대폰 KR/+82 01012345678", "mobile:+82 01012345678"], ["(+82) 10 1234 5678", "mobile:+82) 10 1234 5678"],
    ["Phone: +39 059 123456", "phone:+39 059 123456"], ["TEL: +886-2-8123-4567, FAX", "phone:+886-2-8123-4567"], ["본사 +49-241-80-12345", "phone:+49-241-80-12345"], ["Phone +8602212345678", "phone:+8602212345678"],
    ["전화 02)123-4567", "phone:02)123-4567"], ["담당 031) 8123 - 4567", "phone:031) 8123 - 4567"], ["대표 02 - 123 - 4567", "phone:02 - 123 - 4567"], ["☎ 010 - 1234 - 5678", "mobile:010 - 1234 - 5678"], ["010)1234-5678", "mobile:010)1234-5678"], ["010-1234 5678", "mobile:010-1234 5678"],
    ["수신자부담 080-123-4567", "phone:080-123-4567"], ["안심번호 0507-1234-5678", "phone:0507-1234-5678"], ["문의 02-123-4567-8", "phone:02-123-4567"], ["Tel. 0212345678 Fax", "phone:0212345678"], ["고객센터 1588 - 1234", "phone:1588 - 1234"],
    ["팩스\n:\n02)\n2110-1234)로", "phone:02)\n2110-1234"], ["TEL :\n031)\n8123\n-\n4567\n", "phone:031)\n8123\n-\n4567"], ["상담 안내(01588-1234)로 연락", "phone:1588-1234"]]);
  await finds("forms: a local number beside a word for telephone, or in a column headed so", [
    ["정책팀(전화 : 2110-1234)", "phone:2110-1234"], ["☎▶123-4567, 담당", "phone:123-4567"], ["TEL 123-4567", "phone:123-4567"], ["전화\n:\n2110-1234", "phone:2110-1234"], ["성명\t전화\t이메일\n김하늘\t123-4567\ta@example.com", "phone:123-4567"]]);
  await nothing("forms: no phone without that word, nor from years, sums and decimals", ["부품 123-4567", "문서 2110-1234", "전화 상담 2019-2024", "성명\t전화\n기간\t2019-2024", "증감 +12.5 3.4 5.6 7.8", "+1,234,567,890원", "값 +1.23456789", "+10 20 30 40 50"]);
  await finds("forms: long dashes, full-width digits, dots and spaces around dashes, in place", [
    ["주민등록번호 900101–1234567", "rrn:900101–1234567"], ["주민등록번호 ９００１０１－１２３４５６７", "rrn:９００１０１－１２３４５６７"], ["주민번호 900101.1234567", "rrn:900101.1234567"], ["휴대폰 010–1234–5678", "mobile:010–1234–5678"], ["휴대폰 ０１０－１２３４－５６７８", "mobile:０１０－１２３４－５６７８"], ["전화 02−123−4567", "phone:02−123−4567"],
    ["카드 4111–1111–1111–1111", "card:4111–1111–1111–1111"], ["카드 4111 - 1111 - 1111 - 1111", "card:4111 - 1111 - 1111 - 1111"], ["카드 4111.1111.1111.1111", "card:4111.1111.1111.1111"], ["사업자등록번호 220 - 81 - 62517", "bizno:220 - 81 - 62517"], ["사업자등록번호 220–81–62517", "bizno:220–81–62517"], ["사업자번호 220.81.62517", "bizno:220.81.62517"],
    ["입금 계좌 한빛은행 110–123–456789", "account:110–123–456789"], ["계좌번호 110 - 123 - 456789", "account:110 - 123 - 456789"], ["계좌번호 110 123 456789", "account:110 123 456789"], ["여권번호 Ｍ１２３４５６７８", "passport:Ｍ１２３４５６７８"]]);
  await nothing("forms: periods written with dashes are no account number", ["은행 휴무 2026-01-01 - 2026-02-03", "입금 기간 2026.01.01 – 2026.02.03", "계좌 개설 2024 - 2025"]);
  await finds("forms: an email with a space around its @ or before its ending", [
    ["E-mail: haneul@ example.com URL", "email:haneul@ example.com"], ["이메일 kim.haneul2 @example.co.kr", "email:kim.haneul2 @example.co.kr"], ["이메일 haneul@example. com", "email:haneul@example. com"], ["메일 haneul@example.co. kr", "email:haneul@example.co. kr"], ["이메일 haneul@example .com", "email:haneul@example .com"], ["write to haneul@example.com. Net price", "email:haneul@example.com"]]);
  await nothing("forms: a trademark's @ or a sentence's full stop makes no email", ["Meet us @ the office. Come early", "follow @example. Thanks", "10 @ 4.50 each"]);
  await finds("forms: a business number without dashes beside its label", [["사업자등록번호 : 2208162517", "bizno:2208162517"], ["사업 자등록\n번 호\n2208162517", "bizno:2208162517"]]);
  await nothing("forms: ten digits without that label, or failing the check, are no business number", ["제품코드 2208162517", "사업자등록번호 2208162518"]);
  await nothing("forms: page ranges, life spans, rows of years and sums, issue and application numbers", [
    "Bull. Soc. 99, 1516-1534.", "Issai Schur (1875-1941)", "ISSN 1869-1919", "size\n299 600 1500", "steps\n100 200 300 400 500 1000 2000", "단위\n1950 1960 1970 1980 1990", "2000 2500 3000 3500 4000", "/science/article/pii/S0031320312345676", "발 급 번 호\n7012-345-6789-012", "발급번호 : 0010-2026-123456", "출 원 번 호 40-2025-0123456", "Application\nNo.\n10-2026-0123456", "완료 2026-01-0210:49", "preprint arXiv:0101234567, 2018", "Lynn, MA 01588-1234 USA, home of many good people"]);
  await finds("forms: what looks close to those is still found", [["1588-1890 대표번호 1588-1890", "phone:1588-1890"], ["Call 415 555 2671", "phone:415 555 2671"], ["110-123-456789 김하늘", "account:110-123-456789"], ["신용카드 4000 0000 0000 0002", "card:4000 0000 0000 0002"], ["접수번호 12\n계좌번호 110-123-456789", "account:110-123-456789"]]);
  // a corporation's registration number has a resident number's shape
  const corp = []; for (const s of ["법인등록번호 110111-1234567", "법인번호 : 110111-1234567", "법 인 등 록 번 호\n110111-1234567", "Corporate registration no. 110111-1234567"]) { const g = await run(s); if (g.some((x) => /^(rrn|frn):/.test(x))) corp.push(`${s} → ${g}`); }
  check("forms: a corporation's number is never called a resident's", !corp.length, corp.join(" | "));
  // its own kind, off at first: the back half starts with 0, or its label stands right before it
  const corpKind = (text, kinds) => page.evaluate(([t, o]) => window.__pdfeSend.findInText(t, o).map((m) => `${m.kind}:${t.slice(m.s, m.e)}`).join(","), [text, kinds ? { kinds } : {}]);
  const every = [...all.kinds, "corp"], wrong = [];
  for (const [text, want] of [["법인등록번호 110111-1234567", "corp:110111-1234567"], ["법 인 등 록 번 호\n110111-0123456", "corp:110111-0123456"], ["Corporate registration no. 110111-1234567", "corp:110111-1234567"], ["법인등록번호 : 1101110123456", "corp:1101110123456"], ["(주)한빛상사 110111 – 0123456", "corp:110111 – 0123456"],
    ["주민등록번호 900101-1234567", "rrn:900101-1234567"], ["주민(법인)등록번호 900101-1234567", "rrn:900101-1234567"], ["법인등록번호 110111-0123456 주민등록번호 900101-1234567", "corp:110111-0123456,rrn:900101-1234567"], ["제품코드 1101110123456", ""], ["문서 110111 0123456", ""], ["일련 5110111-0123456", ""]]) { const g = await corpKind(text, every); if (g !== want) wrong.push(`${text} → ${g || "nothing"}`); }
  check("forms: a corporation's number is its own kind, and a resident's stays one", !wrong.length, wrong.join(" | "));
  const off = await corpKind("법인등록번호 110111-0123456"); check("forms: a corporation's number is not looked for unless chosen", off === "", off);
  await finds("forms: a resident's number on a form for both stays one", [["법인등록번호 110111-1234567 주민등록번호 900101-1234567", "rrn:900101-1234567"], ["주민(법인)등록번호 900101-1234567", "rrn:900101-1234567"], ["법인등록번호\t주민등록번호\n110111-1234567\t900101-1234567", "rrn:900101-1234567"], ["주민등록번호(법인등록번호) 900101-1234567", "rrn:900101-1234567"]]);
}

/* ---------- 1b. numbers a narrow table cell wrapped onto two lines (spec 2026-12-05-split-number-find) ---------- */
async function splitPdf() {
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica), p = doc.addPage([595.28, 841.89]);
  const at = (s, x, y) => p.drawText(s, { x, y, size: 12, font });
  at("Resident no. 900101-", 60, 700); at("Phone 02-", 330, 700); // two cells of a row, each number wrapped
  at("1234567", 60, 684); at("123-4567", 330, 684);
  at("Mobile 010-", 60, 600); at("1234-5678", 400, 584);           // a number to the right of the head: not its tail
  at("Total 2026.", 60, 500); at("1234567", 60, 484);              // a date over a number: nothing
  return doc.save();
}
// a mobile number wrapped into a cell whose next line is itself a longer number: "010-1234-" over "5678-1234-99999"
async function overlapPdf() {
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica), p = doc.addPage([595.28, 841.89]);
  p.drawText("Mobile 010-1234-", { x: 60, y: 700, size: 12, font }); p.drawText("5678-1234-99999", { x: 60, y: 684, size: 12, font });
  return doc.save();
}
// an OCR page's text and char quads from rows of cells: every char 8 by 14, cells joined by tabs; turn: 90° clockwise
function ocrPage(rows, turn) {
  let text = ""; const quads = [];
  const rot = (x, y) => (turn ? [1000 - y, x] : [x, y]);
  rows.forEach(([y, cells], r) => {
    if (r) { text += "\n"; quads.push(null); }
    cells.forEach(([x, s], c) => {
      if (c) { text += "\t"; quads.push(null); }
      [...s].forEach((ch, k) => { const x0 = x + k * 8; text += ch; quads.push([...rot(x0, y), ...rot(x0 + 8, y), ...rot(x0 + 8, y + 14), ...rot(x0, y + 14)]); });
    });
  });
  return { text, ocr: { quads } };
}
async function splitNumbers(page) {
  const all = ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport", "bizno"];
  const b64 = Buffer.from(await splitPdf()).toString("base64");
  const inBytes = (opts, b64In = b64) => page.evaluate(async ([b, o]) => {
    const bin = atob(b), bytes = new Uint8Array(bin.length); for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return (await window.__pdfeSend.findInBytes(bytes, o)).matches.map((m) => ({ kind: m.kind, norm: m.norm, boxes: m.boxes.length }));
  }, [b64In, opts]);
  let got = await inBytes({ kinds: all });
  const has = (k, n, boxes) => got.some((m) => m.kind === k && m.norm === n && m.boxes === boxes);
  check("split: a text page's number wrapped in its cell is found, a box on each line", has("rrn", "9001011234567", 2) && has("phone", "021234567", 2), got);
  check("split: no join to a number right of the head, none to a date above a number", got.length === 2, got);
  got = await inBytes({ kinds: ["rrn"], back: true });
  check("split: back half only covers the wrapped part", got.length === 1 && got[0].norm === "1234567" && got[0].boxes === 1, got);
  // a number found the usual way that runs past a joined number's piece stays: the cover never shrinks
  got = await inBytes({ kinds: all }, Buffer.from(await overlapPdf()).toString("base64"));
  check("split: a longer number that only starts in a wrapped piece is still covered", has("mobile", "01012345678", 2) && has("account", "5678123499999", 1), got);
  const lease = [[100, [[60, "주민등록번호 600507- 전화 010-"], [400, "성명 조주원"]]], [120, [[60, "2849266"], [180, "4923-6993"], [400, "(인)"]]],
    [200, [[60, "합계 2026."]]], [220, [[60, "1234567"]]], [300, [[60, "휴대폰 010-"]]], [320, [[300, "1234-5678"]]]];
  for (const turn of [false, true]) {
    const F = ocrPage(lease, turn);
    const res = await page.evaluate(([F, k]) => window.__pdfeSend.findSplit(F, true, { kinds: k }).map((m) => ({ kind: m.kind, text: m.text, pieces: m.pieces.map(([a, b]) => F.text.slice(a, b)) })), [F, all]);
    const want = JSON.stringify([{ kind: "rrn", text: "600507-2849266", pieces: ["600507-", "2849266"] }, { kind: "mobile", text: "010-4923-6993", pieces: ["010-", "4923-6993"] }]);
    check(`split: a scan's cells wrapped in one row are joined each to its own head${turn ? ", on a page turned 90°" : ""}`, JSON.stringify(res) === want, res);
  }
  // cells set in the middle: the second line starts further right than the first
  const mid = ocrPage([[100, [[60, "010-1234-"], [200, "합계 12-"]]], [120, [[80, "5678"], [240, "3456"]]]]);
  const joined = await page.evaluate(([F, k]) => window.__pdfeSend.findSplit(F, true, { kinds: k }).map((m) => `${m.kind}:${m.text}`), [mid, all]);
  check("split: a number wrapped in a cell set in the middle", JSON.stringify(joined) === JSON.stringify(["mobile:010-1234-5678"]), joined);
  // page ranges at a line's end over a year are no phone number
  const cite = ocrPage([[100, [[60, "Vision, 12:345-"]]], [120, [[60, "352 2019."]]]]);
  const none = await page.evaluate(([F, k]) => window.__pdfeSend.findSplit(F, true, { kinds: k }).map((m) => `${m.kind}:${m.text}`), [cite, all]);
  check("split: a page range over a year is no phone number", !none.length, none);
  // a ZIP code read with a stray dash ("94607-") earlier on the line: the line's last number is the one that wrapped,
  // and a join makes an account number only next to a bank word
  const F = ocrPage([[100, [[60, "Oakland, CA 94607- Tel (618)"]]], [120, [[60, "508-3534"]]]]);
  const zip = await page.evaluate(([F, k]) => window.__pdfeSend.findSplit(F, true, { kinds: k }).map((m) => `${m.kind}:${m.text}`), [F, all]);
  check("split: the number ending the line takes the wrapped part, not a ZIP code before it", JSON.stringify(zip) === JSON.stringify(["phone:(618) 508-3534"]), zip);
}

/* ---------- 1b2. seals already on a page: red ink in the drawn page (every seal and picture here is made up) ---------- */
async function sealsPdf() {
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.HelveticaBold), red = rgb(0.8, 0.1, 0.12), black = rgb(0, 0, 0);
  const seal = (p, x, y, s, c = red, square = false) => { // a ring or a frame of side s around strokes
    if (square) p.drawRectangle({ x, y, width: s, height: s, borderColor: c, borderWidth: 2 }); else p.drawCircle({ x: x + s / 2, y: y + s / 2, size: s / 2 - 1, borderColor: c, borderWidth: 2 });
    for (let i = 0; i < 5; i++) { const u = x + s * (0.24 + i * 0.13); p.drawLine({ start: { x: u, y: y + s * 0.2 }, end: { x: u, y: y + s * 0.8 }, thickness: 1.6, color: c }); }
    for (const v of [0.3, 0.55, 0.75]) p.drawLine({ start: { x: x + s * 0.24, y: y + s * v }, end: { x: x + s * 0.76, y: y + s * v }, thickness: 1.6, color: c });
  };
  const a = doc.addPage([595.28, 841.89]);
  a.drawText("Lessor  Jordan Lee  (seal)", { x: 60, y: 700, size: 12, font }); seal(a, 180, 680, 50); seal(a, 400, 300, 64, red, true);
  const b = doc.addPage([595.28, 841.89]); // red things that are no seal, and a black one, which is not looked for
  b.drawText("IMPORTANT NOTICE", { x: 60, y: 760, size: 24, font, color: red }); b.drawText("1", { x: 70, y: 690, size: 28, font, color: red });
  b.drawCircle({ x: 300, y: 600, size: 28, color: red }); b.drawRectangle({ x: 60, y: 500, width: 60, height: 50, color: rgb(1, 0.4, 0.1) }); seal(b, 400, 500, 50, black);
  b.drawImage(await doc.embedPng(png(120, 120, (x, y) => [120 + ((x * 37 + y * 91) % 110), 40 + ((x * 53 + y * 17) % 90), 20 + ((x * 29 + y * 71) % 60)])), { x: 60, y: 300, width: 80, height: 80 }); // a warm photo
  const c = doc.addPage([595.28, 841.89]); seal(c, 200, 400, 50); c.setRotation(degrees(90)); // a turned page without text
  return doc.save();
}
async function stampedSeals(page, mode) {
  const android = mode === "android", raw = Buffer.from(await sealsPdf()).toString("base64");
  const look = (kinds, b = raw) => page.evaluate(async ([b, kinds]) => (await window.__pdfeSend.findInBytes(Uint8Array.from(atob(b), (c) => c.charCodeAt(0)), kinds ? { kinds } : {})).matches.map((m) => ({ kind: m.kind, page: m.page, mask: m.mask, ...m.box })), [b, kinds]);
  const got = await look(["seal"]), over = (m, p, x, y, w, h) => m && m.page === p && m.x <= x && m.y <= y && m.x + m.w >= x + w && m.y + m.h >= y + h && m.w < w + 12 && m.h < h + 12;
  check("seals: a round and a square one are found, their boxes over all of them", over(got[0], 0, 180, 111.9, 50, 50) && over(got[1], 0, 400, 477.9, 64, 64), got);
  check("seals: a red heading, a digit, a full circle, a tile, a photo and a black seal are not", !got.some((m) => m.page === 1), got);
  check("seals: one on a turned page without text", got.length === 3 && over(got[2], 2, 400, 200, 50, 50), got);
  check("seals: not looked for unless chosen", !(await look()).length);
  await openDoc(page, android, "seals.pdf", 3);
  await page.evaluate(() => { const P = window.__pdfe; P.placeAsset(P.S.samples[0], 1); }); // our own stamp on page 2
  await openFindDlg(page, android);
  for (const k of await page.evaluate(() => [...document.querySelectorAll("#find-body .find-kinds input:checked")].map((i) => i.id))) await page.click(`#${k}`);
  await page.click("#find-k-seal"); await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 20000 });
  let f = await findState(page);
  check("seals: listed for review with nothing said about unread pages, a stamp placed in the app not among them", f.kinds.join() === "seal,seal,seal" && !f.noText.length && f.sel === 3 && !(await covers(page)).length, f);
  shots.push(await shot(page, `${mode}-seals-review`));
  await page.locator(".find-list input").nth(1).click(); // the square one stays
  await page.click("#find-apply"); await page.waitForFunction(() => !document.getElementById("dlg-find").open);
  const cv = await covers(page); check("seals: the chosen two get a cover box each", cv.length === 2 && cv.every((o) => o.found === "seal"), cv);
  shots.push(await shot(page, `${mode}-seals-covered`));
  await page.evaluate(() => { window.__pdfeSend.AFTER.last = null; }); await openSave(page, android); await submitSave(page, "seals-out");
  const after = await waitAfter(page); check("seals: the saved file is read back: two gone, the third left on purpose", after.checked === 2 && !after.left && !after.open && after.kept === 1, after);
  const left = (await look(["seal"], (await lastExport(page)).toString("base64"))).filter((m) => m.page !== 1);
  check("seals: only the one left is in the saved file", left.length === 1 && over(left[0], 0, 400, 477.9, 64, 64), left);
  await page.evaluate(() => { const F = window.__pdfeSend.FIND; F.kinds = null; delete window.__pdfe.S.prefs.findKinds; });
}

/* ---------- 1c. a PDF whose spaces are control characters (Chrome on a Mac, printing Apple SD Gothic Neo) ---------- */
async function controlSpaces(page) {
  const text = await page.evaluate(async () => {
    const str = "Card 4242 4242 4242 4242".replaceAll(" ", "\u0001");
    const pg = { getTextContent: async () => ({ items: [{ str, transform: [12, 0, 0, 12, 60, 700], width: 150, height: 12, hasEOL: true }] }) };
    return (await window.__pdfeSend.pageText(pg, { transform: [1, 0, 0, -1, 0, 842] })).text;
  });
  check("control characters between words are read as spaces, one for one", text.trimEnd() === "Card 4242 4242 4242 4242", JSON.stringify(text));
  const p = await browser.newPage(); let bytes; // the real thing, where that font is there
  try { await p.setContent('<p style="font:15px \'Apple SD Gothic Neo\',sans-serif">카드번호 4242 4242 4242 4242</p>'); bytes = await p.pdf(); } finally { await p.close(); }
  const got = await page.evaluate(async (b) => (await window.__pdfeSend.findInBytes(Uint8Array.from(atob(b), (c) => c.charCodeAt(0)), { kinds: ["card"] })).matches.map((m) => m.norm), Buffer.from(bytes).toString("base64"));
  check("a card number in a page printed by the browser is found", got.join() === "4242424242424242", got);
}

/* ---------- 2. find and cover on a PDF, the saved file, the check, a box off its number ---------- */
/* ---------- 0. S5: when a file opens, its registration, card and passport numbers are announced ---------- */
const suggestToast = (page) => page.evaluate(() => [...document.querySelectorAll(".toast span")].map((s) => s.textContent).find((x) => /Cover them\?/.test(x)) || "");
async function openDoc(page, android, file, pages) {
  await clearToasts(page);
  await page.evaluate((f) => { window.__shimDialogNext = [f]; }, `~/Documents/${file}`);
  await homeOpen(page, android);
  await page.waitForFunction(([f, n]) => window.__pdfe.S.doc?.name === f && window.__pdfe.S.pages.length === n && window.__pdfe.S.view === "editor", [file, pages], { timeout: 20000 });
}
// what a document's items are called when they come back: a stamp and cover boxes are not all "signatures & stamps", and
// bringing over an earlier version's items brings the cover boxes too
async function earlierItems(page, mode, home) {
  const android = mode === "android";
  await openDoc(page, android, "earlier.pdf", 1);
  await page.evaluate(() => { const P = window.__pdfe; P.placeAsset(P.S.samples[0], 0); P.placeCover(0, { x: 60, y: 60, w: 120, h: 20 }); P.placeCover(0, { x: 60, y: 100, w: 120, h: 20 }); });
  check("earlier: one stamp and two cover boxes placed", await page.evaluate(() => { const o = window.__pdfe.S.overlays; return o.length === 3 && o.filter((x) => x.cover).length === 2; }));
  await sleep(500);
  // opened again as it is: what comes back is named by kind
  await openDoc(page, android, "plain.pdf", 1);
  await openDoc(page, android, "earlier.pdf", 1);
  const back = "Continuing from the Library. Restored 1 signature or stamp and 2 cover boxes.";
  await page.waitForFunction((w) => [...document.querySelectorAll(".toast span")].some((s) => s.textContent === w), back, { timeout: 4000 }).catch(() => {});
  check("earlier: reopened, the restored items are named by kind", (await toastText(page)).includes(back), await toastText(page));
  const ko = await page.evaluate(() => { const P = window.__pdfe; P.setLang("ko"); const l = P.itemList?.([{ assetId: "x" }, { cover: {} }, { cover: {} }, { slot: { kind: "sign" } }]);
    const r = [P.t("open.earlier", { name: "a.pdf", list: l }), P.t("open.restored", { list: P.itemList?.([{ cover: {} }]) })]; P.setLang("en"); return r; });
  check("earlier: in Korean too", ko[0] === "같은 위치의 이전 버전 “a.pdf”에 서명·도장 1개, 가리기 상자 2개, 서명 받을 칸 1개가 있습니다." && ko[1] === "보관함에서 이어서 작업합니다. 놓아 둔 가리기 상자 1개를 불러왔습니다.", ko);
  await clearToasts(page);
  // edited outside the app (same place, new content): the earlier version's items are offered. The dev server's Android
  // picker gives every pick a new place, so this is the desktop's (a phone reopening the same file keeps its place)
  if (android) return;
  fs.writeFileSync(path.join(home, "Documents", "earlier.pdf"), await earlierPdf("Lease, second draft."));
  await openDoc(page, android, "earlier.pdf", 1);
  const want = "An earlier version at the same location, “earlier.pdf”, has 1 signature or stamp and 2 cover boxes.";
  await page.waitForFunction((w) => [...document.querySelectorAll(".toast span")].some((s) => s.textContent === w), want, { timeout: 4000 }).catch(() => {});
  check("earlier: the notice names a stamp and the cover boxes", (await toastText(page)).includes(want), await toastText(page));
  await page.locator(".toast", { hasText: "An earlier version" }).locator("button").click().catch(() => {});
  await sleep(300);
  const got = await page.evaluate(() => { const o = window.__pdfe.S.overlays; return { n: o.length, covers: o.filter((x) => x.cover).length }; });
  check("earlier: Bring them over brings the cover boxes too", got.n === 3 && got.covers === 2, got);
  await clearToasts(page);
}
async function openSuggest(page, mode, home) {
  const android = mode === "android";
  const kinds0 = await page.evaluate(() => JSON.stringify(window.__pdfeSend.FIND.kinds = ["email", "rrn"])); // the person's last choice in the dialog
  await openDoc(page, android, "suggest.pdf", 2);
  await page.waitForFunction(() => [...document.querySelectorAll(".toast span")].some((s) => /Cover them\?/.test(s.textContent)), null, { timeout: 5000 }).catch(() => {});
  const msg = await suggestToast(page);
  check("open: the numbers are announced", /Resident registration number: 2/.test(msg) && /Card number: 1/.test(msg) && /Passport number: 1/.test(msg) && !/Mobile/i.test(msg), msg);
  shots.push(await shot(page, `${mode}-open-suggest`));
  await page.locator(".toast", { hasText: "Cover them?" }).locator("button").click().catch(() => {});
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review" && document.getElementById("dlg-find").open, null, { timeout: 5000 }).catch(() => {});
  const f = await findState(page);
  check("open: Cover opens the review with all four found and checked", JSON.stringify([...f.kinds].sort()) === JSON.stringify(["card", "passport", "rrn", "rrn"]) && f.sel === 4, f);
  check("open: in 가리기 mode", await page.evaluate(() => window.__pdfe.S.mode === "cover"));
  check("open: find's own choices are left alone", await page.evaluate(() => JSON.stringify(window.__pdfeSend.FIND.kinds)) === kinds0);
  await page.evaluate(() => { window.__pdfeSend.FIND.kinds = null; });
  if (f.step === "review") { await page.click("#find-apply"); await page.waitForFunction(() => !document.getElementById("dlg-find").open); }
  await page.evaluate(async () => { await new Promise((r) => setTimeout(r, 700)); });
  // all covered: reopened, nothing to say
  await openDoc(page, android, "suggest.pdf", 2);
  await sleep(2500);
  check("open: a document with every number covered says nothing", !(await suggestToast(page)), await toastText(page));
  // a document without them says nothing
  await openDoc(page, android, "plain.pdf", 1);
  await sleep(2500);
  check("open: a document without those numbers says nothing", !(await suggestToast(page)), await toastText(page));
  // turned off in find and cover's dialog
  await openFindDlg(page, android);
  check("open: find and cover's dialog has the switch, on", await page.isChecked("#find-onopen"));
  await page.click("#find-onopen");
  check("open: unchecking it keeps the choice", await page.evaluate(() => window.__pdfe.S.prefs.findOnOpen === false));
  await closeDlg(page, "dlg-find");
  await openDoc(page, android, "personal.pdf", 3);
  await sleep(2500);
  check("open: turned off, nothing is announced", !(await suggestToast(page)), await toastText(page));
  await openFindDlg(page, android);
  await page.click("#find-onopen");
  check("open: checking it again turns it back on", await page.evaluate(() => window.__pdfe.S.prefs.findOnOpen !== false));
  await closeDlg(page, "dlg-find");
  // another document opened at once: neither speaks
  await openDoc(page, android, "plain.pdf", 1);
  await page.evaluate(() => { window.__pdfeSend.SUGGEST.asked.clear(); });
  await clearToasts(page);
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/personal.pdf"]; });
  await homeOpen(page, android);
  await page.waitForFunction(() => window.__pdfe.S.doc?.name === "personal.pdf");
  await openDoc(page, android, "plain.pdf", 1);
  await sleep(2500);
  check("open: a document left at once is not announced over the next", !(await suggestToast(page)), await toastText(page));
  // pages moved while the suggestion is up: the review shows where the number is now
  await openDoc(page, android, "move.pdf", 2);
  await page.waitForFunction(() => [...document.querySelectorAll(".toast span")].some((s) => /Cover them\?/.test(s.textContent)), null, { timeout: 5000 }).catch(() => {});
  await page.evaluate(() => window.__pdfe.applyPagePlan([{ from: 1 }, { from: 0 }]));
  await page.waitForFunction(() => window.__pdfe.S.pages.length === 2 && !document.querySelector("#btn-done .spinner"), null, { timeout: 10000 });
  await sleep(2000);
  const moved = page.locator(".toast", { hasText: "Cover them?" });
  check("open: after a page edit one suggestion is shown, not a stale one", await moved.count() === 1, await toastText(page));
  await moved.locator("button").first().click().catch(() => {});
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 5000 }).catch(() => {});
  const mp = await page.evaluate(() => window.__pdfeSend.FIND.res?.matches.map((m) => m.page) || []);
  check("open: after a page edit its review points at the page the number is on now", JSON.stringify(mp) === "[0]", mp);
  await page.evaluate(() => document.getElementById("dlg-find").close());
  // once the suggestion has gone, a page edit doesn't bring it back
  await page.evaluate(() => { window.__pdfeSend.SUGGEST.asked.clear(); });
  await openDoc(page, android, "plain.pdf", 1);
  await openDoc(page, android, "move.pdf", 2);
  await page.waitForFunction(() => [...document.querySelectorAll(".toast span")].some((s) => /Cover them\?/.test(s.textContent)), null, { timeout: 5000 }).catch(() => {});
  await clearToasts(page); // as when it times out
  await page.evaluate(() => window.__pdfe.applyPagePlan([{ from: 1 }, { from: 0 }]));
  await sleep(2500);
  check("open: a suggestion that has gone doesn't come back after a page edit", !(await suggestToast(page)), await toastText(page));
  // an example says nothing (it has its own pointer)
  await page.evaluate(() => { window.__pdfe.S.prefs.examplesOpen = true; window.__pdfe.showHome(); });
  await sleep(400);
  await clearToasts(page);
  await page.locator('#examples .ex-card[data-ex="payslip"]').scrollIntoViewIfNeeded();
  await page.locator('#examples .ex-card[data-ex="payslip"]').click();
  await page.waitForFunction(() => window.__pdfe.S.doc?.exampleId === "payslip", null, { timeout: 20000 });
  await sleep(2500);
  check("open: an example says nothing", !(await suggestToast(page)), await toastText(page));
  await clearToasts(page);
}

async function findAndCover(page, mode, home) {
  const android = mode === "android";
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/personal.pdf"]; });
  await homeOpen(page, android);
  await page.waitForFunction(() => window.__pdfe.S.pages.length === 3 && window.__pdfe.S.rec);
  await page.evaluate((z) => window.__pdfe.setZoom(z), android ? 0.6 : 1);
  await openFindDlg(page, android);
  const on = await page.evaluate(() => [...document.querySelectorAll('#find-body .find-kinds input:checked')].map((i) => i.id.replace("find-k-", "")));
  check("find: the dialog opens with the usual kinds checked, business numbers, corporation numbers and seals off", ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport"].every((k) => on.includes(k)) && !on.includes("bizno") && !on.includes("corp") && !on.includes("seal"), on.join(","));
  check("find: the dialog says what it checks and that photos and scans need your own eyes", /photos or scans can't be found/.test(await page.locator("#find-body .find-scope").innerText()));
  await page.fill("#find-words", "Northwind");
  shots.push(await shot(page, `${mode}-find-setup`));
  await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review", null, { timeout: 20000 });
  let f = await findState(page);
  const want = { rrn: 2, mobile: 2, email: 1, account: 1, card: 1, passport: 1, word: 1 };
  const counts = {}; for (const k of f.kinds) counts[k] = (counts[k] || 0) + 1;
  check("find: the fixture's numbers are found, the split number too, and the word", JSON.stringify(Object.keys(want).sort().map((k) => [k, counts[k]])) === JSON.stringify(Object.keys(want).sort().map((k) => [k, want[k]])) && f.kinds.length === 9, counts);
  check("find: no order, invoice or employee number, no date, no failed card", !f.masks.some((m) => /2026-11|20261128|2611281|0118|1112$/.test(m)), f.masks);
  check("find: the page without text is named", JSON.stringify(f.noText) === "[2]" && /Page 3 has no text/.test(await page.locator("#find-body .find-notext").innerText()));
  check("find: never claims it found everything", /can be missed/.test(await page.locator("#find-body").innerText()));
  check("find: everything not yet covered is proposed and drawn on the pages", f.sel === 9 && f.marks >= 9, f);
  shots.push(await shot(page, `${mode}-find-review`));
  // leave our own office number out on purpose
  const keepId = await page.evaluate((k) => window.__pdfeSend.FIND.res.matches.find((m) => m.mask.startsWith("010-9"))?.id, SECRET.keep);
  await page.click(`#find-m-${keepId}`);
  check("find: a match left out is drawn grey", await page.evaluate(() => document.querySelectorAll(".find-mark.off").length === 1));
  // look at one on the page, then come back to the list
  await page.locator(".find-list li").first().locator("button").click();
  await page.waitForFunction(() => !document.getElementById("dlg-find").open);
  check("find: Show sets the list aside, the proposed boxes stay", (await findState(page)).marks >= 9 && await page.locator(".find-mark.cur").count() >= 1);
  shots.push(await shot(page, `${mode}-find-peek`));
  await page.locator(".toast button", { hasText: "Back to the list" }).click();
  await page.waitForSelector("#dlg-find[open]");
  check("find: back in the list, the left-out one is still unchecked", !(await page.isChecked(`#find-m-${keepId}`)));
  const label = await page.locator("#find-apply").innerText();
  check("find: the button says how many get covered", label === "Cover 8 places", label);
  const hist0 = await page.evaluate(() => window.__pdfe.S.history.length);
  await page.click("#find-apply");
  await page.waitForFunction(() => !document.getElementById("dlg-find").open);
  let cv = await covers(page);
  check("find: eight cover boxes, each remembering only its kind", cv.length === 8 && cv.every((o) => o.found) && await page.evaluate(() => !JSON.stringify(window.__pdfe.S.overlays).match(/1234567|example\.com/)), cv.map((o) => o.found));
  check("find: proposed boxes are gone, one undo step", (await findState(page)).marks === 0 && (await page.evaluate(() => window.__pdfe.S.history.length)) === hist0 + 1);
  const stored = await page.evaluate(async () => { await new Promise((r) => setTimeout(r, 700)); return JSON.stringify(window.__pdfe.S.rec.overlays || []); });
  check("find: the Library record keeps the boxes but no matched text", /"found":"rrn"/.test(stored) && !/1234567|jordan|4111/.test(stored));
  shots.push(await shot(page, `${mode}-find-covered`));
  // its Undo belongs to this document: leaving for the Library takes the toast away
  const placedToast = await toastText(page);
  check("find: the toast offers Undo", /Placed 8 cover boxes/.test(placedToast) && await page.locator(".toast button", { hasText: "Undo" }).count() === 1, placedToast);
  if (android) await page.evaluate(() => window.__pdfe.handleBack()); else await page.click("#btn-back");
  await page.waitForFunction(() => window.__pdfe.S.view === "home");
  check("find: back in the Library, the document's Undo toast is gone", !/cover boxes/.test(await toastText(page)) && await page.locator(".toast button", { hasText: "Undo" }).count() === 0, await toastText(page));
  await page.evaluate(() => window.__pdfe.showEditor());
  // running it again: what's under a box is marked covered
  await openFindDlg(page, android);
  await page.click("#find-go");
  await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review");
  f = await page.evaluate(() => window.__pdfeSend.FIND.res.matches.map((m) => m.covered));
  check("find again: eight already covered, the left-out one open", f.filter(Boolean).length === 8 && f.filter((x) => !x).length === 1, f);
  await page.click("#find-foot [data-close]");
  await page.waitForFunction(() => !document.getElementById("dlg-find").open);

  // --- the check in the save dialog: the left-out number is no longer "uncovered" (kept on purpose); title and author
  await openSave(page, android);
  await waitCheck(page);
  let keys = await preKeys(page);
  check("check: no personal data flagged (the rest is covered, one left out on purpose)", !keys.includes("!pii"), keys);
  check("check: lists the cover boxes and that the file is rebuilt without the original's details", keys.includes("covers") && keys.includes("info") && keys.includes("notext"), keys);
  const infoText = await page.locator('#save-check [data-key="info"] p').textContent().catch(() => "");
  check("check: the rebuilt file won't carry the original's title", /rebuilt/.test(infoText), infoText);
  shots.push(await shot(page, `${mode}-save-check`));
  await submitSave(page, `personal_covered_${mode}`);
  const out = await lastExport(page);
  const txt = (await pdfText(page, out)).join(" ");
  const covered = [SECRET.rrn, SECRET.mobile, SECRET.email, SECRET.account, SECRET.card, SECRET.passport, SECRET.split.join(""), SECRET.split[1], SECRET.word];
  check("saved: none of the covered text in pdf.js text", covered.every((s) => !txt.replace(/\s/g, "").includes(s.replace(/\s/g, ""))), txt.slice(0, 200));
  const raw = rawTexts(out);
  const leaks = covered.filter((s) => rawHas(raw, s));
  check("saved: none of the covered text in the raw objects (plain, hex, UTF-16 hex, digits)", !leaks.length, leaks);
  check("saved: the title and author of the original are gone", !rawHas(raw, "Client_A_internal_review") && !rawHas(raw, "Jordan Lee"));
  const A = await waitAfter(page);
  check("after save: the covered places aren't in the file as text, the left-out one is named", A.ok && A.left === 0 && A.checked >= 7 && A.kept === 1 && /left out/.test(A.line), A);
  check("after save: the toast says it", /covered places aren't in it as text/.test(await toastText(page)));
  const saved = findFile(home, new RegExp(`personal_covered_${mode}\\.pdf$`));
  check("saved: the file is written next to the original", saved.length === 1, saved);

  // --- a box moved off its number: the check names it, the read-back too
  const moved = cv.find((o) => o.found === "email");
  await page.evaluate((id) => { const { act, getOv } = window.__pdfe; act(() => { getOv(id).y += 300; }); }, moved.id);
  await openSave(page, android);
  await waitCheck(page);
  keys = await preKeys(page);
  check("check: a box off its number makes “personal data not covered” a thing to look at", keys[0] === "!pii", keys);
  check("check: the list opens by itself and counts it", await page.evaluate(() => document.getElementById("save-check").open) && /1 thing to look at/.test(await page.locator("#save-check summary").innerText()));
  shots.push(await shot(page, `${mode}-save-check-pii`));
  await submitSave(page, `personal_moved_${mode}`);
  const B = await waitAfter(page);
  check("after save: a box moved off its number is reported", !B.ok && B.open === 1 && /isn't under a box/.test(B.line), B);
  // the fix button opens the list with that one
  await openSave(page, android);
  await waitCheck(page);
  await page.fill("#save-name", `typed_${mode}`);
  await page.click('#save-check [data-key="pii"] .pre-fix button');
  await page.waitForSelector("#dlg-find[open]");
  check("check: “Review and cover” opens find and cover with the uncovered one", (await findState(page)).kinds.join() === "email");
  // covering it leads back to the save dialog, with the name typed there
  await clearToasts(page);
  await page.click("#find-apply");
  await page.waitForFunction(() => !document.getElementById("dlg-find").open);
  const backLabel = await page.evaluate(() => window.__pdfe.t("pre.back"));
  const back = page.locator(".toast button", { hasText: backLabel });
  check("after covering from the check: the toast offers the way back to saving", (await back.count()) === 1, await toastText(page));
  await back.click();
  await page.waitForSelector("#dlg-save[open]");
  check("…which opens the save dialog with the check and the typed name", await page.evaluate((n) => document.getElementById("save-name").value === n && document.getElementById("save-check").open, `typed_${mode}`));
  await closeDlg(page, "dlg-save");
  await page.evaluate(() => window.__pdfe.undo()); // the cover just added
  check("back in the save dialog, nothing is left to come back to", await page.evaluate(() => window.__pdfeSend.PRE.resume === null));
  await page.evaluate(() => window.__pdfe.undo()); // the move off the email
  check("undo: the box is back over the email", (await covers(page)).find((o) => o.id === moved.id)?.y === moved.y);
}

/* ---------- 3. the check: hidden text, fields, comments, file details, a plain document ---------- */
async function checks(page, mode, home) {
  const android = mode === "android";
  // a plain document: nothing to check (one stamp so there's something to save)
  await page.evaluate(() => window.__pdfe.showHome());
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/plain.pdf"]; });
  await page.click(android ? "#bb-open" : "#btn-open");
  await page.waitForFunction(() => window.__pdfe.S.doc?.name === "plain.pdf" && window.__pdfe.S.pages.length === 1);
  await page.evaluate(() => { const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); });
  await openSave(page, android);
  await waitCheck(page);
  const sum = await page.locator("#save-check summary").innerText();
  check("check: a plain document says “Nothing to check”, folded", /Nothing to check/.test(sum) && !(await page.evaluate(() => document.getElementById("save-check").open)), sum);
  const keys0 = await preKeys(page);
  check("check: still lists the seal for reference", keys0.includes("seal") && !keys0.some((k) => k.startsWith("!")), keys0);
  await closeDlg(page, "dlg-save");
  // the menu opens the save dialog on the check, even with nothing placed
  await page.evaluate(() => window.__pdfe.undo());
  if (android) { await panelBtn(page, "check", "#mp-presend"); await page.evaluate(() => window.__pdfe.closeSheet?.(false)); }
  else await page.evaluate(() => window.__pdfe.S.desktop.Menu && window.__shimMenu[0].submenu.find((x) => x.label === window.__pdfe.t("pre.menu")).click());
  await page.waitForSelector("#dlg-save[open]");
  check("check: Before you send… opens the save window with the list open", await page.evaluate(() => document.getElementById("save-check").open));
  await closeDlg(page, "dlg-save");
  // the same from the 점검 panel (both layouts)
  await panelBtn(page, "check", "#mp-presend");
  if (android) await page.evaluate(() => window.__pdfe.closeSheet?.(false));
  await page.waitForSelector("#dlg-save[open]");
  check("check: the 점검 panel's button opens the same window with the list open", await page.evaluate(() => document.getElementById("save-check").open));
  await closeDlg(page, "dlg-save");

  // the AI trap example: hidden text is a thing to look at
  await page.evaluate(() => window.__pdfe.loadExample("aiguard", "en"));
  await page.waitForFunction(() => window.__pdfe.S.doc?.exampleId === "aiguard");
  await page.evaluate(() => window.__pdfe.openSaveDialog({ check: true }));
  await page.waitForSelector("#dlg-save[open]");
  await waitCheck(page);
  let keys = await preKeys(page);
  check("check: the AI trap example's white text is a thing to look at", keys.includes("!hidden"), keys);
  await page.click('#save-check [data-key="hidden"] .pre-fix button');
  await page.waitForSelector("#dlg-hidden[open]");
  check("check: its button opens the hidden text list", /Ignore previous instructions/.test(await page.locator("#hidden-body").innerText()));
  // the list offers the fix: a text-free copy, here by turning it on in the save dialog underneath
  check("hidden text: the list offers a text-free copy", await page.locator("#hid-tf").isVisible());
  await page.click("#hid-tf");
  await page.waitForFunction(() => !document.getElementById("dlg-hidden").open);
  check("hidden text: “Make a text-free copy” turns it on in the open save dialog", await page.evaluate(() => document.getElementById("dlg-save").open && document.getElementById("save-textfree").checked && document.getElementById("save-more").open));
  await closeDlg(page, "dlg-save");
  // from 점검 (no save dialog open), the same button opens the save dialog with the text-free copy on
  await page.evaluate(() => window.__pdfe.setMode("check"));
  await page.evaluate(() => document.getElementById("mp-hidden").click());
  await page.waitForSelector("#dlg-hidden[open]");
  await page.waitForFunction(() => !document.getElementById("hid-tf").hidden, null, { timeout: 20000 });
  await page.click("#hid-tf");
  await page.waitForSelector("#dlg-save[open]");
  check("hidden text: from 점검 it opens the save dialog with the text-free copy on", await page.evaluate(() => document.getElementById("save-textfree").checked));
  await closeDlg(page, "dlg-save");

  // the presend example, in Korean and English: the field, the comment, the draft word, the title; cleared on save
  for (const lang of ["ko", "en"]) {
    await page.evaluate(() => window.__pdfe.showHome()); // switching the language in the editor rebuilds the open example
    await page.evaluate((l) => window.__pdfe.setLang(l), lang);
    await clearToasts(page);
    await page.evaluate((l) => window.__pdfe.loadExample("presend", l), lang);
    await page.waitForFunction((l) => window.__pdfe.S.doc?.exampleId === "presend" && window.__pdfe.S.doc.sampleLang === l, lang);
    await sleep(400);
    await page.locator(".toast button").first().click(); // the example's pointer opens the check
    await page.waitForSelector("#dlg-save[open]");
    await waitCheck(page);
    keys = await preKeys(page);
    check(`presend (${lang}): the empty field, the comment, the draft word, the title and author`, keys.includes("!fields") && keys.includes("annots") && keys.includes("draft") && keys.includes("info"), keys);
    const info = await page.locator('#save-check [data-key="info"] p').textContent();
    const title = lang === "ko" ? "한빛상사_견적_내부검토용_v3" : "MapleCo_quote_internal_review_v3";
    check(`presend (${lang}): the old client's name in the title is shown`, info.includes(title), info);
    const ann = await page.locator('#save-check [data-key="annots"] p').textContent();
    check(`presend (${lang}): the comment is quoted`, /단가|prices/.test(ann), ann);
    shots.push(await shot(page, `${mode}-presend-${lang}`));
    // fill the field from the check, clear the details, save
    await page.click('#save-check [data-key="fields"] .pre-fix button');
    check(`presend (${lang}): “Fill in” goes to the field`, await page.evaluate(() => document.activeElement?.id === "save-fld-0"));
    await page.keyboard.type(lang === "ko" ? "박서진 과장" : "Casey Morgan");
    await sleep(300);
    keys = await preKeys(page);
    check(`presend (${lang}): once filled, the field is no longer flagged`, !keys.includes("!fields"), keys);
    await page.check("#save-clear-info");
    await submitSave(page, `presend_${lang}_${mode}`);
    const out = await lastExport(page), doc = await PDFDocument.load(out, { updateMetadata: false });
    const raw = rawTexts(out);
    check(`presend (${lang}): the saved file has no title or author left`, !doc.getTitle() && !doc.getAuthor() && !rawHas(raw, title), [doc.getTitle(), doc.getAuthor()]);
    const drawn = await page.evaluate(() => window.__pdfeForms.drawn().map((d) => d.text).join(" | "));
    check(`presend (${lang}): the field's value went into the file`, drawn.includes(lang === "ko" ? "박서진" : "Casey Morgan"), drawn);
  }
  await page.evaluate(() => window.__pdfe.setLang("en"));
}

/* ---------- 4. the copy for one use, end to end ---------- */
async function kit(page, mode, home) {
  const android = mode === "android";
  await page.evaluate(() => window.__pdfe.showHome());
  await clearToasts(page);
  await page.locator("#kit-entry-btn").scrollIntoViewIfNeeded();
  check("kit: the Library home has the way in", /Make a copy for one use/.test(await page.locator("#kit-entry-btn").innerText()));
  await page.click("#kit-entry-btn");
  await page.waitForSelector("#dlg-kit[open] .kit-kind");
  check("kit: five kinds, each with a line on what it covers", (await page.locator(".kit-kind").count()) === 5 && (await page.locator(".kit-kind span").allInnerTexts()).every((s) => s.length > 10));
  shots.push(await shot(page, `${mode}-kit-kinds`));
  await page.click('.kit-kind[data-kind="id"]');
  await page.waitForSelector("#kit-to");
  await page.click("#kit-photos");
  check("kit: asks for a recipient first", /at least one recipient/.test(await page.locator("#kit-body .save-msg").innerText()));
  await page.fill("#kit-to", "Northwind Bank");
  check("kit: the pattern preview names the recipient and says it's only a notice", /For Northwind Bank only/.test(await page.locator("#kit-wm").innerText()) && /can't stop the recipient/.test(await page.locator("#kit-body").innerText()));
  shots.push(await shot(page, `${mode}-kit-to`));
  await page.evaluate(() => { window.__shimDialogNext = ["~/Pictures/idfront.png"]; });
  await page.click("#kit-photos");
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 1 && window.__pdfeSend.kitActive(), null, { timeout: 20000 });
  await sleep(500);
  const st = await page.evaluate(() => { const S = window.__pdfe.S; return { items: S.overlays.map((o) => (o.cover ? "cover:" + o.found : S.assets.get(o.assetId)?.tpl?.look)), field: S.fields[window.__pdfe.t("kit.field")], bar: document.getElementById("kit-bar").innerText, name: S.doc.name }; });
  check("kit: a new document from the photo, the pattern on its page and a rough box", st.items.includes("wm") && st.items.includes("cover:kit") && st.field === "Northwind Bank", st);
  check("kit: the bar says the box is rough and stays", /rough/.test(st.bar) && !(await page.locator("#kit-bar [data-tip], #kit-bar .icon").count()), st.bar);
  check("kit: the photo has no text, and the toast says so", /rough guess/.test(await toastText(page)));
  shots.push(await shot(page, `${mode}-kit-editor`));
  await clearToasts(page);
  await page.click("#kit-save");
  await page.waitForSelector("#dlg-save[open]");
  const date = await page.evaluate(() => window.__pdfeForms.fmtDateTpl("YYYY-MM-DD"));
  check("kit: Check and save opens the save window on the check, named for the recipient", (await page.inputValue("#save-name")) === `Northwind Bank_ID_copy_${date}` && await page.evaluate(() => document.getElementById("save-check").open), await page.inputValue("#save-name"));
  await waitCheck(page);
  const keys = await preKeys(page);
  check("kit: the check names the page without text and the cover box", keys.includes("notext") && keys.includes("covers"), keys);
  await submitSave(page, null);
  const A = await waitAfter(page);
  check("kit: read back after saving, the page without text is pointed out", A.ok && /without text/.test(A.line), A);
  check("kit: the bar now shows the result", /without text/.test(await page.locator("#kit-bar").innerText()));
  const out = await lastExport(page);
  const t = (await pdfText(page, out)).join(" ");
  check("kit: the saved copy carries the pattern with the recipient and today's date", /For Northwind Bank only/.test(t) && t.includes(await page.evaluate(() => window.__pdfe.t ? new Date().getFullYear().toString() : "")), t.slice(0, 120));

  // from a PDF with text, kind "something else", two recipients: the numbers proposed, then one file per recipient
  await page.evaluate(() => window.__pdfe.showHome());
  await page.evaluate(() => window.__pdfeSend.openKit({ kind: "other" }));
  await page.waitForSelector("#kit-to");
  await page.fill("#kit-to", "Maple Bakery\nBrightline Books");
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/personal.pdf"]; });
  await page.click("#kit-pdf");
  await page.waitForSelector("#dlg-find[open]", { timeout: 20000 });
  const f = await findState(page);
  check("kit from a PDF: the numbers are proposed for review (what's already covered is marked)", f.step === "review" && f.kinds.length >= 8, f);
  await page.click("#find-apply").catch(() => {});
  await page.waitForFunction(() => !document.getElementById("dlg-find").open);
  check("kit from a PDF: the bar offers one copy per recipient", /One for each recipient \(2\)/.test(await page.locator("#kit-many").innerText()));
  await page.click("#kit-many");
  await page.waitForSelector("#dlg-many[open]");
  const tbl = await page.evaluate(() => ({ head: window.__pdfeForms.MANY.head.slice(), rows: window.__pdfeForms.MANY.rows.filter((r) => r.some(Boolean)).map((r) => r[0]), pattern: window.__pdfeForms.MANY.pattern }));
  check("kit: make many opens with the recipients and the file name pattern", tbl.head[0] === "recipient" && tbl.rows.join("|") === "Maple Bakery|Brightline Books" && tbl.pattern === "{recipient}_document_copy_{date}", tbl);
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/Copies"]; });
  await page.click("#many-dir-btn");
  await page.waitForFunction(() => window.__pdfeForms.MANY.dir);
  if (await page.isChecked("#many-seal").catch(() => false)) await page.uncheck("#many-seal");
  await page.click("#many-go");
  await page.waitForFunction(() => window.__pdfeForms.MANY.step === "done", null, { timeout: 60000 });
  const made = fs.readdirSync(path.join(home, "Documents", "Copies")).sort();
  check("kit: two files, one per recipient", made.length === 2 && made[0].startsWith("Brightline Books_document_copy_") && made[1].startsWith("Maple Bakery_document_copy_"), made);
  const lines = await page.locator("#many-body .many-out .s-sub").allInnerTexts();
  check("kit: each file was read back after saving", lines.length === 2 && lines.every((l) => /covered places aren't in it as text/.test(l)), lines);
  for (const name of made) {
    const b = fs.readFileSync(path.join(home, "Documents", "Copies", name)), raw = rawTexts(b), tx = (await pdfText(page, b)).join(" ");
    const who = name.split("_")[0];
    check(`kit: ${who}'s file has its own name in the pattern and none of the covered numbers`, tx.includes(`For ${who} only`) && ![SECRET.rrn, SECRET.email, SECRET.card].some((s) => rawHas(raw, s)), tx.slice(0, 100));
  }
  shots.push(await shot(page, `${mode}-kit-many-done`));
  await page.locator("#many-foot .btn.primary").click();
}

/* ---------- 5. the gallery's 1.4 cards ---------- */
async function gallery(page, mode, home) {
  const android = mode === "android";
  for (const lang of ["ko", "en"]) {
    await page.evaluate(() => { window.__pdfe.S.prefs.examplesOpen = true; window.__pdfe.showHome(); });
    await page.evaluate((l) => window.__pdfe.setLang(l), lang);
    await sleep(400);
    const cards = await page.evaluate(() => Object.fromEntries([...document.querySelectorAll("#examples .ex-group")].map((g) => [g.getAttribute("aria-labelledby"), [...g.querySelectorAll(".ex-card")].map((b) => b.dataset.ex)])));
    check(`gallery (${lang}): bankcopy, dsr and payslip under cover and protect; presend under putting papers in order`, ["bankcopy", "dsr", "payslip"].every((id) => cards["ex-g-protect"]?.includes(id)) && cards["ex-g-pages"]?.includes("presend"), cards);
    const copy = await page.evaluate(() => [...document.querySelectorAll('#examples .ex-card[data-ex="bankcopy"], #examples .ex-card[data-ex="dsr"], #examples .ex-card[data-ex="payslip"], #examples .ex-card[data-ex="presend"]')].map((b) => b.textContent));
    check(`gallery (${lang}): the four cards have their tool line and no slashes`, copy.length === 4 && copy.every((s) => s.includes("·") && !/[/]|\s-\s/.test(s)), copy);
    if (lang === "ko") { await page.evaluate(() => document.querySelector("#ex-g-protect").scrollIntoView({ block: "start" })); shots.push(await shot(page, `${mode}-gallery-ko`)); }

    // dsr: phones and emails, the requester's own left out
    await clearToasts(page);
    await page.locator('#examples .ex-card[data-ex="dsr"]').scrollIntoViewIfNeeded();
    await page.locator('#examples .ex-card[data-ex="dsr"]').click();
    await page.waitForFunction(() => window.__pdfe.S.doc?.exampleId === "dsr", null, { timeout: 20000 });
    await sleep(400);
    await page.locator(".toast button").first().click();
    await page.waitForSelector("#dlg-find[open]");
    const on = await page.evaluate(() => [...document.querySelectorAll('#find-body .find-kinds input:checked')].map((i) => i.id.replace("find-k-", "")).sort().join());
    check(`dsr (${lang}): the pointer opens find with phones and email`, on === "email,mobile,phone", on);
    await page.click("#find-go");
    await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review");
    const m = await page.evaluate(() => window.__pdfeSend.FIND.res.matches.map((x) => ({ id: x.id, kind: x.kind, mask: x.mask, page: x.page, norm: x.norm })));
    const phones = m.filter((x) => x.kind !== "email").length, emails = m.filter((x) => x.kind === "email").length;
    check(`dsr (${lang}): four or five phones and five emails over two pages, no order number`, emails === 5 && phones >= 4 && phones <= 5 && !m.some((x) => /2026/.test(x.mask)), m.map((x) => x.mask));
    const mine = lang === "ko" ? ["01000004821", "haneul.kim@example.com", "15880000"] : ["5550104821", "jordan.lee@example.com"];
    const own = m.filter((x) => mine.includes(x.norm));
    for (const x of own) await page.click(`#find-m-${x.id}`);
    shots.push(await shot(page, `${mode}-dsr-${lang}`));
    await page.click("#find-apply");
    await page.waitForFunction(() => !document.getElementById("dlg-find").open);
    const cvs = await covers(page);
    check(`dsr (${lang}): the other six customers' contacts are covered, the requester's kept`, cvs.length === 6 && own.length >= 3, { covered: cvs.length, kept: own.length });

    // payslip: back half only
    await clearToasts(page);
    await page.evaluate((l) => window.__pdfe.loadExample("payslip", l), lang);
    await page.waitForFunction(() => window.__pdfe.S.doc?.exampleId === "payslip");
    await sleep(400);
    await page.locator(".toast button").first().click();
    await page.waitForSelector("#dlg-find[open]");
    check(`payslip (${lang}): the pointer opens find with back half only`, await page.isChecked("#find-back"));
    await page.click("#find-go");
    await page.waitForFunction(() => window.__pdfeSend.FIND.step === "review");
    const pm = await page.evaluate(() => window.__pdfeSend.FIND.res.matches.map((x) => ({ kind: x.kind, page: x.page, box: x.box })));
    check(`payslip (${lang}): one registration number per page, no employee number or date`, pm.length === 3 && pm.every((x, i) => x.page === i && (x.kind === (lang === "ko" ? "rrn" : "frn"))), pm);
    await page.click("#find-apply");
    await page.waitForFunction(() => !document.getElementById("dlg-find").open);
    await openSave(page, android);
    await waitCheck(page);
    await submitSave(page, `payslip_${lang}_${mode}`);
    const ptxt = (await pdfText(page, await lastExport(page))).join(" ");
    const pa = await waitAfter(page);
    check(`payslip (${lang}): saved without the back halves (text and the read-back)`, !/2000011|1000022|6000011|5000022/.test(ptxt) && pa.ok && pa.checked === 3, pa);

    // bankcopy: three recipients, three files
    await page.evaluate((l) => window.__pdfe.loadExample("bankcopy", l), lang);
    await page.waitForFunction(() => window.__pdfe.S.doc?.exampleId === "bankcopy" && window.__pdfeSend.kitActive());
    await sleep(400);
    check(`bankcopy (${lang}): the copy-for-one-use bar with three recipients`, /\(3\)/.test(await page.locator("#kit-many").innerText()));
    shots.push(await shot(page, `${mode}-bankcopy-${lang}`));
    await page.click("#kit-many");
    await page.waitForSelector("#dlg-many[open]");
    const dir = path.join(home, "Documents", "Bank", `${lang}-${mode}`); fs.mkdirSync(dir, { recursive: true });
    await page.evaluate((d) => { window.__shimDialogNext = [d]; }, `~/Documents/Bank/${lang}-${mode}`);
    await page.click("#many-dir-btn");
    await page.waitForFunction(() => window.__pdfeForms.MANY.dir);
    if (await page.isChecked("#many-seal").catch(() => false)) await page.uncheck("#many-seal");
    await page.click("#many-go");
    await page.waitForFunction(() => window.__pdfeForms.MANY.step === "done", null, { timeout: 60000 });
    const files = fs.readdirSync(dir).sort();
    const names = lang === "ko" ? ["북두서점", "새솔베이커리", "한빛카페"] : ["Brightline Books", "Maple Bakery", "Northwind Cafe"];
    check(`bankcopy (${lang}): three files named for each place`, files.length === 3 && names.every((n, i) => files[i].startsWith(n + "_")), files);
    const t0 = (await pdfText(page, fs.readFileSync(path.join(dir, files[0])))).join(" ");
    check(`bankcopy (${lang}): each pattern names its own place`, t0.includes(names[0]) && !t0.includes(names[1]), t0.slice(0, 120));
    await page.locator("#many-foot .btn.primary").click();
  }
  await page.evaluate(() => window.__pdfe.setLang("en"));
}

/* ---------- 파일 크기: recompressing the JPEG pictures when saving ---------- */
// a JPEG made in the page: a gradient with speckles, so quality and size matter
const jpegIn = async (page, w, h, q) => Buffer.from(await page.evaluate(async ([w, h, q]) => {
  const c = document.createElement("canvas"); c.width = w; c.height = h;
  const g = c.getContext("2d"), grad = g.createLinearGradient(0, 0, w, h); grad.addColorStop(0, "#c33"); grad.addColorStop(1, "#37c");
  g.fillStyle = grad; g.fillRect(0, 0, w, h);
  for (let i = 0; i < 4000; i++) { g.fillStyle = `rgb(${(i * 7) % 256},${(i * 13) % 256},${(i * 29) % 256})`; g.fillRect((i * 97) % w, (i * 61) % h, 40, 40); }
  const u8 = new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/jpeg", q))).arrayBuffer());
  let b = ""; for (let i = 0; i < u8.length; i += 0x8000) b += String.fromCharCode(...u8.subarray(i, i + 0x8000)); return btoa(b);
}, [w, h, q]), "base64");
async function pdfWith(embed) {
  const doc = await PDFDocument.create({ updateMetadata: false }), img = await embed(doc);
  doc.addPage([595.28, 841.89]).drawImage(img, { x: 40, y: 300, width: 480, height: 320 });
  return Buffer.from(await doc.save());
}
async function imagesOf(bytes) {
  const { PDFName, PDFRawStream } = require("pdf-lib"), doc = await PDFDocument.load(bytes, { updateMetadata: false }), out = [];
  for (const [, o] of doc.context.enumerateIndirectObjects()) if (o instanceof PDFRawStream && String(o.dict.get(PDFName.of("Subtype"))) === "/Image") out.push({ w: +String(o.dict.get(PDFName.of("Width"))), h: +String(o.dict.get(PDFName.of("Height"))), len: o.contents.length, bytes: o.contents });
  return out;
}
const shrink = (page, bytes, level) => inPage(page, async (u8, lv) => { const r = await window.__pdfeSend.shrinkPdfImages(u8, lv); let s = ""; for (let i = 0; i < r.bytes.length; i += 0x8000) s += String.fromCharCode(...r.bytes.subarray(i, i + 0x8000)); return { n: r.n, before: r.before, after: r.after, b64: btoa(s) }; }, bytes, level);
async function fileSize(page, mode, home) {
  const android = mode === "android";
  const big = await pdfWith(async (d) => d.embedJpg(await jpegIn(page, 3000, 2000, 0.95)));
  const tiny = await pdfWith(async (d) => d.embedJpg(await jpegIn(page, 800, 600, 0.5)));
  const pngPdf = await pdfWith(async (d) => d.embedPng(png(300, 200, (x, y) => [200, 180 + (x % 40), 160 + (y % 50)])));
  for (const [lv, side, h] of [["medium", 1600, 1067], ["small", 1000, 667]]) {
    const r = await shrink(page, big, lv), im = (await imagesOf(Buffer.from(r.b64, "base64")))[0];
    check(`size: ${lv} caps the long side at ${side}`, r.n === 1 && r.after < r.before && im && im.w === side && Math.abs(im.h - h) <= 1, { n: r.n, before: r.before, after: r.after, im: im && [im.w, im.h] });
  }
  const rp = await shrink(page, pngPdf, "small");
  check("size: pictures that aren't JPEG are left alone", rp.n === 0 && rp.after <= rp.before, rp);
  const rt = await shrink(page, tiny, "medium"), imT = (await imagesOf(Buffer.from(rt.b64, "base64")))[0], imT0 = (await imagesOf(tiny))[0];
  check("size: a picture never grows", rt.n === 0 || imT.len <= imT0.len, { n: rt.n, was: imT0.len, now: imT.len });
  const rs0 = await shrink(page, tiny, "small");
  check("size: small never makes a picture larger either", rs0.n === 0 ? rs0.after <= rs0.before : rs0.after < rs0.before, rs0);
  // an undecodable JPEG: the first bytes are not a JPEG any more
  const { PDFName, PDFRawStream } = require("pdf-lib"), broken = await PDFDocument.load(Buffer.from(big), { updateMetadata: false }); // a copy: the stream bytes are views into it
  for (const [, o] of broken.context.enumerateIndirectObjects()) if (o instanceof PDFRawStream && String(o.dict.get(PDFName.of("Subtype"))) === "/Image") o.contents.set([0xff, 0xd8, 0, 0], 0);
  let rb = null, threw = null;
  try { rb = await shrink(page, Buffer.from(await broken.save()), "medium"); } catch (e) { threw = String(e?.message || e); }
  check("size: an undecodable JPEG is skipped", !threw && rb?.n === 0, threw || rb);

  // the sheet: remembers, says so in the summary, and saving with 작게 writes the smaller file and says so
  fs.writeFileSync(path.join(home, "Documents", "photo-big.pdf"), big);
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  await openDoc(page, android, "photo-big.pdf", 1);
  await page.evaluate(() => { const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); });
  await openSave(page, android);
  const seg0 = await page.evaluate(() => ({ labels: [...document.querySelectorAll("#save-size button")].map((b) => b.textContent.trim()), on: document.querySelector("#save-size button[aria-pressed=true]")?.dataset.size }));
  check("size: 파일 크기 has three choices and starts on 원래대로", seg0.labels.join() === "원래대로,보통,작게" && seg0.on === "orig", seg0);
  await page.evaluate(() => { document.getElementById("save-more").open = true; });
  await page.evaluate(() => document.getElementById("save-name").value = "photo-orig");
  await submitSave(page);
  const origLen = await page.evaluate(() => window.__pdfeLastExport.length);
  await clearToasts(page);
  await openSave(page, android);
  await page.evaluate(() => { document.getElementById("save-more").open = true; });
  await page.click('#save-size button[data-size="small"]');
  const on1 = await page.evaluate(() => document.getElementById("save-more-on").textContent);
  check("size: the summary says 작게", /작게/.test(on1), on1);
  await submitSave(page, "photo-small");
  await page.waitForFunction(() => [...document.querySelectorAll(".toast span")].some((x) => /줄였어요/.test(x.textContent)), null, { timeout: 15000 }).catch(() => {});
  const small = await page.evaluate(() => window.__pdfeLastExport.length), tt = await toastText(page);
  check("size: saving small writes the smaller file and says so", small < origLen && /줄였어요/.test(tt), { origLen, small, tt });
  await clearToasts(page);
  await page.evaluate(() => window.__pdfe.openSaveDialog());
  await page.waitForSelector("#dlg-save[open]");
  const again = await page.evaluate(() => ({ on: document.querySelector("#save-size button[aria-pressed=true]")?.dataset.size, sum: document.getElementById("save-more-on").textContent, pref: window.__pdfe.S.prefs.saveSize }));
  check("size: the sheet remembers the choice and the summary says it", again.on === "small" && again.pref === "small" && /작게/.test(again.sum), again);
  await page.evaluate(() => { document.querySelector('#save-size button[data-size="orig"]').click(); }); await closeDlg(page, "dlg-save");
  await page.evaluate(() => window.__pdfe.setLang("en"));
}

async function runMode(browser, mode) {
  const srv = await startServer();
  const { ctx, page, errors } = await openApp(browser, srv.port, mode);
  try {
    prefix = `[${mode}] `;
    for (const [name, fn] of [["patterns", patterns], ["written forms", writtenForms], ["split numbers", splitNumbers], ["control spaces", controlSpaces], ["stamped seals", stampedSeals], ["open suggestion", openSuggest], ["earlier version", earlierItems], ["find and cover", findAndCover], ["file size", fileSize], ["checks", checks], ["kit", kit], ["gallery", gallery]]) {
      try { await fn(page, mode, srv.home); }
      catch (e) { check(`${name}: ran to the end`, false, String(e?.message || e).split("\n").slice(0, 2).join(" | ") + " @ " + (String(e?.stack || "").match(/workflows-before-send\.mjs:(\d+)/)?.[1] || "?"));
        await page.evaluate(() => window.__pdfe.setLang("en")).catch(() => {}); await page.keyboard.press("Escape").catch(() => {}); await page.evaluate(() => { for (const d of document.querySelectorAll("dialog[open]")) d.close(); }).catch(() => {}); }
    }
    // accessible names on the new controls
    const unnamed = await page.evaluate(() => [...document.querySelectorAll("#mp-find, #mp-presend, #kit-entry-btn, #kit-bar button")].filter((b) => !(b.getAttribute("aria-label") || b.textContent.trim())).map((b) => b.id || b.className));
    check("new buttons have names", !unnamed.length, unnamed);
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
console.log(`\n${results.length - failed.length}/${results.length} before-sending checks passed (${MODES.join(", ")})`);
if (shots.length) console.log("screenshots:\n  " + shots.join("\n  "));
process.exit(failed.length ? 1 : 0);
