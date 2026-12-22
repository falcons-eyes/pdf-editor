// The phone app one step at a time (docs/superpowers/specs/2026-12-22-easy-flow-design.md, part B), driven through
// web/pdf-editor.html with the dev server's Android stand-in. desktop.scanPages and ocrPage are stubbed in the page;
// places to sign come from the app's own findSignSpots.
//
//   node test/workflows-easy.mjs [--port 4730] [--only home,next,later,save,sign,places,cover,id,switch,looks] [--headed]
//
// Every step's picture goes to test/out/easy/ (Korean, 412 × 915); `looks` walks the steps again at 360 × 740 with
// large text in dark mode, and sideways (740 × 360). Each picture also checks that nothing is cut off.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument, PDFName, StandardFonts, rgb } from "pdf-lib";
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
    for (const s of document.styleSheets) { let rules = null; try { rules = s.cssRules; } catch { /* the web fonts */ } if (rules) walk(rules); }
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
    const D = window.__pdfe.S.desktop; window.__scans = 0; window.__ocrWait = 0;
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
    window.__pdfeScan.sync();
  });
}

/* ---------- reading and driving a step ---------- */
const at = (P) => P.page.evaluate(() => {
  const F = window.__pdfe.FLOW, q = (s) => document.querySelector(s), shown = (n) => n && !n.hidden && n.getClientRects().length ? n.textContent.trim() : null;
  return { step: F.busy ? "busy" : F.step, title: q("#fl-title")?.textContent.replace(/\u00a0/g, " "), sub: (q("#fl-sub")?.textContent || "").replace(/\u00a0/g, " "), cta: shown(q("#fl-cta")), off: q("#fl-cta")?.disabled, second: shown(q("#fl-second")), note: shown(q("#fl-note")),
    rows: [...document.querySelectorAll("#fl-main .fl-row .fl-txt > span")].map((n) => n.textContent), sheet: [...document.querySelectorAll(".fl-sheet .fl-row .fl-txt > span")].map((n) => n.textContent), sheetTitle: q("#fl-sheet-title")?.textContent || null };
});
const until = (P, step, ms = 8000) => P.page.waitForFunction((s) => { const F = window.__pdfe.FLOW; return !F.busy && F.step === s && !F.acting; }, step, { timeout: ms }).catch(async () => { throw new Error(`waited for ${step}, at ${JSON.stringify(await at(P))}`); });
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
const bytesOf = async (P, file) => Buffer.from(await P.page.evaluate(async (f) => { const b = await window.__pdfe.S.fs.readFile(f); let s = ""; for (const x of new Uint8Array(b)) s += String.fromCharCode(x); return btoa(s); }, file), "base64");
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
  await share(P, "계약서.pdf"); await P.page.waitForFunction(() => document.getElementById("fl-title").textContent.includes("서명할 곳"));
  check("the picture is the page the find is on", (await P.page.getAttribute(".fl-shot", "aria-label")) === "2쪽" && (await P.page.$$(".fl-shot.near")).length === 1);
  v = await at(P);
  check("a place to sign: which page, and 서명하기", v.title === "2쪽에 서명할 곳이 있어요" && v.cta === "서명하기" && v.second === "다른 일 하기", v);
  await shot(P, "13-next-sign");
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

