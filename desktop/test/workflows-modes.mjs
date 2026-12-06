// The four editor modes (서명·도장 / 가리기 / 쪽 / 점검): the switch on desktop, the bar on the phone, the mode a document
// remembers. Runs through the dev server's desktop and Android stand-ins in a throwaway home folder.
//
//   node test/workflows-modes.mjs [--mode desktop|android] [--port 4519] [--headed]
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument, StandardFonts, rgb } from "pdf-lib";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const argv = process.argv.slice(2);
const flag = (name, d) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : d; };
const MODES = flag("--mode", "both") === "both" ? ["desktop", "android"] : [flag("--mode")];
const PORT = +flag("--port", 4519);
const SHOTS = path.join(DESKTOP, "test", "out", "workflows");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-modes-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  for (let k = 1; k <= 6; k++) doc.addPage([595.28, 841.89]).drawText(`PAGE ${k}`, { x: 72, y: 760, size: 20, font, color: rgb(0.1, 0.1, 0.1) });
  fs.writeFileSync(path.join(home, "Documents", "six.pdf"), await doc.save());
  const two = await PDFDocument.create(); two.addPage([595.28, 841.89]).drawText("TWO", { x: 72, y: 760, size: 20 });
  fs.writeFileSync(path.join(home, "Documents", "two.pdf"), await two.save());
  return home;
}
async function startServer(home) {
  const srv = spawn("python3", [path.join(ROOT, "web", "dev_server.py"), String(PORT)], { env: { ...process.env, PDFE_DEV_HOME: home }, stdio: ["ignore", "pipe", "pipe"] });
  for (let i = 0; i < 60; i++) { try { if ((await fetch(`http://localhost:${PORT}/`)).ok) return srv; } catch {} await sleep(150); }
  srv.kill(); throw new Error("dev server did not start");
}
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
async function openPage(browser, mode) {
  const android = mode === "android";
  const ctx = await browser.newContext(android
    ? { viewport: { width: 412, height: 880 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "en-US" }
    : { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, locale: "en-US" });
  await ctx.route(/^https?:\/\//, (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${PORT}/`)) return route.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
    return route.abort();
  });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !/net::ERR_FAILED|Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(`http://localhost:${PORT}/?${android ? "desktop=1&standalone=1&sandboxed=1&os=android&mobile=1" : "desktop=1&standalone=1"}`);
  await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  await page.evaluate(() => window.__pdfe.setLang("en"));
  return { ctx, page, errors };
}


const modeAttr = (page, sel) => page.$$eval(`${sel} [data-mode-btn]`, (bs) => bs.map((b) => b.dataset.modeBtn));
const visible = (page, sel) => page.evaluate((s) => { const e = document.querySelector(s); return !!e && getComputedStyle(e).display !== "none" && e.getBoundingClientRect().width > 0; }, sel);
const current = (page, m) => page.evaluate((m) => [...document.querySelectorAll(`[data-mode-btn="${m}"]`)].filter((b) => b.getBoundingClientRect().width > 0).map((b) => b.getAttribute("aria-current")), m);

