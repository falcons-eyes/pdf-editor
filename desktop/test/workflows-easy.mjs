// The phone app one step at a time (docs/superpowers/specs/2026-12-22-easy-flow-design.md, part B), driven through
// web/pdf-editor.html with the dev server's Android stand-in. desktop.scanPages, ocrPage and shareFile are stubbed in
// the page, and so is findSignSpots where a test needs places to sign at known spots.
//
//   node test/workflows-easy.mjs [--port 4730] [--only home,next,save,sign,cover,id,switch,looks] [--headed]
//
// Every step's picture goes to test/out/easy/ (Korean, 412 × 915); `looks` walks the steps again at 360 × 740 with
// large text in dark mode, and sideways (740 × 360). Each picture also checks that nothing is cut off.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument, StandardFonts, rgb } from "pdf-lib";
import { startDevServer } from "./support/dev-server.mjs";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const argv = process.argv.slice(2);
const flag = (name, d) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : d; };
const PORT = +flag("--port", 4730);
const ONLY = flag("--only", "")?.split(",").filter(Boolean);
const SHOTS = path.join(DESKTOP, "test", "out", "easy");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0, part = "";
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${part}: ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

/* ---------- fixtures ---------- */
const RRN = "900101-1234567";
async function pdf(title, pages, extra) {
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica), bold = await doc.embedFont(StandardFonts.HelveticaBold);
  doc.setTitle(title);
  for (const lines of pages) {
    const p = doc.addPage([595.28, 841.89]);
    lines.forEach((s, i) => p.drawText(s, { x: 72, y: 760 - i * 30, size: i ? 13 : 20, font: i ? font : bold, color: rgb(0.1, 0.1, 0.12) }));
    extra?.(p);
  }
  return doc.save();
}
async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-easy-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const put = async (name, bytes) => fs.writeFileSync(path.join(home, "Documents", name), await bytes);
  const body = ["This agreement is made between the two parties", "named below, for the services described here.", "The fee is paid within 14 days of the last delivery.", "Either party may end it in writing."];
  await put("계약서.pdf", pdf("contract", [["Service agreement", ...body], ["Signatures", ...body.slice(2), "", "", "Signature: ______________________"]]));
  await put("안내문.pdf", pdf("notice", [["Notice", ...body.slice(0, 2)]]));
  await put("신청서.pdf", pdf("form", [["Application form", "Name  Jordan Lee", `Registration no. ${RRN}`, "Card 4242 4242 4242 4242"], ["Second page", `Registration no. ${RRN}`]]));
  await put("소개서.pdf", pdf("intro", [["About us", ...body.slice(0, 2)]]));
  const blank = await PDFDocument.create(); blank.setTitle("blank"); blank.addPage([595.28, 841.89]); await put("그림뿐.pdf", blank.save());
  fs.writeFileSync(path.join(home, "Documents", "깨진파일.pdf"), "not a pdf");
  return home;
}