/* ---------- scans read behind the screen ---------- */
PARTS.later = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await P.page.evaluate((l) => { window.__scan({ n: 2, lines: l }); window.__ocrWait = 1500; }, ["Application form", `No. ${RRN}`]);
  const t0 = Date.now(); await cta(P); await until(P, "next"); const took = Date.now() - t0;
  let v = await at(P);
  check(`the pages show at once, unread (${took} ms)`, took < 1000 && v.title === "2쪽짜리 PDF를 만들었어요" && v.cta === "저장하기" && !v.off, v);
  check("one quiet line says how far the reading is", (await P.page.textContent("#fl-later")) === "글자를 읽는 중 1/2");
  await shot(P, "16-next-reading");
  await P.page.waitForFunction(() => document.getElementById("fl-later")?.textContent.includes("2/2"), null, { timeout: 8000 });
  await P.page.waitForFunction(() => !document.getElementById("fl-later"), null, { timeout: 8000 });
  await P.page.waitForFunction(() => document.getElementById("fl-title").textContent.includes("2곳"), null, { timeout: 5000 });
  v = await at(P);
  check("what the reading finds becomes the question while nothing was touched", v.title === "주민등록번호 2곳을 찾았어요. 가릴까요?" && v.cta === "가리기", v);
  const lib = await P.page.evaluate(async () => { const { S, Store } = window.__pdfe; const r = await window.__pdfeSend.findInBytes(new Uint8Array(await Store.getCopy(S.rec.id)), { kinds: ["rrn"], words: [] }); return { text: r.text.join("|"), noText: r.noText.length, hist: S.history.length }; });
  check("the Library's copy has the text layer now, with nothing on the undo stack", lib.text.split("900101").length === 3 && !lib.noText && lib.hist === 0, lib);
  // touched: the question stays
  await back(P); await until(P, "home");
  await P.page.evaluate(() => { window.__ocrWait = 700; }); await cta(P); await until(P, "next"); await P.page.tap("#fl-title");
  await P.page.waitForFunction(() => !document.getElementById("fl-later"), null, { timeout: 8000 }); await sleep(200);
  check("found late, already touched: the screen stays", (await at(P)).title === "2쪽짜리 PDF를 만들었어요", await at(P));
  // saving while it reads: something placed meanwhile stays, the wait is at the save, and Back leaves it
  await back(P); await until(P, "home");
  await P.page.evaluate(() => { window.__scan({ n: 2, lines: ["Minutes of the meeting"] }); window.__ocrWait = 2500; });
  await addAsset(P, "draw", "서명");
  await cta(P); await until(P, "next");
  await second(P); await row(P, "서명·도장 넣기"); await until(P, "sign.pick"); await P.page.tap(".fl-tile"); await until(P, "sign.place"); await cta(P); await until(P, "save.name");
  await cta(P); await P.page.waitForFunction(() => window.__pdfe.FLOW.busy);
  v = await at(P);
  check("저장하기 while it reads: waits here, with 글자 없이 저장", v.title === "사진 속 글자를 읽고 있어요" && v.second === "글자 없이 저장", v);
  await shot(P, "17-save-reading");
  await back(P); await until(P, "save.name"); check("Back from the wait saves nothing", !(await lastSave(P)));
  await P.page.evaluate(() => { window.__shimSaveNext = "~/Downloads/읽은 것.pdf"; });
  await cta(P); await until(P, "save.done", 20000);
  let f = await saved(P, await lastSave(P));
  check("saved after the reading: the text is in the file", f.text.split("Minutes").length === 3, f.text.slice(0, 80));
  check("what was placed while it read is still there", (await items(P)).length === 1);
  await second(P); await until(P, "home");
  await P.page.evaluate(() => { window.__scan({ n: 1, lines: ["Minutes of the meeting"] }); window.__ocrWait = 3000; window.__shimSaveNext = "~/Downloads/안 읽은 것.pdf"; });
  await cta(P); await until(P, "next"); await cta(P); await until(P, "save.name"); await cta(P);
  await P.page.waitForFunction(() => window.__pdfe.FLOW.busy); await second(P); await until(P, "save.done");
  f = await saved(P, await lastSave(P));
  const raw = await PDFDocument.load(await bytesOf(P, await lastSave(P)));
  check("글자 없이 저장: saved at once without the text, and without a mark", !f.text.trim() && f.pages === 1 && !raw.getPage(0).node.keys().some((k) => String(k) === "/SwScan"), f);
  await second(P); await until(P, "home");
  await sleep(3200);
  const late = await P.page.evaluate(async () => { const { S, Store } = window.__pdfe; return (await window.__pdfeSend.findInBytes(new Uint8Array(await Store.getCopy(S.docs[0].id)), { kinds: [], words: [] })).text.join(""); });
  check("the reading went on for the Library's copy", late.includes("Minutes"), late);
  // a page turned in the editor, and undone, while it reads: the text still ends up on the right page
  await P.page.evaluate(() => { window.__scan({ n: 2, lines: ["Minutes of the meeting"] }); window.__ocrWait = 1200; }); await cta(P); await until(P, "next");
  await P.page.tap("#fl-edit"); await P.page.evaluate(() => window.__pdfe.deletePage(0)); await P.page.waitForFunction(() => window.__pdfe.S.pages.length === 1);
  await sleep(3200); await P.page.evaluate(() => window.__pdfe.undo()); await P.page.waitForFunction(() => window.__pdfe.S.pages.length === 2); await sleep(700);
  const both = await P.page.evaluate(async () => (await window.__pdfeSend.findInBytes(await window.__pdfe.buildPdf(), { kinds: [], words: [] })).text.map((x) => x.includes("Minutes")));
  check("a page deleted and brought back while it reads keeps its text", JSON.stringify(both) === "[true,true]", both);
  await P.close();
};
/* ---------- B7 ---------- */
PARTS.save = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await share(P, "안내문.pdf"); await row(P, "저장하고 보내기"); await until(P, "save.name");
  let v = await at(P);
  check("이 이름으로 저장할까요? with the name filled in", v.title === "이 이름으로 저장할까요?" && v.cta === "저장하기" && (await P.page.inputValue("#fl-name")) === "안내문 (2)", [v, await P.page.inputValue("#fl-name")]);
  check("no keyboard until the name is tapped", await P.page.evaluate(() => document.activeElement.id === "fl-title"));
  await shot(P, "50-save-name");
  await row(P, "그 외"); await sleep(80); v = await at(P);
  check("그 외: 봉인하기 and the rest", v.sheet.includes("봉인하기") && v.sheet.includes("자세히") && (await P.page.textContent(".fl-choose")).includes("파일 크기"), v.sheet);
  await row(P, "봉인하기"); await P.page.tap(".fl-choose button >> nth=1"); await sleep(60);
  check("봉인하기 and the size are switched there and remembered", await P.page.evaluate(() => window.__pdfe.S.prefs.sealOnSave === true && document.querySelector(".fl-sheet [role=switch]").getAttribute("aria-checked") === "true" && document.querySelectorAll(".fl-choose button")[1].getAttribute("aria-pressed") === "true"));
  await shot(P, "51-save-other");
  await back(P); check("Back closes the sheet; the row says what is chosen", (await at(P)).step === "save.name" && (await P.page.textContent("#fl-main .fl-row small")).startsWith("봉인함"));
  await cta(P); await until(P, "save.sealer"); await shot(P, "52-save-sealer");
  check("the first seal asks for a name", (await at(P)).title === "봉인에 어떤 이름을 넣을까요?" && (await at(P)).off);
  await back(P); await until(P, "save.name");
  await row(P, "그 외"); await row(P, "봉인하기"); await row(P, "자세히"); await P.page.waitForSelector("#dlg-save[open]");
  check("자세히 opens today's save dialog with the same name", (await P.page.inputValue("#save-name")) === "안내문 (2)");
  await back(P); await sleep(80); check("Back closes the dialog, the step stays", (await at(P)).step === "save.name" && !(await P.page.$("dialog[open]")));
  await P.page.evaluate(() => { window.__shimSaveNext = null; }); await cta(P); await sleep(400); await until(P, "save.name");
  v = await at(P);
  check("the place not chosen: says nothing was saved, above the button", v.note?.startsWith("저장하지 않았어요"), v);
  await P.page.evaluate(() => { window.__shimSaveNext = "~/Downloads/안내문.pdf"; }); await cta(P); await until(P, "save.done");
  v = await at(P);
  check("저장했어요, 보내기, 처음으로", v.title === "저장했어요" && v.cta === "보내기" && v.second === "처음으로" && v.rows.includes("열기"), v);
  await shot(P, "53-saved");
  check("the file is on disk", (await saved(P, await lastSave(P))).text.includes("Notice"));
  await cta(P); await sleep(100);
  check("보내기 opens the share sheet with the saved file", await P.page.evaluate(() => JSON.stringify(window.__shimLog).includes('shareFile')));
  await back(P); await until(P, "home"); check("Back after saving goes to the first screen", true);
  // what must be looked at is asked first
  await share(P, "신청서.pdf"); await second(P); await row(P, "저장하고 보내기"); await until(P, "save.look");
  v = await at(P);
  check("numbers still showing are asked about before the name", v.title === "주민등록번호 2곳, 카드번호 1곳이 아직 보여요. 가릴까요?" && v.cta === "가리기" && v.second === "그대로 두기", v);
  await sleep(200); await shot(P, "54-must-numbers");
  await second(P); await until(P, "save.name"); check("그대로 두기 goes on to the name", true);
  await back(P); await until(P, "next"); check("Back skips the answered question", true);
  // the other answer, then sealed
  await back(P); await until(P, "home"); await share(P, "신청서.pdf"); await second(P); await row(P, "저장하고 보내기"); await until(P, "save.look");
  await cta(P); await until(P, "cover.review"); check("가리기 there: the numbers, each with its card", (await at(P)).cta === "3곳 가리기" && !(await items(P)).length);
  await cta(P); await until(P, "save.name"); check("covered, and not asked again", (await at(P)).sub === "가린 곳 3곳", await at(P));
  await row(P, "그 외"); await sleep(60); if ((await P.page.getAttribute(".fl-sheet [role=switch]", "aria-checked")) !== "true") await row(P, "봉인하기"); await back(P);
  // Android's WebView does a toBlob only when the page is idle: under the turning circle that took 12 s. Nothing here may wait for one.
  await P.page.evaluate(() => { HTMLCanvasElement.prototype.toBlob = () => {}; });
  await P.page.evaluate(() => { window.__shimSaveNext = "~/Downloads/봉인.pdf"; }); await cta(P); await until(P, "save.sealer");
  await P.page.fill("#fl-main input", "홍길동"); await cta(P); await until(P, "save.done", 15000);
  const signed = await P.page.evaluate(() => window.__shimLog.filter((x) => x[0] === "seal.sign").length); // the stand-in signs without a real seal
  check("봉인해서 저장하기: it went through the seal, and has no number", signed === 1 && (await at(P)).title === "봉인해서 저장했어요" && !(await saved(P, await lastSave(P))).text.includes("900101"), [signed, await at(P)]);
  // a seal whose key is gone (a phone restored from another): there is a way on, and the choice to seal stays
  await back(P); await until(P, "home"); await share(P, "안내문.pdf"); await row(P, "저장하고 보내기"); await until(P, "save.name");
  await P.page.evaluate(() => { const S = window.__pdfe.S; S.seal = { ...S.seal, sign: async () => { throw new Error("EIO: 봉인 키를 열 수 없습니다"); } }; window.__shimSaveNext = "~/Downloads/봉인없이.pdf"; });
  await cta(P); await sleep(400); await until(P, "save.name"); v = await at(P);
  check("the seal can't be made: says so and offers to save without it", v.note?.startsWith("봉인하지 못해서 저장하지 않았어요.") && v.note.includes("봉인 없이 저장"), v);
  await shot(P, "55-seal-failed");
  await P.page.tap("#fl-note button"); await until(P, "save.done");
  check("봉인 없이 저장: saved, not called sealed, and sealing stays on for the next one", (await at(P)).title === "저장했어요" && await P.page.evaluate(() => window.__pdfe.S.prefs.sealOnSave === true && document.querySelector("#save-seal").checked), await at(P));
  await P.close();
};
/* ---------- B4 ---------- */
PARTS.sign = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await pick(P, "계약서.pdf"); await row(P, "서명·도장 넣기"); await until(P, "sign.draw");
  let v = await at(P);
  check("none saved: the pad straight away", v.title === "서명을 그려 주세요" && v.cta === "이 서명 쓰기" && v.off && v.second === "그 외", v);
  await shot(P, "20-sign-draw-empty");
  const b = await (await P.page.$("#flow #pad")).boundingBox();
  await P.page.mouse.move(b.x + 60, b.y + 150); await P.page.mouse.down(); for (let i = 1; i < 24; i++) await P.page.mouse.move(b.x + 60 + i * 10, b.y + 120 + Math.sin(i / 2) * 50); await P.page.mouse.up();
  check("drawn: the button works", !(await at(P)).off); await shot(P, "21-sign-draw");
  await cta(P); await until(P, "sign.place"); await sleep(200);
  v = await at(P); let o = await items(P);
  check("placed on the place to sign found on page 2", v.title === "여기에 넣을까요?" && v.sub.startsWith("2쪽 서명할 자리예요") && v.cta === "여기에 넣기" && o.length === 1 && o[0].page === 1, [v, o]);
  await shot(P, "22-place");
  check("the pad is back in its dialog", await P.page.evaluate(() => !!document.querySelector("#dlg-draw #pad")));
  const r = await P.page.locator(".layer .ov").boundingBox();
  await P.page.evaluate(([x, y]) => { const n = document.elementFromPoint(x, y).closest(".ov"), ev = (t, dx, dy) => n.dispatchEvent(new PointerEvent(t, { bubbles: true, cancelable: true, pointerId: 7, pointerType: "touch", isPrimary: true, button: 0, buttons: 1, clientX: x + dx, clientY: y + dy })); ev("pointerdown", 0, 0); ev("pointermove", 20, -30); ev("pointermove", 40, -60); ev("pointerup", 40, -60); }, [r.x + r.width / 2, r.y + r.height / 2]);
  await sleep(60); const o2 = await items(P);
  check("dragging moves it", o2[0].y < o[0].y - 20 && o2[0].x > o[0].x + 10, [o, o2]);
  const st = await P.page.evaluate(() => { const r = document.getElementById("stage").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + 60 }; });
  await P.page.touchscreen.tap(st.x, st.y); await sleep(80); const o3 = await items(P);
  check("tapping an empty place moves it there", o3.length === 1 && Math.abs(o3[0].y - o2[0].y) > 10, [o2, o3]);
  await P.page.evaluate(() => document.getElementById("stage").scrollTo({ top: 0 })); await sleep(500);
  check("scrolled to another page: it comes along", (await items(P))[0].page === 0, await items(P));
  await back(P); await until(P, "sign.pick");
  check("Back takes the unconfirmed one off; the new signature is a tile", (await items(P)).length === 0 && (await P.page.$$(".fl-tile")).length === 1);
  await addAsset(P, "seal", "도장"); await back(P); await until(P, "home");
  await P.page.tap(".fl-recent"); await until(P, "next"); await looked(P); await sleep(200);
  check("the place to sign is the question", (await at(P)).title === "2쪽에 서명할 곳이 있어요", await at(P));
  await cta(P); await until(P, "sign.pick"); await shot(P, "23-pick");
  check("무엇을 넣을까요? with two tiles", (await at(P)).title === "무엇을 넣을까요?" && (await P.page.$$(".fl-tile")).length === 2);
  await second(P); await sleep(60); v = await at(P);
  check("그 외: draw, photo, text", JSON.stringify(v.sheet) === JSON.stringify(["새로 그리기", "도장 사진 고르기", "글자로 만들기"]), v.sheet); await shot(P, "24-pick-other");
  await row(P, "글자로 만들기"); await until(P, "sign.text"); await P.page.fill("#fl-text", "홍길동"); await sleep(300); await shot(P, "25-sign-text");
  await back(P); await until(P, "sign.pick");
  await P.page.tap('.fl-tile[aria-label="도장"]'); await until(P, "sign.place"); await cta(P); await until(P, "sign.gan");
  v = await at(P);
  check("a stamp in a two-page document: 간인", v.title === "쪽 사이에 간인도 찍을까요?" && v.cta === "간인 찍기" && v.second === "건너뛰기", v); await shot(P, "26-gan");
  await back(P); await until(P, "sign.place"); check("Back to the place keeps the stamp", (await items(P)).length === 1); await cta(P); await until(P, "sign.gan");
  await cta(P); await until(P, "save.name"); o = await items(P);
  check("the stamp and one 간인 across the break", o.filter((x) => !x.gan).length === 1 && o.filter((x) => x.gan).length === 2, o);
  v = await at(P); check("the summary counts them, 더 넣기 is there", v.sub === "도장 2개" && v.second === "더 넣기", v); await shot(P, "27-save-signed");
  await second(P); await until(P, "sign.pick"); await P.page.locator('.fl-tile:not([aria-label="도장"])').first().tap(); await until(P, "sign.place"); await cta(P); await until(P, "save.name");
  check("더 넣기 adds another; the 간인 isn't asked again", (await at(P)).sub === "서명 1개, 도장 2개", await at(P));
  await P.page.tap("#fl-edit"); await sleep(150);
  check("직접 편집: today's editor with everything in it", await P.page.evaluate(() => !window.__pdfe.flowOn() && window.__pdfe.S.view === "editor" && !document.getElementById("app").inert && document.querySelectorAll(".layer .ov").length === 4));
  await shot(P, "28-editor");
  check("Back from there returns to the step", (await back(P)) && (await at(P)).step === "save.name");
  await P.page.evaluate(() => { window.__shimSaveNext = "~/Downloads/계약서_서명.pdf"; }); await cta(P); await until(P, "save.done");
  const doc = await PDFDocument.load(await bytesOf(P, await lastSave(P))), drawn = doc.getPages().map((p) => p.node.Resources()?.lookup(PDFName.of("XObject"))?.keys().length || 0);
  check("the saved PDF has both pages, their text and the pictures", drawn.length === 2 && drawn[0] >= 1 && drawn[1] >= 1 && (await saved(P, await lastSave(P))).text.includes("Service agreement"), drawn);
  await P.close();
};
/* ---------- two places to sign ---------- */
PARTS.places = async (browser) => {
  const P = await openPage(browser); await until(P, "home");
  fs.writeFileSync(path.join(P.home, "Documents", "두 곳.pdf"), await pdf("two", [["Agreement", "Text of it.", "", "Signature: ______________________"], ["Annex", "More text.", "", "", "Signature: ______________________"]]));
  await addAsset(P, "draw", "서명"); await share(P, "두 곳.pdf"); await P.page.waitForFunction(() => document.getElementById("fl-title").textContent.includes("서명할 곳"));
  await cta(P); await until(P, "sign.pick"); await P.page.tap(".fl-tile"); await until(P, "sign.place");
  await sleep(150);
  const near = await P.page.evaluate(() => { const o = document.querySelector("#stage .ov.sel, .ov.sel").getBoundingClientRect(), h = document.querySelector("#fl-hole").getBoundingClientRect(); return { share: o.width / h.width, inside: o.left >= h.left && o.right <= h.right && o.top >= h.top && o.bottom <= h.bottom }; });
  check("the place is shown close up: the signature can be read, and all of it is on screen", near.share >= 0.3 && near.inside, near);
  check("no handle that turns it: a finger moving it kept hitting that", await P.page.evaluate(() => { const h = document.querySelector("#stage .ov .h.rot"); return !h || getComputedStyle(h).display === "none"; }));

  const a = (await items(P))[0].page; check("two places: 다음 자리 is there", (await at(P)).second === "다음 자리", await at(P));
  await second(P); await sleep(300); const b = await items(P);
  check("다음 자리 moves the one signature to the other place", b.length === 1 && b[0].page !== a && (await at(P)).sub.startsWith(`${b[0].page + 1}쪽 서명할 자리예요`), b);
  await shot(P, "29-next-place");
  await cta(P); await until(P, "save.name"); check("a signature: 간인 is skipped", (await at(P)).sub === "서명 1개", await at(P));
  await P.close();
};
/* ---------- B5 ---------- */
PARTS.cover = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await share(P, "신청서.pdf"); await cta(P); await until(P, "cover.review"); await sleep(250);
  let v = await at(P);
  check("3곳을 가릴까요? a card each, on", v.title === "3곳을 가릴까요?" && v.cta === "3곳 가리기" && v.second === "직접 고르기" && (await P.page.$$('.fl-card[aria-pressed="true"]')).length === 3, v);
  await shot(P, "30-review");
  await P.page.tap(".fl-card >> nth=1"); await sleep(150);
  check("a tap turns one off", (await at(P)).cta === "2곳 가리기" && (await P.page.$$('.fl-card[aria-pressed="false"]')).length === 1); await shot(P, "31-review-off");
  check("nothing is covered yet", (await items(P)).length === 0);
  await cta(P); await until(P, "save.name"); v = await at(P);
  check("covered: the summary says so and what was turned off isn't asked again", v.sub === "가린 곳 2곳", v);
  check("the name says it", (await P.page.inputValue("#fl-name")) === "신청서_가림");
  await P.page.evaluate(() => { window.__shimSaveNext = "~/Downloads/신청서_가림.pdf"; }); await cta(P); await until(P, "save.done"); await P.page.waitForSelector(".fl-hint");
  const f = await saved(P, await lastSave(P));
  check("the saved file has no covered number", f.pages === 2 && !f.text.includes("900101"), f);
  await shot(P, "32-saved-covered");
  await second(P); await until(P, "home");
  // nothing found
  await pick(P, "안내문.pdf"); await row(P, "번호 가리기"); await until(P, "cover.review"); v = await at(P);
  check("nothing found: says it couldn't find any, not that it is safe", v.title === "가릴 번호를 찾지 못했어요" && v.sub.includes("번호가 없다는 뜻은 아니에요") && v.cta === "직접 고르기" && v.second === "저장하기", v); await shot(P, "33-none");
  await cta(P); await until(P, "cover.draw"); check("the button waits for a place", (await at(P)).off); await shot(P, "34-draw-empty");
  const w = await P.page.evaluate(() => { const { S } = window.__pdfe, r = S.pages[0].el.getBoundingClientRect(), zoom = r.width / S.pages[0].w; return { x: r.left + 82 * zoom, y: r.top + (841.89 - 730 - 4) * zoom }; });
  await P.page.touchscreen.tap(w.x, w.y); await sleep(250); v = await at(P); const o = await items(P);
  check("a tap covers the word under it", o.length === 1 && o[0].cover && o[0].w < 60 && v.cta === "1곳 가리기" && v.second === "이 상자 지우기", [o, v]); await shot(P, "35-draw");
  await second(P); await sleep(60); check("이 상자 지우기", (await items(P)).length === 0);
  await P.page.touchscreen.tap(w.x, w.y); await sleep(250); await back(P); await until(P, "cover.review");
  check("Back keeps the box and says so", (await P.page.textContent("#fl-main")).includes("직접 고른 1곳은 이미 가렸어요"));
  await second(P); await until(P, "save.name"); check("on to saving", (await at(P)).sub === "가린 곳 1곳");
  while ((await at(P)).step !== "home") await back(P);
  // a scan that can't be read
  await P.page.evaluate(() => { window.__pdfe.S.desktop.ocrPage = async () => { throw new Error("failed: no"); }; });
  await pick(P, "그림뿐.pdf"); await row(P, "번호 가리기"); await until(P, "cover.review"); v = await at(P);
  check("a page that couldn't be read is named", (await P.page.textContent("#fl-main")).includes("1쪽은 글자를 읽지 못했어요"), v); await shot(P, "36-none-unread");
  await P.close();
  // reading takes a while: progress and 그만 찾기
  const Q = await openPage(browser); await until(Q, "home");
  await Q.page.evaluate(() => { window.__ocrWait = 4000; window.__scan({ lines: ["900101-1234567"] }); });
  await pick(Q, "그림뿐.pdf"); await row(Q, "번호 가리기"); await until(Q, "cover.find"); await sleep(200); v = await at(Q);
  check("finding, with a way to stop", v.title === "가릴 번호를 찾고 있어요" && v.second === "그만 찾기", v); await shot(Q, "37-finding");
  await second(Q); await until(Q, "cover.review", 6000);
  check("그만 찾기: says which page wasn't read", (await Q.page.textContent("#fl-main")).includes("1쪽은 글자를 읽지 못했어요"));
  await Q.close();
};
/* ---------- B6 ---------- */
PARTS.id = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await row(P, "신분증 사본 만들기"); await until(P, "id.shoot"); let v = await at(P);
  check("신분증을 찍어 주세요, photos second", v.title === "신분증을 찍어 주세요" && v.cta === "신분증 찍기" && v.second === "사진에서 고르기", v); await shot(P, "40-id-shoot");
  await back(P); await until(P, "home"); await row(P, "신분증 사본 만들기"); await until(P, "id.shoot");
  await P.page.evaluate(() => { window.__scanNext = []; }); await cta(P); await sleep(150); check("camera cancelled: the step stays", (await at(P)).step === "id.shoot");
  await P.page.evaluate(() => window.__scan({ card: true, lines: ["홍길동", "900101-1234567"] })); await cta(P); await until(P, "id.to"); v = await at(P);
  check("어디에 낼까요? one field, waiting", v.title === "어디에 낼까요?" && v.off && v.second === "그 외", v); await shot(P, "41-id-to");
  await second(P); await sleep(60); check("그 외: the other kinds", (await at(P)).sheet.length === 5); await shot(P, "42-id-kinds"); await back(P);
  await P.page.fill("#fl-to", "한빛은행"); await cta(P); await until(P, "id.check"); await sleep(250); v = await at(P); const o = await items(P);
  check("이대로 만들까요? the number is covered where it was read, the pattern is on", v.title === "이대로 만들까요?" && v.sub.startsWith("주민등록번호 1곳을 가렸어요") && o.filter((x) => x.cover).length === 1 && o.filter((x) => x.tpl === "wm").length === 1, [v, o]); await shot(P, "43-id-check");
  await second(P); await until(P, "cover.draw"); await sleep(200); await shot(P, "44-id-draw"); await back(P); await until(P, "id.check");
  await cta(P); await until(P, "save.name"); const name = await P.page.inputValue("#fl-name");
  check("the name says who it is for", /^한빛은행_신분증_사본_\d{4}-\d\d-\d\d$/.test(name), name);
  await P.page.evaluate((n) => { window.__shimSaveNext = `~/Downloads/${n}.pdf`; }, name); await cta(P); await until(P, "save.done");
  check("the saved copy has no number", !(await saved(P, await lastSave(P))).text.includes("1234567"));
  await second(P); await until(P, "home");
  // unreadable: a rough box, said plainly; a recent recipient is one tap
  await P.page.evaluate(() => window.__scan({ card: true, lines: [] })); await cta(P); await until(P, "next"); check("the card is the question", (await at(P)).cta === "사본 만들기");
  await cta(P); await until(P, "id.to"); await shot(P, "45-id-recent"); await P.page.tap(".fl-chips button"); await until(P, "id.check"); await sleep(250); v = await at(P);
  check("nothing read: the guess is called a guess", v.sub.startsWith("번호를 찾지 못해서 짐작으로 가렸어요") && (await items(P)).filter((x) => x.cover).length === 1, v); await shot(P, "46-id-rough");
  await back(P); await until(P, "id.to"); await P.page.tap(".fl-chips button"); await until(P, "id.check");
  check("made again: one pattern, one box", (await items(P)).length === 2, await items(P));
  await P.close();
};
/* ---------- 간편하게 쓰기 off and on ---------- */
PARTS.switch = async (browser) => {
  const P = await openPage(browser);
  await until(P, "home");
  await P.page.tap("#fl-more"); await sleep(100); await P.page.locator(".menu [role=menuitemcheckbox]", { hasText: "간편하게 쓰기" }).tap(); await sleep(200);
  check("off: today's Library", await P.page.evaluate(() => !window.__pdfe.flowOn() && window.__pdfe.S.prefs.easy === false && document.getElementById("flow").hidden && document.getElementById("btn-easy-home").hidden));
  await P.page.evaluate(() => window.__shimOpenFile("~/Documents/안내문.pdf")); await P.page.waitForFunction(() => window.__pdfe.S.view === "editor");
  await sleep(200); check("off: a shared file opens in the editor", await P.page.evaluate(() => !window.__pdfe.flowOn()));
  await back(P); await sleep(800);
  await P.page.reload(); await P.page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length); await sleep(300);
  check("off for good: after a restart too", await P.page.evaluate(() => !window.__pdfe.flowOn()));
  await P.page.evaluate(() => window.__pdfe.setEasy(true)); await until(P, "home");
  check("on again: the first screen", (await at(P)).title === "무엇을 할까요?");
  await P.close();
  const D = await openPage(browser, { android: false, width: 1200, height: 800, camera: false });
  check("the desktop app has no steps", await D.page.evaluate(() => !window.__pdfe.flowOn() && !window.__pdfe.easyOn()));
  await D.close();
  const T = await openPage(browser, { width: 1200, height: 850, camera: false }); await sleep(200);
  check("a wide tablet has none either", await T.page.evaluate(() => !window.__pdfe.flowOn() && window.__pdfe.S.view === "home"));
  await T.close();
};
/* ---------- the same steps small with large text in the dark, sideways, in English ---------- */
PARTS.looks = async (browser) => {
  for (const o of [{ name: "small", width: 360, height: 740, dark: true, text: 1.3 }, { name: "wide", width: 780, height: 360 }, { name: "en", lang: "en", width: 360, height: 740 }]) {
    const P = await openPage(browser, o);
    await until(P, "home"); await shot(P, "home");
    await share(P, "신청서.pdf"); await P.page.waitForFunction(() => window.__pdfe.FLOW.step === "next" && !document.getElementById("fl-cta").hidden); await sleep(200); await shot(P, "next");
    await second(P); await shot(P, "next-other"); await back(P);
    await cta(P); await until(P, "cover.review"); await sleep(200); await shot(P, "review");
    await second(P); await until(P, "cover.draw"); await shot(P, "draw"); await back(P); await cta(P); await until(P, "save.name"); await shot(P, "save");
    await P.page.locator("#fl-main .fl-row").tap(); await shot(P, "save-other"); await back(P);
    await P.page.evaluate(() => { window.__shimSaveNext = "~/Downloads/긴 이름의 신청서 파일_2026년 12월 22일 최종 수정본.pdf"; }); await cta(P); await until(P, "save.done"); await P.page.waitForSelector(".fl-hint"); await shot(P, "saved");
    await second(P); await until(P, "home");
    await pick(P, "계약서.pdf"); await P.page.locator("#fl-main .fl-row").nth(1).tap(); await until(P, "sign.draw"); await shot(P, "pad"); await back(P); await until(P, "home");
    await addAsset(P, "seal", "도장"); await P.page.tap(".fl-recent"); await until(P, "next"); await looked(P); await sleep(200); await cta(P); await until(P, "sign.pick"); await P.page.tap(".fl-tile"); await until(P, "sign.place"); await sleep(200); await shot(P, "place");
    await cta(P); await until(P, "sign.gan"); await shot(P, "gan"); while ((await at(P)).step !== "home") await back(P);
    await P.page.locator("#fl-main .fl-row").nth(3).tap(); await until(P, "id.shoot"); await shot(P, "id-shoot");
    await P.page.evaluate(() => window.__scan({ card: true, lines: ["홍길동", "900101-1234567"] })); await cta(P); await until(P, "id.to"); await shot(P, "id-to");
    await P.page.fill("#fl-to", "한빛은행"); await cta(P); await until(P, "id.check"); await sleep(250); await shot(P, "id-check");
    await P.close();
  }
  const M = await openPage(browser, { reduced: false }); await until(M, "home"); await share(M, "안내문.pdf");
  const dur = await M.page.evaluate(() => { window.__pdfe.flowGo("home", { back: true }); return getComputedStyle(document.querySelector(".fl-in")).animationDuration; });
  check("steps slide for 200 ms", dur === "0.2s", dur); await M.close();
  const K = await openPage(browser); await until(K, "home"); await share(K, "안내문.pdf"); await row(K, "저장하고 보내기"); await until(K, "save.name");
  await K.page.evaluate(() => { Object.defineProperty(visualViewport, "height", { value: 560, configurable: true }); visualViewport.dispatchEvent(new Event("resize")); }); await sleep(80);
  const kb = await K.page.evaluate(() => document.getElementById("fl-cta").getBoundingClientRect().bottom);
  check("a keyboard over the page: the button stays above it", kb <= 560, kb); await K.close();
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