async function run(mode, browser) {
  console.log(`\n== ${mode} ==`);
  const android = mode === "android", tag = (s) => `${mode}: ${s}`;
  const { page, errors } = await openPage(browser, mode);
  const open = async (file) => {
    await page.evaluate((f) => { window.__shimDialogNext = [f]; }, `~/Documents/${file}`);
    await page.click(android ? "#bb-open" : "#btn-open");
    await page.waitForFunction((f) => window.__pdfe.S.view === "editor" && window.__pdfe.S.rec && window.__pdfe.S.pages.length > 0 && window.__pdfe.S.doc.name === f, file, { timeout: 8000 }).catch(async (e) => { throw new Error(JSON.stringify(await page.evaluate(() => ({ v: window.__pdfe.S.view, n: window.__pdfe.S.doc?.name, p: window.__pdfe.S.pages.length, r: !!window.__pdfe.S.rec })))); });
  };
  const live = android ? "#mode-bar" : "#mode-switch", other = android ? "#mode-switch" : "#mode-bar";
  await open("six.pdf");
  check(tag("four modes in order"), JSON.stringify(await modeAttr(page, live)) === JSON.stringify(["sign", "cover", "pages", "check"]), await modeAttr(page, live));
  check(tag(`${other} is not shown`), !(await visible(page, other)));
  check(tag("opens in 서명·도장"), (await page.evaluate(() => window.__pdfe.S.mode)) === "sign" && JSON.stringify(await current(page, "sign")) === '["true"]');

  await page.click(`${live} [data-mode-btn=cover]`);
  check(tag("clicking a mode sets it"), (await page.evaluate(() => window.__pdfe.S.mode)) === "cover" && JSON.stringify(await current(page, "cover")) === '["true"]' && JSON.stringify(await current(page, "sign")) === '["false"]');
  check(tag("#ed-side follows the mode"), (await page.evaluate(() => document.getElementById("ed-side").dataset.panel)) === "cover");
  await page.evaluate(() => window.__pdfe.showHome());
  await page.evaluate(() => { const { S, openRecord } = window.__pdfe; return openRecord(S.docs.find((d) => d.name === "six.pdf")); });
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6);
  check(tag("mode is remembered per document"), (await page.evaluate(() => window.__pdfe.S.mode)) === "cover");
  await page.evaluate(() => window.__pdfe.showHome());
  await open("two.pdf");
  check(tag("a second document opens in 서명·도장"), (await page.evaluate(() => window.__pdfe.S.mode)) === "sign");

  await page.evaluate(() => window.__pdfe.showHome());
  await page.evaluate(() => window.__pdfe.loadExample("freelance"));
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.doc?.isSample);
  await page.click(`${live} [data-mode-btn=pages]`);
  check(tag("sample: mode switch without a record"), (await page.evaluate(() => window.__pdfe.S.mode)) === "pages" && !(await page.evaluate(() => window.__pdfe.S.rec)));

  if (android) {
    await page.setViewportSize({ width: 360, height: 780 });
    await page.evaluate(() => window.__pdfe.setLang("en")); await sleep(200);
    const r = await page.$$eval("#mode-bar [data-mode-btn]", (bs) => bs.map((b) => { const l = b.querySelector("span"), q = b.getBoundingClientRect(); return { fit: b.scrollWidth <= b.clientWidth, lines: l.getClientRects().length, h: q.height, w: q.width }; }));
    check(tag("mode bar fits at 360 px"), r.length === 4 && r.every((x) => x.fit && x.lines <= 1 && x.h >= 56), r);
    const bb = await page.evaluate(() => { const m = document.getElementById("mode-bar").getBoundingClientRect(), b = document.getElementById("bottombar").getBoundingClientRect(); return { mBottom: m.bottom, bTop: b.top }; });
    check(tag("mode bar does not cover the bottom bar"), bb.mBottom <= bb.bTop + 0.5, bb);
  }
  // ---- panels (Task 2) ----
  await page.evaluate(() => window.__pdfe.showHome());
  await page.evaluate(() => { const { S, openRecord } = window.__pdfe; return openRecord(S.docs.find((d) => d.name === "six.pdf")); });
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6);
  const SECTIONS = ["#mp-sign", "#mp-cover", "#mp-pages", "#mp-check"];
  const shown = (page) => page.evaluate((ids) => ids.filter((s) => { const e = document.querySelector(s); return getComputedStyle(e).display !== "none" && e.getBoundingClientRect().width > 0 && e.getBoundingClientRect().height > 0; }), SECTIONS);
  const goMode = async (m) => { await page.click(`${live} [data-mode-btn=${m}]`); await sleep(120); }; // android: this opens the sheet at its peek
  const closeDlg = async () => { await page.keyboard.press("Escape"); await sleep(120); };
  const sheetOpen = () => page.evaluate(() => !!window.__pdfe.SHEET.side);
  const idsPerMode = { sign: ["mp-slot-sign", "mp-slot-check", "mp-slot-photo", "mp-kiosk"], cover: ["mp-cover-box", "mp-find", "mp-kit"], pages: ["mp-pages-add-pdf", "mp-pages-add-img", "mp-pages-open"], check: ["mp-presend", "mp-hidden"] };
  const hasSeal = await page.evaluate(() => !!window.__pdfe.S.seal);
  if (hasSeal) idsPerMode.check.push("mp-verify");
  const own = {}, homes = {};
  for (const m of ["sign", "cover", "pages", "check"]) {
    await goMode(m);
    own[m] = JSON.stringify(await shown(page)) === JSON.stringify([`#mp-${m}`]);
    // each button is scrolled into view inside the panel, then must lie inside the panel's visible area and the window, and be what a tap at its centre hits
    homes[m] = await page.evaluate(async (ids) => {
      const ok = [];
      for (const id of ids) {
        const e = document.getElementById(id); if (!e || getComputedStyle(e).display === "none" || e.closest("[hidden]")) continue;
        e.scrollIntoView({ block: "nearest" }); await new Promise((r) => setTimeout(r, 30));
        const r = e.getBoundingClientRect(), b = document.querySelector("#ed-side .side-body").getBoundingClientRect();
        const inside = r.width > 0 && r.top >= b.top - 1 && r.bottom <= b.bottom + 1 && r.left >= 0 && r.right <= innerWidth && r.top >= 0 && r.bottom <= innerHeight;
        const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        if (inside && hit && e.contains(hit)) ok.push(id); else ok.push(`!${id}:${Math.round(r.top)}-${Math.round(r.bottom)} body ${Math.round(b.top)}-${Math.round(b.bottom)}`);
      }
      return ok;
    }, idsPerMode[m]);
  }
  check(tag("each mode shows its own panel"), Object.values(own).every(Boolean), own);
  check(tag("every former ⋮ command has a home"), Object.entries(idsPerMode).every(([m, ids]) => ids.every((id) => homes[m].includes(id))), homes);
  if (hasSeal) check(tag("#mp-verify is a seal-only button"), await page.evaluate(() => document.getElementById("mp-verify").classList.contains("seal-only")));

  await goMode("cover");
  await page.click("#mp-find"); await sleep(250);
  check(tag("#mp-find opens find"), await page.evaluate(() => document.getElementById("dlg-find").open)); await closeDlg();
  await page.click("#mp-kit"); await sleep(250);
  check(tag("#mp-kit opens the kit"), await page.evaluate(() => [...document.querySelectorAll("dialog[open]")].some((d) => /kit/i.test(d.id)))); await closeDlg();
  await goMode("pages");
  await page.click("#mp-pages-open"); await sleep(250);
  check(tag("#mp-pages-open opens the pages dialog"), await page.evaluate(() => document.getElementById("dlg-pages").open)); await closeDlg();
  await goMode("check");
  await page.click("#mp-presend"); await sleep(250);
  check(tag("#mp-presend opens the save dialog with the check"), await page.evaluate(() => document.getElementById("dlg-save").open && document.getElementById("save-check").open)); await closeDlg();
  await page.click("#mp-hidden"); await sleep(250);
  check(tag("#mp-hidden opens the hidden-text dialog"), await page.evaluate(() => document.getElementById("dlg-hidden").open)); await closeDlg();
  check(tag("no dialog is left open"), await page.evaluate(() => !document.querySelector("dialog[open]")));

  if (android) {
    await page.evaluate(() => window.__pdfe.closeSheet(false));
    const peekOf = () => page.evaluate(() => { const { SHEET } = window.__pdfe; return SHEET.side ? { id: SHEET.side.id, h: SHEET.side.getBoundingClientRect().height, panel: SHEET.side.dataset.panel } : null; });
    await page.tap("#mode-bar [data-mode-btn=cover]"); await sleep(400);
    const a = await peekOf();
    const want = await page.evaluate(() => { const side = document.getElementById("ed-side"); const head = side.querySelector(".sheet-head").offsetHeight, b = side.querySelector(".side-body").getBoundingClientRect(), r = document.getElementById("mp-cover-box").getBoundingClientRect(); return Math.max(168, head + r.bottom - b.top + 14); });
    check(tag("phone: a mode opens the sheet at its peek"), a?.id === "ed-side" && a.panel === "cover" && Math.abs(a.h - want) <= 4, { a, want });
    check(tag("phone: the sheet title is the mode"), (await page.textContent("#ed-sheet-title")) === "Cover");
    await page.tap("#mode-bar [data-mode-btn=cover]"); await sleep(400);
    check(tag("phone: tap the active mode closes the sheet"), (await peekOf()) === null);
    await page.tap("#mode-bar [data-mode-btn=pages]"); await sleep(400);
    await page.tap("#mode-bar [data-mode-btn=check]"); await sleep(400);
    const c = await peekOf();
    check(tag("phone: another mode swaps the panel and keeps the sheet"), c?.panel === "check" && (await page.textContent("#ed-sheet-title")) === "Check", c);
    // the grip: peek, half, full, peek
    const hs = [];
    const grip = async () => { await page.evaluate(() => document.querySelector("#ed-side .sheet-grip").click()); await sleep(350); hs.push(Math.round((await peekOf()).h)); };
    await page.tap("#mode-bar [data-mode-btn=check]"); await sleep(300); // closes
    await page.tap("#mode-bar [data-mode-btn=check]"); await sleep(400);
    hs.push(Math.round((await peekOf()).h)); await grip(); await grip(); await grip();
    check(tag("phone: the grip goes peek, half, full, peek"), hs[0] < hs[1] && hs[1] < hs[2] && Math.abs(hs[3] - hs[0]) <= 2, hs);
    const bar = await page.evaluate(() => { const side = document.getElementById("ed-side").getBoundingClientRect(), m = document.getElementById("mode-bar").getBoundingClientRect(); return { sideBottom: side.bottom, barTop: m.top }; });
    check(tag("phone: the sheet rests on the mode bar"), bar.sideBottom <= bar.barTop + 1, bar);
    await page.evaluate(() => window.__pdfe.closeSheet(false));
  }

  // a selection survives switching modes
  await goMode("sign");
  if (android) await page.evaluate(() => window.__pdfe.closeSheet(false));
  const selId = await page.evaluate(() => { document.getElementById("stage").scrollTop = 0; const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); return S.sel; });
  await sleep(200);
  await goMode("pages"); await goMode("sign");
  check(tag("selection survives a mode switch"), (await page.evaluate(() => window.__pdfe.S.sel)) === selId && !!selId);
  if (android) {
    await page.evaluate(() => window.__pdfe.closeSheet(false)); await sleep(200);
    check(tag("phone: #sel-bar is there with the sheet closed"), await visible(page, "#sel-bar"));
  } else {
    const order = await page.evaluate(() => { const i = document.getElementById("inspector"), m = document.getElementById("mp-sign"); return { vis: getComputedStyle(i).display !== "none" && i.getBoundingClientRect().height > 0, above: !!(i.compareDocumentPosition(m) & Node.DOCUMENT_POSITION_FOLLOWING) && i.getBoundingClientRect().bottom <= m.getBoundingClientRect().top + 1 }; });
    check(tag("the inspector shows above the mode panel"), order.vis && order.above, order);
    await goMode("check");
    check(tag("the inspector stays with another mode's panel"), await visible(page, "#inspector") && JSON.stringify(await shown(page)) === '["#mp-check"]');
  }

  if (android) {
    // landscape phone: the stage keeps 40% of the height with the cover panel at its peek
    await page.evaluate(() => window.__pdfe.S.sel && window.__pdfe.select(null));
    await page.setViewportSize({ width: 880, height: 412 }); await sleep(400);
    await page.evaluate(() => window.__pdfe.closeSheet(false));
    await page.tap("#mode-bar [data-mode-btn=cover]"); await sleep(500);
    const m = await page.evaluate(() => { const st = document.getElementById("stage").getBoundingClientRect(), sd = document.getElementById("ed-side").getBoundingClientRect(); return { stageH: st.height, covered: Math.max(0, st.bottom - sd.top), vh: innerHeight, peek: sd.height }; });
    // the bottom bar and the status bar stay until the bars are folded away, so the stage is itself only 55% of the window here:
    // 40% of the window is out of reach until then, 40% of the stage is what this checks
    check(tag("landscape: the stage keeps 40%"), m.stageH - m.covered >= 0.4 * m.stageH - 1 || m.stageH - m.covered >= 0.4 * m.vh - 1, m);
    await page.evaluate(() => window.__pdfe.closeSheet(false));
    await page.setViewportSize({ width: 412, height: 880 });
  }
  // ---- 가리기 (Task 3) ----
  await page.evaluate(() => window.__pdfe.closeSheet(false));
  await page.evaluate(() => { window.__pdfe.select(null); window.__pdfe.S.overlays.length = 0; });
  const covers = () => page.evaluate(() => window.__pdfe.S.overlays.filter((o) => o.cover).length);
  const drawing = () => page.evaluate(() => ({ d: window.__pdfe.COVER.drawing, c: document.getElementById("stage").classList.contains("cover-draw") }));
  const notDrawing = async () => { const d = await drawing(); return !d.d && !d.c; };
  if (!android) {
    await goMode("sign");
    await page.evaluate(() => window.__pdfe.S.pages[0].el.scrollIntoView({ block: "start" })); await sleep(200);
    await goMode("cover");
    const d0 = await drawing();
    check(tag("entering 가리기 with a mouse starts drawing"), d0.d && d0.c, d0);
    check(tag("the box button shows it is pressed"), (await page.getAttribute("#mp-cover-box", "aria-pressed")) === "true");
    check(tag("no long toast on entering"), await page.evaluate(() => !document.querySelector(".toast")));
    const before = await covers();
    const r = await page.evaluate(() => { const q = window.__pdfe.S.pages[0].el.getBoundingClientRect(); return { l: q.left, t: q.top }; });
    await page.mouse.move(r.l + 100, r.t + 200); await page.mouse.down(); await page.mouse.move(r.l + 200, r.t + 220, { steps: 4 }); await page.mouse.move(r.l + 300, r.t + 240, { steps: 4 }); await page.mouse.up(); await sleep(250);
    const made = await page.evaluate(() => window.__pdfe.S.overlays.filter((o) => o.cover).map((o) => ({ w: o.w * window.__pdfe.S.zoom, page: o.page }))); // the 200 px drag, in screen px (the page is zoomed to fit)
    check(tag("가리기 draws by dragging"), (await covers()) === before + 1 && Math.abs(made.at(-1).w - 200) < 8 && made.at(-1).page === 0, made);
    // the pen stays on: a second drag adds a second box
    await page.mouse.move(r.l + 100, r.t + 400); await page.mouse.down(); await page.mouse.move(r.l + 200, r.t + 420, { steps: 4 }); await page.mouse.move(r.l + 300, r.t + 440, { steps: 4 }); await page.mouse.up(); await sleep(250);
    check(tag("a second drag adds a second box and drawing stays on"), (await covers()) === before + 2 && (await drawing()).d && (await drawing()).c, { n: await covers(), d: await drawing() });
    // items stay movable and selectable: press on the first box
    const it = await page.evaluate(() => { const { S } = window.__pdfe; const o = S.overlays.find((x) => x.cover); const q = document.querySelector(`.ov[data-id="${o.id}"]`).getBoundingClientRect(); return { id: o.id, x: o.x, y: o.y, cx: q.left + q.width / 2, cy: q.top + q.height / 2 }; });
    await page.mouse.click(it.cx, it.cy); await sleep(200);
    check(tag("a click on a box selects it and adds none"), (await page.evaluate(() => window.__pdfe.S.sel)) === it.id && (await covers()) === before + 2, { sel: await page.evaluate(() => window.__pdfe.S.sel), n: await covers() });
    await page.mouse.move(it.cx, it.cy); await page.mouse.down(); await page.mouse.move(it.cx + 20, it.cy + 30, { steps: 5 }); await page.mouse.up(); await sleep(250);
    const mv = await page.evaluate((id) => { const o = window.__pdfe.S.overlays.find((x) => x.id === id); return { x: o.x, y: o.y }; }, it.id);
    check(tag("a drag on a box moves it and adds none"), (await covers()) === before + 2 && (mv.x !== it.x || mv.y !== it.y), { it, mv, n: await covers() });
    await goMode("sign");
    check(tag("leaving 가리기 puts the pen away"), await notDrawing(), await drawing());
    await goMode("cover"); check(tag("re-entering draws again"), (await drawing()).d);
    await page.click("#mp-cover-box"); check(tag("the box button toggles drawing off"), (await notDrawing()) && (await page.getAttribute("#mp-cover-box", "aria-pressed")) === "false");
    await page.click("#mp-cover-box"); check(tag("and on again"), (await drawing()).d);
    await page.evaluate(() => window.__pdfe.showHome());
    check(tag("showHome stops drawing"), await notDrawing(), await drawing());
    await page.evaluate(() => { const { S, openRecord } = window.__pdfe; return openRecord(S.docs.find((d) => d.name === "six.pdf")); });
    await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6);
    await sleep(200);
    check(tag("opening a document remembered in 가리기 draws"), (await page.evaluate(() => window.__pdfe.S.mode)) === "cover" && (await drawing()).d, await drawing());
    await page.click("#mp-find"); await sleep(250);
    check(tag("a dialog opened in 가리기 pauses drawing"), (await page.evaluate(() => document.getElementById("dlg-find").open)) && (await notDrawing()), await drawing());
    await closeDlg();
    check(tag("closing it resumes drawing"), (await drawing()).d && (await drawing()).c, await drawing());
    await goMode("pages"); await page.click("#mp-pages-open"); await sleep(250);
    check(tag("pages dialog: not drawing"), await notDrawing()); await closeDlg();
    check(tag("closing a dialog outside 가리기 does not start drawing"), await notDrawing(), await drawing());
    await goMode("cover"); await page.click(`${live} [data-mode-btn=check]`); await sleep(120);
    check(tag("switching to 점검 stops drawing"), await notDrawing());
    await goMode("cover"); await page.keyboard.press("Escape"); await sleep(100);
    check(tag("Escape stops drawing"), await notDrawing());
    await page.click("#mp-find"); await sleep(250); await closeDlg();
    check(tag("a dialog opened after Escape does not bring drawing back"), await notDrawing());
  } else {
    await goMode("cover");
    check(tag("phone: entering 가리기 does not start drawing"), await notDrawing());
    const before = await covers();
    await page.tap("#mp-cover-box"); await sleep(300);
    const st = await page.evaluate(() => { const { S, SHEET } = window.__pdfe; const o = S.overlays.filter((x) => x.cover); return { n: o.length, page: o.at(-1)?.page, cur: S.cur, sel: S.sel === o.at(-1)?.id, sheet: !!SHEET.side }; });
    check(tag("상자 놓기 places a box in view"), st.n === before + 1 && st.page === st.cur && st.sel && !st.sheet, st);
    check(tag("and does not draw"), await notDrawing());
    await page.evaluate(() => window.__pdfe.select(null));
    const sc0 = await page.evaluate(() => document.getElementById("stage").scrollTop), n0 = await covers();
    const box = await page.evaluate(() => { const q = document.getElementById("stage").getBoundingClientRect(); return { x: q.left + 20, y: q.top + q.height * 0.8, y2: q.top + q.height * 0.3 }; });
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: box.x, y: box.y }] });
    for (let k = 1; k <= 8; k++) await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: box.x, y: box.y + (box.y2 - box.y) * k / 8 }] });
    await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] }); await sleep(400);
    const sc1 = await page.evaluate(() => document.getElementById("stage").scrollTop);
    check(tag("a one-finger swipe scrolls the stage and adds no box"), sc1 !== sc0 && (await covers()) === n0, { sc0, sc1, n0, n: await covers() });
  }
  check(tag("no page errors"), errors.length === 0, errors);
}

const home = await makeHome();
const srv = await startServer(home);
const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
try {
  for (const m of MODES) {
    fs.rmSync(path.join(home, "Library"), { recursive: true, force: true });
    try { await run(m, browser); } catch (e) { check(`${m}: run finished`, false, String(e?.stack || e).split("\n").slice(0, 14).join(" | ")); }
  }
  console.log(`\n${pass} passed, ${fail} failed`);
} finally { await browser.close(); srv.kill(); fs.rmSync(home, { recursive: true, force: true }); }
process.exit(fail ? 1 : 0);