/* ---------- the page ---------- */
const LOCAL = {
  "pdf.min.js": path.join(DESKTOP, "node_modules", "pdfjs-dist", "build", "pdf.min.js"),
  "pdf-lib.min.js": path.join(DESKTOP, "node_modules", "pdf-lib", "dist", "pdf-lib.min.js"),
};
function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const base = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  try {
    for (const d of fs.readdirSync(base).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse())
      for (const sub of fs.readdirSync(path.join(base, d))) {
        const p = path.join(base, d, sub, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
        if (fs.existsSync(p)) return p;
      }
  } catch {}
  return undefined;
}
async function openPage(browser, { width = 412, height = 915, dark = false, text = 1, lang = "ko", camera = true, reduced = true, android = true, name = "" } = {}) {
  const home = await makeHome(), port = PORT + openPage.n++;
  const srv = await startDevServer({ root: ROOT, port, home });
  running.add({ srv, home });
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2, isMobile: android, hasTouch: android, locale: lang === "ko" ? "ko-KR" : "en-US", colorScheme: dark ? "dark" : "light", reducedMotion: reduced ? "reduce" : "no-preference" });
  await ctx.route(/^https?:\/\//, (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${port}/`)) return route.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
    return route.abort();
  });
  const page = await ctx.newPage(), errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !/net::ERR_FAILED|Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(`http://localhost:${port}/?desktop=1&standalone=1&sandboxed=1${android ? "&os=android&mobile=1" : ""}`);
  await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length && window.__pdfeScan, null, { timeout: 20000 });
  // Android's text size (WebView textZoom): every font size in the steps grows
  if (text !== 1) await page.evaluate((k) => {
    const walk = (rules) => { for (const r of rules) { if (r.cssRules?.length) walk(r.cssRules); if (/\.fl\b|\.fl-/.test(r.selectorText || "") && r.style.fontSize) r.style.setProperty("font-size", `${parseFloat(r.style.fontSize) * k}px`, r.style.getPropertyPriority("font-size")); } };
    for (const s of document.styleSheets) walk(s.cssRules);
  }, text);
  if (camera) await stub(page);
  const P = { page, ctx, errors, home, name, shots: 0, close: async () => { check(`${name || "page"}: no errors on the page`, !errors.length, errors.slice(0, 3)); await ctx.close(); } };
  return P;
}
openPage.n = 0;
const running = new Set(), stopAll = () => { for (const { srv, home } of running) { srv.kill(); fs.rmSync(home, { recursive: true, force: true }); } running.clear(); };
// the camera: scan(page, { n, card, text }) says what the next one brings; the reader answers with that text
async function stub(page) {
  await page.evaluate(() => {
    const D = window.__pdfe.S.desktop; window.__shared = []; window.__scans = 0; window.__ocrWait = 0;
    window.__scan = ({ n = 1, card = false, lines = [] }) => {
      window.__ocrLines = lines;
      window.__scanNext = Array.from({ length: n }, (_, k) => {
        const c = document.createElement("canvas"); c.width = card ? 1585 : 1240; c.height = card ? 1000 : 1754;
        const g = c.getContext("2d"); g.fillStyle = card ? "#dfe9f3" : "#fbfaf6"; g.fillRect(0, 0, c.width, c.height);
        if (card) { g.fillStyle = "#b9c6d6"; g.fillRect(1120, 180, 340, 440); g.fillStyle = "#44506a"; g.font = "bold 70px sans-serif"; g.fillText("주민등록증", 120, 170); }
        g.fillStyle = "#222"; g.font = "52px monospace";
        lines.forEach((s, i) => g.fillText(s, 120, 330 + i * 120));
        if (!card) { g.fillStyle = "#999"; for (let y = 330 + lines.length * 120; y < 1600; y += 70) g.fillRect(120, y, 700 + ((y * 7 + k * 90) % 300), 14); }
        const u = c.toDataURL("image/jpeg", 0.9);
        return { jpeg: u.slice(u.indexOf(",") + 1), w: c.width, h: c.height };
      });
    };
    window.__scan({});
    D.scanPages = async () => { window.__scans++; return window.__scanNext; };
    window.__pdfeSend.OCR.off = false;
    D.ocrPage = async (png) => {
      const b = await createImageBitmap(new Blob([png], { type: "image/png" }));
      if (b.width <= 64) return { engine: "stub", width: b.width, height: b.height, text: "", boxes: [] };
      if (window.__ocrWait) await new Promise((r) => setTimeout(r, window.__ocrWait));
      const text = window.__ocrLines.join("\n"), boxes = []; let i = 0, x = 0;
      for (const ch of text) {
        if (ch === "\n") { boxes.push(null); i++; x = 0; continue; }
        const k = window.__ocrScale || 1, l = (120 + x * 31.2) * k, t = (285 + i * 120) * k, w = 31.2 * k, h = 60 * k; x++;
        boxes.push([l, t, l + w, t, l + w, t + h, l, t + h]);
      }
      return { engine: "stub", width: b.width, height: b.height, text, boxes };
    };
    D.shareFile = async (p) => { window.__shared.push(p); };
    window.__pdfeScan.sync();
  });
}

