// The four editor modes (서명·도장 / 가리기 / 쪽 / 점검): the switch on desktop, the bar on the phone, the mode a document
// remembers. Runs through the dev server's desktop and Android stand-ins in a throwaway home folder.
//
//   node test/workflows-modes.mjs [--mode desktop|android] [--port 4519] [--headed]
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument, StandardFonts, rgb } from "pdf-lib";
import { startDevServer } from "./support/dev-server.mjs";
import { easyOff } from "./support/easy.mjs";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const argv = process.argv.slice(2);
const flag = (name, d) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : d; };
const MODES = flag("--mode", "both") === "both" ? ["desktop", "android"] : [flag("--mode")];
const PORT = +flag("--port", 4519);
const SHOTS = path.join(DESKTOP, "test", "out", "workflows-modes");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-modes-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  easyOff(home); // these test the editor and the Library, not the phone's steps
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  for (let k = 1; k <= 6; k++) doc.addPage([595.28, 841.89]).drawText(`PAGE ${k}`, { x: 72, y: 760, size: 20, font, color: rgb(0.1, 0.1, 0.1) });
  fs.writeFileSync(path.join(home, "Documents", "six.pdf"), await doc.save());
  const two = await PDFDocument.create(); two.addPage([595.28, 841.89]).drawText("TWO", { x: 72, y: 760, size: 20 });
  fs.writeFileSync(path.join(home, "Documents", "two.pdf"), await two.save());
  return home;
}
async function startServer(home) {
  return startDevServer({ root: ROOT, port: PORT, home });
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


// the buttons of the save toast ("Saved: …", "Sealed and saved: …", "저장했습니다: …"), not of the toasts beside it
const saveToast = (page) => page.$$eval(".toasts .toast", (ts) => { const s = ts.find((x) => /saved:|저장했습니다:/i.test(x.querySelector("span")?.textContent || "")); return s ? [...s.querySelectorAll("button")].map((b) => b.textContent) : null; });
const modeAttr = (page, sel) => page.$$eval(`${sel} [data-mode-btn]`, (bs) => bs.map((b) => b.dataset.modeBtn));
const visible = (page, sel) => page.evaluate((s) => { const e = document.querySelector(s); return !!e && getComputedStyle(e).display !== "none" && e.getBoundingClientRect().width > 0; }, sel);
const current = (page, m) => page.evaluate((m) => [...document.querySelectorAll(`[data-mode-btn="${m}"]`)].filter((b) => b.getBoundingClientRect().width > 0).map((b) => b.getAttribute("aria-current")), m);

async function run(mode, browser) {
  console.log(`\n== ${mode} ==`);
  const android = mode === "android", tag = (s) => `${mode}: ${s}`;
  const { page, errors } = await openPage(browser, mode);
  // the storage note follows the store the moment it moves to disk (the rest of the home waits for the stored state)
  const note = await page.evaluate(() => { const { t, S } = window.__pdfe; return { fs: !!S.fs, text: document.getElementById("store-info").textContent, want: t(window.__pdfe.S.desktop?.platform === "android" ? "store.mobile" : "store.disk") }; });
  check(tag("storage note: on disk as soon as the store is"), note.fs && note.text.includes(note.want.slice(0, 24)), note);
  const open = async (file) => {
    await page.evaluate((f) => { window.__shimDialogNext = [f]; }, `~/Documents/${file}`);
    await page.click(android ? "#bb-open" : "#btn-open");
    await page.waitForFunction((f) => window.__pdfe.S.view === "editor" && window.__pdfe.S.rec && window.__pdfe.S.pages.length > 0 && window.__pdfe.S.doc.name === f, file, { timeout: 8000 }).catch(async (e) => { throw new Error(JSON.stringify(await page.evaluate(() => ({ v: window.__pdfe.S.view, n: window.__pdfe.S.doc?.name, p: window.__pdfe.S.pages.length, r: !!window.__pdfe.S.rec })))); });
  };
  const live = android ? "#mode-bar" : "#mode-switch", other = android ? "#mode-switch" : "#mode-bar";
  check(tag("S.mode starts as sign, before any document"), (await page.evaluate(() => window.__pdfe.S.mode)) === "sign");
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
    const mb = await page.evaluate(() => { const m = document.getElementById("mode-bar").getBoundingClientRect(); return { bottom: m.bottom, vh: innerHeight }; });
    check(tag("mode bar ends at the bottom of the window"), Math.abs(mb.bottom - mb.vh) <= 0.5, mb);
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
  const idsPerMode = { sign: ["mp-slot-sign", "mp-slot-check", "mp-slot-photo", "mp-kiosk", "mp-form-save", "mp-many"], cover: ["mp-cover-box", "mp-find", "mp-kit"], pages: ["mp-pages-add-pdf", "mp-pages-add-img", "mp-pages-open"], check: ["mp-presend", "mp-hidden"] };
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
    // 서명·도장 at its peek shows the saved items (the first row of the library), not the add row alone
    await page.tap("#mode-bar [data-mode-btn=sign]"); await sleep(450);
    const sp = await page.evaluate(() => { const side = document.getElementById("ed-side"), body = side.querySelector(".side-body").getBoundingClientRect(), tile = document.querySelector("#lib .tile"), t = tile?.getBoundingClientRect(); return { tiles: document.querySelectorAll("#lib .tile").length, tileBottom: t?.bottom, bodyBottom: body.bottom, tileTop: t?.top, bodyTop: body.top, panel: side.dataset.panel }; });
    check(tag("phone: the 서명·도장 peek shows the first row of saved tiles"), sp.tiles > 0 && sp.panel === "sign" && sp.tileTop >= sp.bodyTop && sp.tileBottom <= sp.bodyBottom + 1, sp);
    // the sheet rests on the mode bar: only the bar pads the bottom inset
    await page.evaluate(() => document.documentElement.style.setProperty("--sab", "34px")); await sleep(100);
    const pad = await page.evaluate(() => ({ side: getComputedStyle(document.getElementById("ed-side")).paddingBottom, bar: getComputedStyle(document.getElementById("mode-bar")).paddingBottom }));
    await page.evaluate(() => document.documentElement.style.removeProperty("--sab"));
    check(tag("phone: no double safe-area inset (the sheet on the mode bar pads none)"), pad.side === "0px" && parseFloat(pad.bar) >= 34, pad);
    await page.tap("#mode-bar [data-mode-btn=sign]"); await sleep(400); // closes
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
  await goMode("cover");
  check(tag("selection survives switching into 가리기"), (await page.evaluate(() => window.__pdfe.S.sel)) === selId, await page.evaluate(() => window.__pdfe.S.sel));
  await page.evaluate(() => window.__pdfeSend.openFind()); await sleep(250); await closeDlg();
  check(tag("selection survives opening and closing a dialog in 가리기"), (await page.evaluate(() => window.__pdfe.S.sel)) === selId, await page.evaluate(() => window.__pdfe.S.sel));
  await goMode("sign");
  check(tag("selection survives going back to 서명·도장"), (await page.evaluate(() => window.__pdfe.S.sel)) === selId);
  if (android) {
    await page.evaluate(() => window.__pdfe.closeSheet(false)); await sleep(200);
    check(tag("phone: #sel-bar is there with the sheet closed"), await visible(page, "#sel-bar"));
  } else {
    const order = await page.evaluate(() => { const i = document.getElementById("inspector"), m = document.getElementById("mp-sign"); return { vis: getComputedStyle(i).display !== "none" && i.getBoundingClientRect().height > 0, above: !!(i.compareDocumentPosition(m) & Node.DOCUMENT_POSITION_FOLLOWING) && i.getBoundingClientRect().bottom <= m.getBoundingClientRect().top + 1 }; });
    check(tag("the inspector shows above the mode panel"), order.vis && order.above, order);
    await goMode("check");
    check(tag("the inspector stays with another mode's panel"), await visible(page, "#inspector") && JSON.stringify(await shown(page)) === '["#mp-check"]');
    // nothing selected: the shortcuts stay, at the foot of the panel under the mode's controls
    await page.evaluate(() => window.__pdfe.select(null)); await sleep(150);
    const sc = {};
    for (const m of ["sign", "cover", "pages", "check"]) {
      await goMode(m);
      sc[m] = await page.evaluate((m) => { const s = document.querySelector("#inspector .shortcuts"), p = document.getElementById("mp-" + m); if (!s) return null; const a = s.getBoundingClientRect(), b = p.getBoundingClientRect(); return { vis: a.width > 0 && a.height > 0, below: a.top >= b.bottom - 1 }; }, m);
    }
    check(tag("nothing selected: the shortcuts list shows below each mode's panel"), Object.values(sc).every((x) => x && x.vis && x.below), sc);
    check(tag("nothing selected: the inspector shows no heading of its own"), await page.evaluate(() => { const h = document.querySelector("#inspector > .sec-head"); return !h || h.getBoundingClientRect().height === 0; }));
    // a mode click shows the panel when it is hidden
    await page.click("#btn-side"); await sleep(200);
    const hid = await page.evaluate(() => ({ off: document.getElementById("main").classList.contains("no-side"), pref: window.__pdfe.S.prefs.editorSide }));
    await page.click(`${live} [data-mode-btn=pages]`); await sleep(200);
    const back = await page.evaluate(() => ({ off: document.getElementById("main").classList.contains("no-side"), pref: window.__pdfe.S.prefs.editorSide, pressed: document.getElementById("btn-side").getAttribute("aria-pressed"), panel: document.getElementById("mp-pages").getBoundingClientRect().width }));
    check(tag("a mode click with the side panel hidden shows the panel"), hid.off && hid.pref === false && !back.off && back.pref === true && back.pressed === "true" && back.panel > 0, { hid, back });
    // from the keyboard, focus follows into the panel
    await page.focus(`${live} [data-mode-btn=check]`); await page.keyboard.press("Enter"); await sleep(200);
    check(tag("choosing a mode with the keyboard moves focus into its panel"), await page.evaluate(() => document.activeElement?.closest("#mp-check")?.id === "mp-check"), await page.evaluate(() => document.activeElement?.id || document.activeElement?.tagName));
    await page.click(`${live} [data-mode-btn=sign]`); await sleep(150);
    check(tag("a mouse click leaves focus on the mode button"), await page.evaluate(() => !!document.activeElement?.closest("#mode-switch")));
    // 완료's tooltip says what it does, or why it is off (re-pointed: it named the 완료 menu, which is gone)
    check(tag("#btn-done's tooltip matches its state"), await page.evaluate(() => { const b = document.getElementById("btn-done"), t = window.__pdfe.t; return (b.getAttribute("data-tip") || "") === t(b.disabled ? (b.dataset.state === "saved" ? "done.saved" : "done.nothing") : "done.label"); }), await page.evaluate(() => document.getElementById("btn-done").getAttribute("data-tip")));
  }

  if (android) {
    // landscape phone: the stage keeps 40% of the height with the cover panel at its peek
    await page.evaluate(() => window.__pdfe.S.sel && window.__pdfe.select(null));
    await page.setViewportSize({ width: 880, height: 412 }); await sleep(400);
    await page.evaluate(() => window.__pdfe.closeSheet(false));
    await page.tap("#mode-bar [data-mode-btn=cover]"); await sleep(500);
    const m = await page.evaluate(() => { const st = document.getElementById("stage").getBoundingClientRect(), sd = document.getElementById("ed-side").getBoundingClientRect(); return { stageH: st.height, visible: st.height - Math.max(0, st.bottom - sd.top), vh: innerHeight, peek: sd.height, head: document.querySelector("#ed-side .sheet-head").offsetHeight }; });
    // the sheet's own floor (168 px) and 40% of the window cannot both hold at 880 x 412 (the stage is 291 px, so 40% leaves a 126 px sheet): 40% of the window wins
    check(tag("landscape: the visible stage is at least 40% of the window"), m.visible >= 0.4 * m.vh - 1, m);
    check(tag("landscape: the peek still shows the sheet's head"), m.peek >= m.head, m);
    console.log("     landscape 880x412:", JSON.stringify(m));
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
    check(tag("the box button is not a toggle (no aria-pressed)"), (await page.getAttribute("#mp-cover-box", "aria-pressed")) === null);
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
    // a click without a drag on empty page deselects and adds nothing
    await page.mouse.move(r.l + 60, r.t + 600); await page.mouse.down(); await page.mouse.up(); await sleep(250);
    check(tag("가리기: an empty-page click adds no box and clears the selection"), (await covers()) === before + 2 && (await page.evaluate(() => window.__pdfe.S.sel)) === null && (await drawing()).d, { n: await covers(), sel: await page.evaluate(() => window.__pdfe.S.sel) });
    await goMode("sign");
    check(tag("leaving 가리기 puts the pen away"), await notDrawing(), await drawing());
    await goMode("cover"); check(tag("re-entering draws again"), (await drawing()).d);
    const n1 = await covers();
    await page.click("#mp-cover-box"); await sleep(250);
    check(tag("a mouse click on 상자 놓기 adds exactly one box and the pen stays on"), (await covers()) === n1 + 1 && (await drawing()).d, { n: await covers(), n1 });
    await page.evaluate(() => window.__pdfe.select(null));
    await page.focus("#mp-cover-box"); await page.keyboard.press("Enter"); await sleep(250);
    check(tag("Enter on 상자 놓기 adds one more"), (await covers()) === n1 + 2, await covers());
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
    // (re-pointed: with a box selected the first Esc now only lets go of it; nothing selected here, so Esc puts the pen away)
    await goMode("cover"); await page.evaluate(() => window.__pdfe.select(null)); await page.keyboard.press("Escape"); await sleep(100);
    check(tag("Escape stops drawing"), await notDrawing());
    await page.click("#mp-find"); await sleep(250); await closeDlg();
    check(tag("a dialog opened after Escape does not bring drawing back"), await notDrawing());
    // finding lives in 가리기: from another mode it switches there first
    await goMode("pages");
    await page.evaluate(() => window.__pdfeSend.openFind()); await sleep(250);
    check(tag("find from another mode switches to 가리기"), (await page.evaluate(() => window.__pdfe.S.mode)) === "cover" && (await page.evaluate(() => document.getElementById("dlg-find").open)));
    await closeDlg();
    check(tag("closing find leaves the pen on, in 가리기"), (await drawing()).d, await drawing());
    await goMode("check");
    await page.evaluate(() => { window.__pdfeSend.drawByHand(0); }); await sleep(450);
    check(tag("draw by hand from another mode switches to 가리기, pen on"), (await page.evaluate(() => window.__pdfe.S.mode)) === "cover" && (await drawing()).d, { m: await page.evaluate(() => window.__pdfe.S.mode), d: await drawing() });
    await page.evaluate(() => { window.__pdfeSend.FIND.peek = false; document.querySelectorAll(".toast button").forEach((b) => b.closest(".toast")?.remove()); });
    await goMode("sign");
    check(tag("and leaving it puts the pen away"), await notDrawing());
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
  // ---- 완료, and the editor sheds ⋮, the tool strip and the bottom bar (Task 4) ----
  await page.evaluate(() => { window.__pdfe.closeSheet(false); window.__pdfe.showHome(); });
  check(tag("home: the open button is there"), await visible(page, android ? "#bb-open" : "#btn-open"));
  if (android) check(tag("home keeps the bottom bar"), await visible(page, "#bottombar"));
  await open("two.pdf");
  const strip = ["#btn-more", "#btn-export", "#btn-open", "#btn-pages", "#btn-find", "#btn-forms", "#bottombar", "#bb-save", "#bb-undo", "#bb-fit"];
  const shownStrip = [];
  for (const sel of strip) if (await visible(page, sel)) shownStrip.push(sel);
  check(tag("no ⋮ or tool strip in the editor"), shownStrip.length === 0, shownStrip);
  check(tag("#btn-done is shown, primary"), (await visible(page, "#btn-done")) && (await page.evaluate(() => document.getElementById("btn-done").classList.contains("primary"))));
  const doneText = await page.evaluate(() => [document.getElementById("btn-done").textContent.trim(), window.__pdfe.t("done.btn")]);
  check(tag("#btn-done reads done.btn"), doneText[0] === doneText[1] && !!doneText[0], doneText);
  // 완료 has one meaning, save as a file (no menu); with nothing placed there is nothing to save, so it is off and says why
  const doneSt = () => page.evaluate(() => { const b = document.getElementById("btn-done"); return { disabled: b.disabled, tip: b.getAttribute("data-tip"), state: b.dataset.state, popup: b.getAttribute("aria-haspopup") }; });
  const tr = (k) => page.evaluate((k) => window.__pdfe.t(k), k);
  let ds = await doneSt();
  check(tag("완료 is no menu button"), ds.popup === null, ds);
  check(tag("완료 is off with nothing placed, and says why"), ds.disabled && ds.state === "nothing" && ds.tip === (await tr("done.nothing")), ds);
  // the less common ways to finish live with the saved forms, in 서명·도장
  check(tag("save as form (서명·도장) is off with nothing placed"), await page.evaluate(() => document.getElementById("mp-form-save")?.disabled === true));
  const placed = () => page.evaluate(() => { document.getElementById("stage").scrollTop = 0; const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); return S.overlays.length; });
  const rect = (sel) => page.evaluate((s) => { const e = document.querySelector(s); if (!e) return null; const r = e.getBoundingClientRect(); return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, w: r.width, h: r.height }; }, sel);
  if (android) {
    await page.evaluate(() => window.__pdfe.closeSheet(false)); await sleep(150);
    check(tag("phone: no undo button while there is nothing to undo"), !(await visible(page, "#fab-undo")));
    const fixedAtBottom = () => page.evaluate(() => [...document.querySelectorAll("body *")].filter((e) => {
      const cs = getComputedStyle(e), r = e.getBoundingClientRect();
      return (cs.position === "fixed" || e.matches("#mode-bar, #bottombar, #sel-bar, #page-pill, #fab-undo, #fab-redo")) && cs.display !== "none" && cs.visibility !== "hidden" && r.width > 0 && r.height > 0 && r.bottom > innerHeight - 140 && !e.closest("dialog, .toasts") && !(e.classList.contains("tip") && !e.classList.contains("show")); // the tooltip (class tip, no id) while hidden
    }).map((e) => e.id || e.className));
    const before = await fixedAtBottom();
    check(tag("phone: one bar of chrome"), before.includes("mode-bar") && before.every((x) => ["mode-bar", "page-pill"].includes(x)), before);
    const mb = await rect("#mode-bar");
    check(tag("phone: the mode bar is flush with the bottom of the window"), Math.abs(mb.bottom - (await page.evaluate(() => innerHeight))) <= 0.5, mb);
    const n = await placed(); await sleep(250);
    await page.evaluate(() => window.__pdfe.select(null)); await sleep(150);
    const fab = await rect("#fab-undo"), bar = await rect("#mode-bar");
    check(tag("phone: undo floats above the mode bar"), (await visible(page, "#fab-undo")) && fab && fab.bottom < bar.top && fab.h >= 40, { fab, bar });
    const atBottom = await fixedAtBottom();
    check(tag("phone: with nothing selected the bottom holds the mode bar, the page pill and undo"), atBottom.every((x) => ["mode-bar", "page-pill", "fab-undo", "fab-redo"].includes(x)), atBottom);
    // a selected item: the quick actions sit above the mode bar and clear of undo
    await page.evaluate(() => { const { S, select } = window.__pdfe; select(S.overlays.at(-1).id); }); await sleep(250);
    const sb = await rect("#sel-bar"), fab2 = await rect("#fab-undo"), bar2 = await rect("#mode-bar");
    const apart = (a, b) => a.bottom <= b.top + 0.5 || b.bottom <= a.top + 0.5 || a.right <= b.left + 0.5 || b.right <= a.left + 0.5;
    check(tag("phone: #sel-bar sits above the mode bar"), (await visible(page, "#sel-bar")) && sb.bottom <= bar2.top + 0.5, { sb, bar2 });
    check(tag("phone: undo and #sel-bar do not overlap"), apart(sb, fab2) && fab2.bottom <= bar2.top, { sb, fab2 });
    // toasts clear the mode bar
    const tb = await page.evaluate(() => { const c = document.getElementById("toasts"), d = document.createElement("div"); d.style.cssText = "width:120px;height:40px"; c.append(d); const r = c.getBoundingClientRect(), m = document.getElementById("mode-bar").getBoundingClientRect(); d.remove(); return { bottom: r.bottom, barTop: m.top }; });
    check(tag("phone: toasts sit above the mode bar"), tb.bottom <= tb.barTop - 4, tb);
    await page.evaluate(() => window.__pdfe.select(null));
    await page.tap("#fab-undo"); await sleep(250);
    check(tag("phone: tapping undo takes the item back"), (await page.evaluate(() => window.__pdfe.S.overlays.length)) === n - 1, { n, now: await page.evaluate(() => window.__pdfe.S.overlays.length) });
    check(tag("phone: redo shows after undo"), await visible(page, "#fab-redo"));
    await page.tap("#fab-redo"); await sleep(250);
    check(tag("phone: tapping redo puts it back"), (await page.evaluate(() => window.__pdfe.S.overlays.length)) === n);
  } else {
    await placed(); await sleep(200);
    check(tag("desktop: no floating undo"), !(await visible(page, "#fab-undo")) && !(await visible(page, "#fab-redo")));
  }
  // with something placed, 완료 turns on and opens the save dialog directly; ⌘S does the same
  await page.evaluate(() => window.__pdfe.select(null));
  ds = await doneSt();
  check(tag("완료 turns on after a change"), !ds.disabled && ds.state === "ready" && ds.tip === (await tr("done.label")), ds);
  check(tag("save as form (서명·도장) turns on with something placed"), await page.evaluate(() => document.getElementById("mp-form-save")?.disabled === false));
  await page.click("#btn-done"); await sleep(300);
  check(tag("완료 opens the save dialog, no menu"), await page.evaluate(() => document.getElementById("dlg-save").open && !document.querySelector(".menu")));
  await closeDlg();
  if (!android) {
    await page.evaluate(() => document.getElementById("stage").focus());
    await page.keyboard.press("Meta+s"); await sleep(300);
    check(tag("⌘S still saves"), await page.evaluate(() => document.getElementById("dlg-save").open));
    await closeDlg();
  }
  // 서식으로 저장 and 여러 개 만들기 from the 서명·도장 panel (phone: from a closed sheet, as a tap on the active mode closes it)
  const openSign = async () => { if (android) { await page.evaluate(() => window.__pdfe.closeSheet(false)); await sleep(300); } await goMode("sign"); await sleep(250); };
  await openSign();
  await page.evaluate(() => document.getElementById("mp-form-save").scrollIntoView({ block: "nearest" }));
  await page.click("#mp-form-save"); await sleep(300);
  check(tag("#mp-form-save opens save as form"), await page.evaluate(() => document.getElementById("dlg-form").open)); await closeDlg();
  await openSign();
  await page.evaluate(() => document.getElementById("mp-many").scrollIntoView({ block: "nearest" }));
  await page.click("#mp-many"); await sleep(300);
  check(tag("#mp-many opens make many"), await page.evaluate(() => document.getElementById("dlg-many").open)); await closeDlg();
  if (android) await page.evaluate(() => window.__pdfe.closeSheet(false));
  // save: 완료 goes off and says it's saved; the title says so too (on the phone as well, in one short line)
  await page.click("#btn-done"); await sleep(300);
  await page.click("#save-ok");
  await page.waitForFunction(() => !document.querySelector("#btn-done .spinner") && window.__pdfe.S.rec?.export, null, { timeout: 20000 });
  await sleep(300);
  // the save toast: open, and show in Finder on the desktop; Android has no folder to show, it shares (the offer to become the
  // default PDF app, once after a save, is a toast of its own)
  const toastBtns = await saveToast(page);
  check(tag("save toast: open" + (android ? " and share, no show-in-folder" : " and show in Finder")), JSON.stringify(toastBtns) === JSON.stringify(android ? [await tr("open"), await tr("share.btn")] : [await tr("open"), "Show in Finder"]), toastBtns);
  ds = await doneSt();
  check(tag("after saving 완료 is off and says it's saved"), ds.disabled && ds.state === "saved" && ds.tip === (await tr("done.saved")), ds);
  const sub = await page.evaluate(() => { const s = document.getElementById("doc-sub"), st = s.querySelector(".fstate"), r = st?.getBoundingClientRect(); return { shown: getComputedStyle(s).display !== "none" && !!r && r.width > 0, state: st?.textContent || "", h: s.getBoundingClientRect().height, tb: document.querySelector(".titlebar").getBoundingClientRect().height }; });
  check(tag("the title shows the file state after saving"), sub.shown && sub.state === (await tr("title.same")), sub);
  if (android) {
    const vis = await page.evaluate(() => { const s = document.getElementById("doc-sub"); return [...s.childNodes].filter((n) => n.nodeType === 3 ? n.textContent.trim() : false).map((n) => { const r = document.createRange(); r.selectNode(n); return r.getBoundingClientRect().width; }); });
    check(tag("phone: the title's second line is the file state alone"), vis.every((w) => w === 0), vis);
  }
  // a change turns 완료 back on; undoing it, back to what was saved, turns it off again
  await page.evaluate(() => { const { S, act } = window.__pdfe; act(() => { S.overlays[0].x += 12; }); }); await sleep(350);
  ds = await doneSt();
  check(tag("a change after saving turns 완료 on"), !ds.disabled && ds.state === "ready", ds);
  check(tag("the title says edited since saving"), (await page.evaluate(() => document.querySelector("#doc-sub .fstate")?.textContent)) === (await tr("file.behind")));
  await page.evaluate(() => window.__pdfe.undo()); await sleep(350);
  ds = await doneSt();
  check(tag("undo back to the saved state turns 완료 off"), ds.disabled && ds.state === "saved", ds);
  if (!android) {
    await page.evaluate(() => document.getElementById("stage").focus());
    await page.keyboard.press("Meta+s"); await sleep(300);
    check(tag("⌘S still opens save when the file matches (another copy)"), await page.evaluate(() => document.getElementById("dlg-save").open));
    await closeDlg();
  }
  // 880 and 1100 px wide windows, both languages: nothing in the title bar is clipped, 완료 is whole
  if (!android) {
    for (const [w, lang] of [[880, "en"], [880, "ko"], [1100, "en"], [1100, "ko"]]) {
      await page.setViewportSize({ width: w, height: 800 });
      await page.evaluate((l) => window.__pdfe.setLang(l), lang); await sleep(300);
      const r = await page.evaluate(() => {
        const tbar = document.querySelector(".titlebar"), vw = innerWidth, bad = [];
        const kids = [...tbar.querySelectorAll(":scope > *, #tb-editor > *, #tb-editor .tb-group > *, #mode-switch > *")].filter((e) => getComputedStyle(e).display !== "none" && e.getBoundingClientRect().width > 0);
        for (const e of kids) { const q = e.getBoundingClientRect(); if (q.left < -0.5 || q.right > vw + 0.5 || (e.scrollWidth > e.clientWidth + 1 && !e.matches(".doc-name, .doc-name *, .brand"))) bad.push((e.id || e.className || e.tagName) + ":" + Math.round(q.left) + "-" + Math.round(q.right) + (e.scrollWidth > e.clientWidth + 1 ? " clipped" : "")); }
        const btns = kids.filter((e) => e.matches(".btn, button")), over = [];
        for (let a = 0; a < btns.length; a++) for (let b = a + 1; b < btns.length; b++) { const p = btns[a].getBoundingClientRect(), q = btns[b].getBoundingClientRect(); if (p.left < q.right - 0.5 && q.left < p.right - 0.5 && p.top < q.bottom - 0.5 && q.top < p.bottom - 0.5 && !btns[a].contains(btns[b]) && !btns[b].contains(btns[a])) over.push((btns[a].id || btns[a].textContent.trim()) + "/" + (btns[b].id || btns[b].textContent.trim())); }
        const d = document.getElementById("btn-done").getBoundingClientRect();
        return { sw: tbar.scrollWidth, cw: tbar.clientWidth, bad, over, done: { l: d.left, r: d.right, t: d.top, b: d.bottom, w: d.width }, vw };
      });
      check(tag(`${w} px ${lang}: the title bar does not overflow`), r.sw <= r.cw && !r.bad.length && !r.over.length, r);
      check(tag(`${w} px ${lang}: 완료 is fully visible`), r.done.w > 30 && r.done.l >= 0 && r.done.r <= r.vw && r.done.t >= 0 && r.done.b <= 56 + 1, r.done);
    }
    await page.evaluate(() => window.__pdfe.setLang("en"));
    await page.setViewportSize({ width: 1440, height: 900 });
  }
  if (android) { // the library's heading is shown in the 서명·도장 sheet, and doesn't repeat the sheet title
    await goMode("sign"); await sleep(250);
    const h = await page.evaluate(() => { const e = document.querySelector("#mp-sign .sec-lib .sec-title"), r = e?.getBoundingClientRect(), tt = document.getElementById("ed-sheet-title")?.textContent.trim(); return { text: e?.textContent.trim() || "", shown: !!r && r.width > 0 && r.height > 0, title: tt }; });
    check(tag("sign sheet: the library heading is shown and isn't the sheet title"), h.shown && h.text.length > 0 && h.text !== h.title, h);
  }
  // ---- flow review fixes ----
  await page.evaluate(() => { window.__pdfe.closeSheet(false); window.__pdfe.showHome(); });
  await open("six.pdf");
  await page.evaluate(() => { const { S, act } = window.__pdfe; act(() => { S.overlays = []; }); window.__pdfe.select(null); });
  await page.evaluate(() => window.__pdfe.setMode("sign")); await sleep(150);
  // 서명 받기 시작: while it is off, the panel says why
  const why = () => page.evaluate(() => { const b = document.getElementById("mp-kiosk"), w = document.getElementById("mp-kiosk-why"); return { off: b.disabled, why: !w.hidden && w.textContent === window.__pdfe.t("ks.needSlots"), describedBy: b.getAttribute("aria-describedby") }; });
  let w1 = await why();
  check(tag("서명 받기 off: the panel says why"), w1.off && w1.why && w1.describedBy === "mp-kiosk-why", w1);
  await page.evaluate(() => document.getElementById("mp-slot-sign").click()); await sleep(200);
  w1 = await why();
  check(tag("서명 받기 on once a box is in: the reason goes"), !w1.off && !w1.why, w1);
  // a saved form used from the panel when its items are already in place adds nothing twice
  await page.evaluate(() => window.__pdfeForms.saveFormFromDoc("flow-form")); await sleep(200);
  await page.evaluate(() => { window.__pdfe.setMode("pages"); window.__pdfe.setMode("sign"); }); await sleep(200); // the panel lists it
  const nBefore = await page.evaluate(() => window.__pdfe.S.overlays.length);
  await page.evaluate(() => [...document.querySelectorAll("#mp-forms-list button")].find((b) => b.title === "flow-form").click()); await sleep(250);
  check(tag("using a form already in place adds nothing, and says so"), (await page.evaluate(() => window.__pdfe.S.overlays.length)) === nBefore && (await page.evaluate(() => [...document.querySelectorAll(".toast span")].some((x) => x.textContent === window.__pdfe.t("form.already", { name: "flow-form" })))));
  await page.evaluate(() => { const { S, act } = window.__pdfe; act(() => { S.overlays = []; }); });
  await page.evaluate(() => [...document.querySelectorAll("#mp-forms-list button")].find((b) => b.title === "flow-form").click()); await sleep(250);
  check(tag("…and places it when it isn't"), (await page.evaluate(() => window.__pdfe.S.overlays.length)) === nBefore);
  // the text dialog's button says the item is also placed (editor) — not "Add to Library"
  await page.evaluate(() => document.querySelector("#mp-sign [data-add=text]").click()); await sleep(250);
  check(tag("text dialog in the editor: the button says add and place"), await page.evaluate(() => document.getElementById("dlg-text").open && document.getElementById("txt-save").textContent === window.__pdfe.t("lib.addPlace")));
  await closeDlg();
  // put on every page: the toast has an undo button, not a shortcut in words
  await page.evaluate(() => { const { S, placeAsset, select } = window.__pdfe; placeAsset(S.samples[0], 0); select(S.overlays.at(-1).id); }); await sleep(200);
  const nAll = await page.evaluate(() => window.__pdfe.S.overlays.length);
  await page.evaluate(() => [...document.querySelectorAll("#inspector button")].find((b) => b.textContent.trim() === window.__pdfe.t("insp.all")).click()); await sleep(250);
  const undoLabel = await page.evaluate(() => window.__pdfe.t("undo"));
  const allToast = await page.evaluate((u) => [...document.querySelectorAll(".toast")].map((x) => ({ text: x.querySelector("span").textContent, undo: [...x.querySelectorAll("button")].some((b) => b.textContent === u) })).find((x) => x.text === window.__pdfe.t("insp.allDone", { n: 5 })), undoLabel);
  check(tag("every page: the toast offers undo as a button, no ⌘Z in words"), !!allToast?.undo && !/⌘Z/.test(allToast.text), allToast);
  await page.evaluate((u) => [...document.querySelectorAll(".toast button")].find((b) => b.textContent === u).click(), undoLabel); await sleep(200);
  check(tag("…and its undo takes the copies back"), (await page.evaluate(() => window.__pdfe.S.overlays.length)) === nAll);
  if (!android) {
    // 가리기: Esc first lets go of the box just drawn (the pen stays on), then puts the pen away; the hint offers it back
    await page.evaluate(() => window.__pdfe.select(null));
    await goMode("cover"); await sleep(200);
    const pr = await page.evaluate(() => { const p = window.__pdfe.S.pages[0].el.getBoundingClientRect(); return { x: p.left + p.width * 0.3, y: p.top + Math.min(p.height, innerHeight - p.top) * 0.4 }; });
    await page.mouse.move(pr.x, pr.y); await page.mouse.down(); await page.mouse.move(pr.x + 120, pr.y + 40, { steps: 6 }); await page.mouse.up(); await sleep(200);
    const cv = () => page.evaluate(() => { const h = document.getElementById("mp-cover-hint"); return { drawing: window.__pdfe.COVER.drawing, sel: !!window.__pdfe.S.sel, hint: h.firstChild.textContent, pen: !document.getElementById("mp-cover-pen").hidden }; });
    const c0 = await cv();
    await page.keyboard.press("Escape"); await sleep(150);
    const c1 = await cv();
    check(tag("가리기: the first Esc lets go of the box, the pen stays on"), c0.sel && c0.drawing && !c1.sel && c1.drawing && !c1.pen, { c0, c1 });
    await page.keyboard.press("Escape"); await sleep(150);
    const c2 = await cv();
    check(tag("가리기: the next Esc puts the pen away and the hint says so, with a way back"), !c2.drawing && c2.pen && c2.hint === (await tr("mp.cover.off")), c2);
    await page.click("#mp-cover-pen"); await sleep(150);
    const c3 = await cv();
    check(tag("가리기: “Draw again” turns the pen back on"), c3.drawing && !c3.pen && c3.hint === (await tr("mp.cover.draw")), c3);
    await goMode("sign");
  }

  // screenshots of each mode, to look at
  fs.mkdirSync(SHOTS, { recursive: true });
  await page.evaluate(() => window.__pdfe.closeSheet(false));
  for (const m of ["sign", "cover", "pages", "check"]) {
    await goMode(m); await sleep(250);
    await page.screenshot({ path: path.join(SHOTS, `${mode}-${m}.png`) });
    if (android) { await page.evaluate(() => window.__pdfe.closeSheet(false)); await sleep(450); await page.screenshot({ path: path.join(SHOTS, `${mode}-${m}-closed.png`) }); }
  }
  if (android) { // the narrowest phone, in English (the longest labels): one shot with the sheet at its peek
    await page.setViewportSize({ width: 360, height: 780 });
    await page.evaluate(() => { window.__pdfe.closeSheet(false); window.__pdfe.setLang("en"); }); await sleep(300);
    await goMode("cover"); await sleep(450);
    await page.screenshot({ path: path.join(SHOTS, "android-360x780-en.png") });
  }
  check(tag("no page errors"), errors.length === 0, errors);
}