/* ---------- reading and driving a step ---------- */
const at = (P) => P.page.evaluate(() => {
  const F = window.__pdfe.FLOW, q = (s) => document.querySelector(s), shown = (n) => n && !n.hidden && n.getClientRects().length ? n.textContent.trim() : null;
  return { step: F.busy ? "busy" : F.step, title: q("#fl-title")?.textContent.replace(/\u00a0/g, " "), sub: q("#fl-sub")?.textContent || "", cta: shown(q("#fl-cta")), off: q("#fl-cta")?.disabled, second: shown(q("#fl-second")), note: shown(q("#fl-note")),
    rows: [...document.querySelectorAll("#fl-main .fl-row .fl-txt > span")].map((n) => n.textContent), sheet: [...document.querySelectorAll(".fl-sheet .fl-row .fl-txt > span")].map((n) => n.textContent), sheetTitle: q("#fl-sheet-title")?.textContent || null };
});
const until = (P, step, ms = 15000) => P.page.waitForFunction((s) => { const F = window.__pdfe.FLOW; return !F.busy && F.step === s && !F.acting; }, step, { timeout: ms }).catch(async () => { throw new Error(`waited for ${step}, at ${JSON.stringify(await at(P))}`); });
const cta = (P) => P.page.tap("#fl-cta"), second = (P) => P.page.tap("#fl-second");
const row = (P, label) => P.page.locator(".fl-sheet .fl-row, #fl-main .fl-row").filter({ hasText: label }).last().tap();
const back = async (P) => { const r = await P.page.evaluate(() => window.__pdfe.handleBack()); await sleep(60); return r; };
const pick = (P, name) => P.page.evaluate((n) => { window.__shimDialogNext = n ? [`~/Documents/${n}`] : null; }, name);
// a PDF opened from another app: on the next-step screen, looked at
const share = async (P, name) => {
  await P.page.evaluate((n) => { window.__was = window.__pdfe.FLOW.d; window.__shimOpenFile(`~/Documents/${n}`); }, name);
  await P.page.waitForFunction((n) => { const { FLOW, S } = window.__pdfe; return S.doc?.name === n && FLOW.d !== window.__was && FLOW.step === "next" && FLOW.d.looked; }, name, { timeout: 15000 });
};
const looked = (P) => P.page.waitForFunction(() => { const F = window.__pdfe.FLOW; return !F.busy && F.step === "next" && F.d.looked; });
const items = (P) => P.page.evaluate(() => window.__pdfe.S.overlays.map((o) => ({ id: o.id, page: o.page, x: o.x, y: o.y, w: o.w, h: o.h, cover: !!o.cover, gan: !!o.gan, kind: window.__pdfe.S.assets.get(o.assetId)?.kind || null, tpl: window.__pdfe.S.assets.get(o.assetId)?.tpl?.look || null })));
// a saved signature or stamp, as the Library keeps them
const addAsset = (P, kind, name) => P.page.evaluate(async ([kind, name]) => {
  const c = document.createElement("canvas"); c.width = kind === "seal" ? 240 : 420; c.height = kind === "seal" ? 240 : 160;
  const g = c.getContext("2d"); g.strokeStyle = g.fillStyle = kind === "seal" ? "#c62a22" : "#1d3fb8"; g.lineWidth = 9;
  if (kind === "seal") { g.beginPath(); g.arc(120, 120, 108, 0, 7); g.stroke(); g.font = "bold 78px serif"; g.textAlign = "center"; g.fillText("홍길", 120, 112); g.fillText("동인", 120, 192); }
  else { g.beginPath(); g.moveTo(20, 110); g.bezierCurveTo(90, 0, 120, 190, 190, 70); g.bezierCurveTo(230, 20, 260, 150, 400, 60); g.stroke(); }
  const a = await window.__pdfe.makeAssetFromSource(c.toDataURL(), { kind, name }); await window.__pdfe.addToLibrary(a); return a.id;
}, [kind, name]);
async function shot(P, name) {
  await sleep(120);
  const bad = await P.page.evaluate(() => {
    const out = [], W = innerWidth, H = innerHeight, box = document.querySelector("#flow");
    if (box.hidden) return out;
    if (box.scrollWidth > box.clientWidth + 1) out.push("the step is wider than the screen");
    const m = document.querySelector("#fl-main"); if (m.scrollWidth > m.clientWidth + 1) out.push("the content scrolls sideways");
    for (const n of box.querySelectorAll("button, h1, h2, p, input, .fl-row span")) {
      const r = n.getBoundingClientRect(); if (!r.width || n.hidden || n.closest("[hidden]")) continue;
      const what = `${n.id || n.className || n.tagName}: ${n.textContent.slice(0, 30)}`;
      if (r.left < -1 || r.right > W + 1) out.push(`off the side: ${what}`);
      if (!n.closest("#fl-main, .fl-sheet") && (r.top < -1 || r.bottom > H + 1)) out.push(`off the end: ${what}`);
      if (n.tagName === "BUTTON" && !document.querySelector(".fl-veil") && (r.height < 43.5 || r.width < 43.5)) out.push(`small to tap (${Math.round(r.width)}×${Math.round(r.height)}): ${what}`);
      if (n.scrollWidth > n.clientWidth + 1 && n.clientWidth && getComputedStyle(n).textOverflow !== "ellipsis" && getComputedStyle(n).display !== "inline" && n.tagName !== "INPUT") out.push(`cut off: ${what}`);
    }
    return out;
  });
  await P.page.screenshot({ path: path.join(SHOTS, `${P.name ? P.name + "-" : ""}${name}.png`) });
  if (bad.length || P.name) check(`${P.name ? P.name + ", " : ""}${name}: nothing cut off or too small to tap`, !bad.length, bad.slice(0, 4));
}
// what a saved file says and shows, read back from disk in the page with the app's own reader
const saved = (P, file) => P.page.evaluate(async (f) => {
  const b = new Uint8Array(await window.__pdfe.S.fs.readFile(f));
  const r = await window.__pdfeSend.findInBytes(b, { kinds: ["rrn", "frn", "card"], back: false, words: [] });
  return { pages: r.pages, text: r.text.join("\n"), found: r.matches.length, bytes: b.length };
}, file);
const lastSave = (P) => P.page.evaluate(() => window.__pdfe.S.rec?.export?.path || null);

const PARTS = {};
/* ---------- B1, B2: the first screen ---------- */
PARTS.home = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  let v = await at(P);
  check("starts on 무엇을 할까요?", v.title === "무엇을 할까요?", v);
  check("the wide button is 종이 찍기", v.cta === "종이 찍기" && !v.second, v);
  check("four rows, one line each", JSON.stringify(v.rows) === JSON.stringify(["PDF 열기", "서명·도장 넣기", "번호 가리기", "신분증 사본 만들기"]), v.rows);
  check("the question has the focus, the page below is inert", await P.page.evaluate(() => document.activeElement?.id === "fl-title" && document.getElementById("app").inert));
  check("no document yet: a way to the examples", (await P.page.textContent("#fl-all")) === "예시로 해 보기");
  await shot(P, "01-home-first");
  check("Back on the first screen lets Android leave", (await back(P)) === false);
  await pick(P, null); await row(P, "PDF 열기"); await sleep(150);
  v = await at(P);
  check("a cancelled picker changes nothing", v.step === "home" && !v.note && (await P.page.evaluate(() => window.__pdfe.FLOW.next)) === null, v);
  await pick(P, "깨진파일.pdf"); await row(P, "PDF 열기");
  await P.page.waitForSelector("#fl-note:not([hidden])");
  v = await at(P);
  check("a file that can't be opened says so above the button", v.step === "home" && v.note.length > 5, v);
  await shot(P, "02-home-error");
  for (const f of ["안내문.pdf", "소개서.pdf", "그림뿐.pdf", "신청서.pdf"]) await share(P, f);
  await back(P); await until(P, "home");
  const rec = await P.page.$$eval(".fl-recent span", (ns) => ns.map((n) => n.textContent));
  check("the last three documents, newest first", JSON.stringify(rec) === JSON.stringify(["신청서", "그림뿐", "소개서"]), rec);
  await shot(P, "03-home");
  await P.page.tap(".fl-recent >> nth=2"); await until(P, "next");
  check("a recent document opens on the next-step screen", (await P.page.evaluate(() => window.__pdfe.S.doc.name)) === "소개서.pdf");
  await back(P); await until(P, "home");
  await P.page.tap("#fl-all"); await sleep(150);
  v = await P.page.evaluate(() => ({ flow: window.__pdfe.flowOn(), view: window.__pdfe.S.view, rows: document.querySelectorAll("#doc-list .doc-row").length, way: !document.getElementById("btn-easy-home").hidden, inert: document.getElementById("app").inert }));
  check("모두 보기 is today's Library, with a way back", !v.flow && v.view === "home" && v.rows === 4 && v.way && !v.inert, v);
  await shot(P, "04-library");
  check("Back from the Library returns to the first screen", (await back(P)) === true && (await at(P)).step === "home");
  await P.page.tap("#fl-more"); await sleep(120);
  const menu = await P.page.$$eval(".menu [role^=menuitem]", (bs) => bs.map((b) => [b.textContent, b.getAttribute("role"), b.getAttribute("aria-checked")]));
  check("the ⋮ menu has 간편하게 쓰기, on, and 봉인 확인", menu.some((m) => m[0].startsWith("간편하게 쓰기") && m[1] === "menuitemcheckbox" && m[2] === "true") && menu.some((m) => m[0].includes("봉인 확인")), menu);
  await shot(P, "05-menu");
  check("Back closes the menu first", (await back(P)) === true && (await P.page.$(".menu")) === null && (await at(P)).step === "home");
  await P.close();
  const N = await openPage(browser, { camera: false });
  await until(N, "home"); v = await at(N);
  check("no camera: the wide button opens a PDF, and its row is gone", v.cta === "PDF 열기" && !v.rows.includes("PDF 열기") && v.rows.length === 3, v);
  await N.close();
};
/* ---------- B3 ---------- */
PARTS.next = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await share(P, "안내문.pdf"); 
  let v = await at(P);
  check("nothing found, opened: 이 문서로 무엇을 할까요? with its four jobs", v.title === "이 문서로 무엇을 할까요?" && JSON.stringify(v.rows) === JSON.stringify(["서명·도장 넣기", "번호 가리기", "저장하고 보내기", "직접 편집"]) && !v.cta, v);
  await shot(P, "10-next-rows");
  await share(P, "신청서.pdf"); await P.page.waitForFunction(() => document.getElementById("fl-title").textContent.includes("찾았어요"));
  v = await at(P);
  check("numbers found: how many, and 가리기", v.title === "주민등록번호 2곳, 카드번호 1곳을 찾았어요. 가릴까요?" && v.cta === "가리기" && v.second === "다른 일 하기", v);
  check("S5's toast stays quiet", (await P.page.$$(".toast")).length === 0);
  await shot(P, "11-next-numbers");
  await second(P); await sleep(80); v = await at(P);
  check("다른 일 하기: the same four jobs in a sheet", v.sheet.length === 4 && v.sheetTitle === "이 문서로 무엇을 할까요?", v);
  await shot(P, "12-next-other");
  check("Back closes the sheet, not the step", (await back(P)) && (await at(P)).step === "next" && !(await at(P)).sheetTitle);
  await P.page.evaluate(() => { window.findSignSpots = async () => [{ page: 1, x: 140, y: 560, w: 190, h: 30, kind: "sign", label: "Signature", mine: true }]; });
  await share(P, "계약서.pdf"); await P.page.waitForFunction(() => document.getElementById("fl-title").textContent.includes("서명할 곳"));
  v = await at(P);
  check("a place to sign: which page, and 서명하기", v.title === "2쪽에 서명할 곳이 있어요" && v.cta === "서명하기" && v.second === "다른 일 하기", v);
  await shot(P, "13-next-sign");
  // late: after the first look, only while nothing was touched
  await P.page.evaluate(() => { window.findSignSpots = () => new Promise((r) => { window.__late = () => r([{ page: 0, x: 100, y: 100, w: 100, h: 30, kind: "sign", label: "", mine: null }]); }); });
  await share(P, "안내문.pdf"); await P.page.evaluate(() => window.__late()); await sleep(80);
  check("found late, nothing touched: the question changes", (await at(P)).title === "1쪽에 서명할 곳이 있어요", await at(P));
  await share(P, "소개서.pdf"); await P.page.tap("#fl-title"); await P.page.evaluate(() => window.__late()); await sleep(80);
  check("found late, already touched: the screen stays", (await at(P)).title === "이 문서로 무엇을 할까요?", await at(P));
  await P.page.evaluate(() => { delete window.findSignSpots; });
  // scans
  await back(P); await until(P, "home");
  await P.page.evaluate(() => window.__scan({ n: 2, lines: ["Minutes of the meeting"] })); await cta(P); await until(P, "next"); await looked(P);
  v = await at(P);
  check("a scan with nothing to ask: {n}쪽짜리 PDF를 만들었어요, 저장하기", v.title === "2쪽짜리 PDF를 만들었어요" && v.cta === "저장하기" && v.second === "다른 일 하기", v);
  await shot(P, "14-next-scanned");
  await back(P); await until(P, "home");
  await P.page.evaluate(() => window.__scan({ n: 1, card: true, lines: ["홍길동", "900101-1234567"] })); await cta(P); await until(P, "next"); await looked(P);
  v = await at(P);
  check("an ID card comes before the numbers on it", v.title === "신분증을 찍었네요. 제출용 사본을 만들까요?" && v.cta === "사본 만들기", v);
  await shot(P, "15-next-card");
  await second(P); await sleep(60); v = await at(P);
  check("its other jobs still say what was found", v.sheet.includes("신분증 사본 만들기") && (await P.page.textContent(".fl-sheet")).includes("주민등록번호 1곳"), v.sheet);
  await back(P); await back(P); await until(P, "home");
  await P.page.evaluate(() => { window.__scanNext = []; }); await cta(P); await sleep(150);
  check("a cancelled scan stays on the first screen", (await at(P)).step === "home");
  await P.close();
};

/* ---------- run ---------- */
fs.mkdirSync(SHOTS, { recursive: true });
const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
const t0 = Date.now();
for (const [name, run] of Object.entries(PARTS)) {
  if (ONLY.length && !ONLY.includes(name)) continue;
  part = name; const t1 = Date.now();
  try { await run(browser); } catch (e) { check("ran to the end", false, e.message.slice(0, 600)); console.log(e.stack.split("\n").slice(1, 4).join("\n")); for (const c of browser.contexts()) await c.close(); }
  stopAll();
  console.log(`     (${name}: ${((Date.now() - t1) / 1000).toFixed(1)} s)`);
}
await browser.close();
console.log(`\n${pass} passed, ${fail} failed (${((Date.now() - t0) / 1000).toFixed(0)} s)`);
process.exit(fail ? 1 : 0);