// iOS: the native frame's dev server reports the Mac (darwin), so the shell says &os=ios (or __frameConfig.platform):
// the Files app, "device", the phone wording, 공유 for "show in folder" (the shell opens the share sheet). In the native
// frame (html.native-shell, --native-top) the example's notice starts under the frame's bar and scrolls away with the
// document, so it never sits where the frame's toast banners hang.
async function runIos(browser) {
  console.log("\n== ios ==");
  const tag = (s) => `ios: ${s}`;
  const ctx = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "ko-KR" });
  await ctx.route(/^https?:\/\//, (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${PORT}/`)) return route.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
    return route.abort();
  });
  const page = await ctx.newPage(), errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(`http://localhost:${PORT}/?desktop=1&standalone=1&mobile=1&os=ios`);
  await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  const w = await page.evaluate(() => { const { t } = window.__pdfe; return { cls: document.documentElement.classList.contains("is-ios"), showIn: t("showIn"), col: t("home.col.file"), explain: t("home.explain.file"), empty: t("home.empty.p"), sample: t("sample.bar"), reveal: t("home.reveal"), pinning: t("ks.pinning"), store: document.getElementById("store-info").textContent, mobileStore: t("store.mobile") }; });
  check(tag("is-ios, and 'show in folder' is 공유"), w.cls && w.showIn === "공유" && w.reveal === "원본 PDF 공유", w);
  check(tag("the file manager is 파일 앱"), w.col === "저장한 파일 (파일 앱)" && w.explain.includes("파일 앱에") && !/Finder/.test(w.col + w.explain), w);
  check(tag("no window to drop on"), !/창에|끌어다/.test(w.empty + w.sample), [w.empty, w.sample]);
  check(tag("storage says it's in the app, no folder to show"), w.store.includes(w.mobileStore.slice(0, 20)) && !mentionsMac(w.store), w.store);
  check(tag("kiosk: Guided Access, not Android's app pinning"), /사용법 유도/.test(w.pinning), w.pinning);
  await page.evaluate(() => {
    const s = document.createElement("style"); // what the frames do themselves: pad the pages under their bars
    s.textContent = "html.native-shell .pages { padding-top: calc(12px + var(--native-top)) !important; }";
    document.head.append(s); document.documentElement.classList.add("native-shell"); document.documentElement.style.setProperty("--native-top", "100px");
  });
  await page.evaluate(() => window.__pdfe.loadExample("freelance"));
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.doc?.isSample);
  const at = (y) => page.evaluate(async (y) => {
    const st = document.getElementById("stage"); st.scrollTop = y; await new Promise((r) => setTimeout(r, 150));
    const b = document.getElementById("sample-bar"), r = b.getBoundingClientRect(), p = document.querySelector(".page").getBoundingClientRect();
    return { pos: getComputedStyle(b).position, top: Math.round(r.top - st.getBoundingClientRect().top), bottom: Math.round(r.bottom - st.getBoundingClientRect().top), page: Math.round(p.top - st.getBoundingClientRect().top), scroll: st.scrollTop };
  }, y);
  const a0 = await at(0);
  check(tag("native frame: the example's notice starts under --native-top, the page under it"), a0.top >= 100 && a0.top <= 116 && a0.page >= a0.bottom + 8 && a0.page <= a0.bottom + 24, a0);
  const a1 = await at(300);
  check(tag("native frame: the notice scrolls away with the document"), a1.pos === "static" && a1.top === a0.top - a1.scroll, a1);
  check(tag("no page errors"), errors.length === 0, errors);
  await ctx.close();

  // the other channel (window.__frameConfig.platform, here over a shim that offers desktop.defaultApp as the Mac does):
  // a save says 열기 · 공유, and iOS gets no offer to become the default PDF app (it has no such setting)
  const ctx2 = await browser.newContext({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "ko-KR" });
  await ctx2.route(/^https?:\/\//, (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${PORT}/`)) return route.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
    return route.abort();
  });
  await ctx2.addInitScript(() => { window.__frameConfig = { platform: "ios" }; });
  fs.rmSync(path.join(home, "Library"), { recursive: true, force: true }); easyOff(home); // a first save in a fresh store
  const p2 = await ctx2.newPage(), errors2 = [];
  p2.on("pageerror", (e) => errors2.push(String(e)));
  await p2.goto(`http://localhost:${PORT}/?desktop=1&standalone=1&mobile=1`);
  await p2.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  check(tag("__frameConfig.platform names iOS too"), await p2.evaluate(() => document.documentElement.classList.contains("is-ios") && window.__pdfe.t("showIn") === "공유" && !!window.__pdfe.S.desktop.defaultApp));
  await p2.evaluate(() => { window.__shimDialogNext = ["~/Documents/two.pdf"]; });
  await p2.click("#bb-open");
  await p2.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.rec && window.__pdfe.S.doc?.name === "two.pdf", null, { timeout: 8000 });
  await p2.evaluate(() => { const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); }); await sleep(300);
  await p2.click("#btn-done"); await sleep(300);
  await p2.fill("#save-name", "ios-share-check"); // a name no other run has saved
  await p2.click("#save-ok");
  await p2.waitForFunction(() => [...document.querySelectorAll(".toasts .toast span")].some((x) => /saved:|저장했습니다:/i.test(x.textContent)), null, { timeout: 20000 });
  const btns = await saveToast(p2);
  await sleep(2500); // the default-app offer follows a save once the save dialog is gone
  const toasts = await p2.$$eval(".toasts .toast span", (ss) => ss.map((x) => x.textContent));
  const want = await p2.evaluate(() => [window.__pdfe.t("open"), window.__pdfe.t("showIn")]);
  check(tag("save toast: open · share"), JSON.stringify(btns) === JSON.stringify(want) && /^(공유|Share)$/.test(want[1]), { btns, want });
  const ask = await p2.evaluate(() => window.__pdfe.t("dflt.ask"));
  const asked = await p2.evaluate(() => JSON.stringify(window.__shimLog || []).includes("defaultApp.check"));
  check(tag("no offer to become the default PDF app (not even asked)"), !toasts.includes(ask) && !asked, { toasts, asked });
  check(tag("no page errors (save)"), errors2.length === 0, errors2);
  await ctx2.close();
}
function mentionsMac(s) { return /Finder|\/Library\//.test(s); }

const home = await makeHome();
const srv = await startServer(home);
const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
try {
  for (const m of MODES) {
    for (const c of browser.contexts()) await c.close(); // the run before must not go on writing into the new store
    fs.rmSync(path.join(home, "Library"), { recursive: true, force: true }); easyOff(home);
    try { await run(m, browser); } catch (e) { check(`${m}: run finished`, false, String(e?.stack || e).split("\n").slice(0, 14).join(" | ")); }
  }
  if (MODES.includes("desktop")) try { await runIos(browser); } catch (e) { check("ios: run finished", false, String(e?.stack || e).split("\n").slice(0, 14).join(" | ")); }
  console.log(`\n${pass} passed, ${fail} failed`);
} finally { await browser.close(); srv.kill(); fs.rmSync(home, { recursive: true, force: true }); }
process.exit(fail ? 1 : 0);
