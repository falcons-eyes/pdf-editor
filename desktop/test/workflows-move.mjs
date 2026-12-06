// Moving a placed stamp or signature to another page: drag it across pages (the view scrolls when the pointer
// holds at the top or bottom edge, so a far page can be reached), and "Move to page…" in the item's actions.
// Runs the page through the dev server's desktop and Android stand-ins, with a mouse on desktop and real touch
// events (CDP Input.dispatchTouchEvent) on Android. Everything runs in a throwaway home folder.
//
//   node test/workflows-move.mjs [--mode desktop|android] [--port 4503] [--headed]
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
const PORT = +flag("--port", 4503);
const SHOTS = path.join(DESKTOP, "test", "out", "workflows");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-move-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  for (let k = 1; k <= 6; k++) doc.addPage([595.28, 841.89]).drawText(`PAGE ${k}`, { x: 72, y: 760, size: 20, font, color: rgb(0.1, 0.1, 0.1) });
  fs.writeFileSync(path.join(home, "Documents", "six.pdf"), await doc.save());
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

const item = (page) => page.evaluate(() => { const o = window.__pdfe.S.overlays[0]; return o && { id: o.id, page: o.page, x: o.x, y: o.y, w: o.w, h: o.h }; });
const centerOf = (page, id) => page.evaluate((id) => { const r = document.querySelector(`.ov[data-id="${id}"]`).getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }, id);
const stageBox = (page) => page.evaluate(() => { const r = document.getElementById("stage").getBoundingClientRect(); return { top: r.top, bottom: r.bottom, left: r.left, right: r.right }; });

// a pointer that can press, move in steps, hold and lift: the mouse on desktop, one finger on Android
function pointer(page, cdp, android) {
  let at = null;
  const touch = (type, x, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y, id: 1, radiusX: 4, radiusY: 4, force: 1 }] });
  return {
    async down(x, y) { at = { x, y }; if (android) await touch("touchStart", x, y); else { await page.mouse.move(x, y); await page.mouse.down(); } },
    async move(x, y, steps = 12) {
      for (let k = 1; k <= steps; k++) {
        const px = at.x + ((x - at.x) * k) / steps, py = at.y + ((y - at.y) * k) / steps;
        if (android) await touch("touchMove", px, py); else await page.mouse.move(px, py);
        await sleep(16);
      }
      at = { x, y };
    },
    // keep the pointer where it is for `ms`, nudging it by a pixel now and then as a held finger does
    async hold(ms) { const end = Date.now() + ms; let k = 0; while (Date.now() < end) { const y = at.y + ((k++ % 2) ? 0.5 : -0.5); if (android) await touch("touchMove", at.x, y); else await page.mouse.move(at.x, y); await sleep(50); } },
    async up() { if (android) await touch("touchEnd"); else await page.mouse.up(); },
    async tap(x, y) { if (android) { await page.touchscreen.tap(x, y); } else { await page.mouse.click(x, y); } },
  };
}

async function run(mode, browser) {
  console.log(`\n== ${mode} ==`);
  const android = mode === "android", tag = (s) => `${mode}: ${s}`;
  const { ctx, page, errors } = await openPage(browser, mode);
  const cdp = await ctx.newCDPSession(page);
  const ptr = pointer(page, cdp, android);
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/six.pdf"]; });
  await page.click(android ? "#bb-open" : "#btn-open");
  await page.waitForFunction(() => window.__pdfe.S.pages.length === 6 && window.__pdfe.S.rec);
  await page.evaluate((z) => window.__pdfe.setZoom(z), android ? 0.6 : 0.5);
  await page.evaluate(() => { document.getElementById("stage").scrollTop = 0; const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); });
  await sleep(300);
  let o = await item(page);
  check(tag("a stamp placed on page 1"), o && o.page === 0, o);

  // 1. drag it down into page 2 (the next page, on screen)
  if (android) { const c = await centerOf(page, o.id); await ptr.tap(c.x, c.y); await sleep(350); } // a finger selects first
  let c = await centerOf(page, o.id);
  const p2 = await page.evaluate(() => { const r = window.__pdfe.S.pages[1].el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + 120 }; });
  const sb = await stageBox(page);
  if (p2.y < sb.bottom - 80) {
    await ptr.down(c.x, c.y); await ptr.move(p2.x, p2.y); await ptr.up(); await sleep(250);
    o = await item(page);
    check(tag("dragged into the next page"), o.page === 1, o);
    const cc = await centerOf(page, o.id);
    check(tag("…and it lands under the pointer (not at an edge of the new page)"), Math.abs(cc.y - p2.y) < 6 && Math.abs(cc.x - p2.x) < 6, { cc, p2 });
  } else check(tag("page 2 on screen for the first drag"), false, { p2, sb });

  // 2. drag it to page 5: hold at the bottom edge, the view scrolls until page 5 is under the finger
  await page.evaluate((id) => document.querySelector(`.ov[data-id="${id}"]`).scrollIntoView({ block: "center" }), o.id); await sleep(250);
  c = await centerOf(page, o.id);
  const before = await page.evaluate(() => document.getElementById("stage").scrollTop);
  await ptr.down(c.x, c.y);
  await ptr.move(c.x, sb.bottom - 12);
  let reached = false;
  for (let k = 0; k < 60 && !reached; k++) {
    await ptr.hold(100);
    reached = await page.evaluate(() => { const S = window.__pdfe.S; return S.overlays[0].page >= 4; });
  }
  const scrolled = (await page.evaluate(() => document.getElementById("stage").scrollTop)) - before;
  check(tag("holding at the bottom edge scrolls the view"), scrolled > 400, { scrolled });
  check(tag("the drag reached page 5 while held at the edge"), reached);
  // back off the edge and let go: it stays on the page under the finger
  await ptr.move(c.x, sb.bottom - 100, 4);
  const under = await page.evaluate((y) => window.__pdfe.S.pages.findIndex((p) => { const r = p.el.getBoundingClientRect(); return y >= r.top - 12 && y <= r.bottom + 12; }), sb.bottom - 100);
  await ptr.up(); await sleep(300);
  o = await item(page);
  check(tag("let go on the page under the finger"), o.page >= 3 && (under < 0 || o.page === under), { o, under });
  const onScreen = await page.evaluate((id) => { const r = document.querySelector(`.ov[data-id="${id}"]`).getBoundingClientRect(), s = document.getElementById("stage").getBoundingClientRect(); return r.bottom > s.top && r.top < s.bottom; }, o.id);
  check(tag("the item stays under the finger after the scroll"), onScreen);
  const far = o.page;

  // 3. one undo puts it back where the drag started (one step for the whole drag, scrolling included)
  await page.click(android ? "#fab-undo" : "#btn-undo"); await sleep(250);
  o = await item(page);
  check(tag("undo: the long drag is one step"), o.page === 1, o);
  await page.click(android ? "#fab-redo" : "#btn-redo"); await sleep(250);
  o = await item(page);
  check(tag("redo: back on the far page"), o.page === far, o);

  // 4. up again: hold at the top edge until page 1
  await page.evaluate((id) => document.querySelector(`.ov[data-id="${id}"]`).scrollIntoView({ block: "center" }), o.id); await sleep(250);
  if (android) { const cc = await centerOf(page, o.id); await ptr.tap(cc.x, cc.y); await sleep(350); }
  c = await centerOf(page, o.id);
  await ptr.down(c.x, c.y);
  await ptr.move(c.x, sb.top + 12);
  // hold until the view is at the top, then let go just below the edge zone: that is page 1
  for (let k = 0; k < 80; k++) { await ptr.hold(100); if (await page.evaluate(() => document.getElementById("stage").scrollTop === 0)) break; }
  await ptr.move(c.x, sb.top + 110, 4); await ptr.up(); await sleep(300);
  o = await item(page);
  check(tag("holding at the top edge brings it back to page 1"), o.page === 0, o);

  if (android) {
    // a small stamp stays grabbable by its body: the corner handles' finger areas don't cover its middle
    await page.evaluate(() => window.__pdfe.setZoom(0.5)); await sleep(300);
    await page.evaluate((id) => document.querySelector(`.ov[data-id="${id}"]`).scrollIntoView({ block: "center" }), o.id); await sleep(250);
    const body = await page.evaluate((id) => {
      const n = document.querySelector(`.ov[data-id="${id}"]`), r = n.getBoundingClientRect();
      const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
      const q = document.elementFromPoint(r.left + r.width * 0.2, r.top + r.height / 2);
      return { mid: hit?.dataset?.h || (hit?.closest(".ov") ? "body" : hit?.className), side: q?.dataset?.h || (q?.closest(".ov") ? "body" : q?.className), w: r.width, h: r.height };
    }, o.id);
    check(tag("a small stamp's middle and sides are the body, not a handle"), body.mid === "body" && body.side === "body", body);
    await page.evaluate(() => window.__pdfe.setZoom(0.6)); await sleep(300);
    await page.evaluate((id) => document.querySelector(`.ov[data-id="${id}"]`).scrollIntoView({ block: "center" }), o.id); await sleep(250);
    // while it is dragged the quick-actions bar steps aside and the page number shows
    const cc = await centerOf(page, o.id);
    await ptr.down(cc.x, cc.y); await ptr.move(cc.x + 10, cc.y + 60, 6);
    const during = await page.evaluate(() => ({ bar: getComputedStyle(document.getElementById("sel-bar")).opacity, pill: document.getElementById("page-pill").textContent, pillShown: getComputedStyle(document.getElementById("page-pill")).display !== "none" }));
    await ptr.up(); await sleep(300);
    const after = await page.evaluate(() => getComputedStyle(document.getElementById("sel-bar")).opacity);
    check(tag("dragging: the quick-actions bar steps aside, the page number shows"), during.bar === "0" && during.pillShown && /^\d+ \/ 6$/.test(during.pill), during);
    check(tag("…and the bar comes back after"), after === "1", after);
    // the quick-actions bar has Move to page
    check(tag("quick-actions bar has Move to page"), await page.evaluate(() => { const b = document.getElementById("sb-move"); return !!b && !b.hidden; }));
    // the item's actions are rows a finger can hit
    await page.evaluate(() => window.__pdfe.openItemMenu(window.__pdfe.S.overlays[0], { x: 200, y: 300 }));
    const rows = await page.evaluate(() => [...document.querySelectorAll(".menu [role^=menuitem]")].map((e) => Math.round(e.getBoundingClientRect().height)));
    check(tag("menu rows at least 48 px on touch"), rows.length && rows.every((h) => h >= 48), rows);
    await page.keyboard.press("Escape"); await sleep(200);
  }

  // 5. "Move to page…" in the item's actions: page 6, same spot on the page, one undo step
  o = await item(page);
  const rel = { x: o.x, y: o.y };
  await page.evaluate(() => window.__pdfe.openItemMenu(window.__pdfe.S.overlays[0], { x: 200, y: 300 }));
  const label = await page.evaluate(() => window.__pdfe.t("insp.move"));
  await page.getByRole("menuitem", { name: label }).click();
  await page.waitForSelector("#dlg-move[open]");
  fs.mkdirSync(SHOTS, { recursive: true }); await page.screenshot({ path: path.join(SHOTS, `${mode}-move-to-page.png`) });
  await page.fill("#move-page", "6");
  await page.click("#move-ok");
  await page.waitForFunction(() => !document.getElementById("dlg-move").open);
  await sleep(500);
  o = await item(page);
  check(tag("Move to page: on page 6 at the same spot"), o.page === 5 && Math.abs(o.x - rel.x) < 0.5 && Math.abs(o.y - rel.y) < 0.5, o);
  const visible = await page.evaluate((id) => { const r = document.querySelector(`.ov[data-id="${id}"]`).getBoundingClientRect(), s = document.getElementById("stage").getBoundingClientRect(); return r.bottom > s.top && r.top < s.bottom; }, o.id);
  check(tag("Move to page: the view follows the item"), visible);
  await page.click(android ? "#fab-undo" : "#btn-undo"); await sleep(250);
  check(tag("Move to page: one undo step"), (await item(page)).page === 0);
  // a page number out of range keeps the dialog open and says why
  await page.evaluate(() => window.__pdfe.openItemMenu(window.__pdfe.S.overlays[0], { x: 200, y: 300 }));
  await page.getByRole("menuitem", { name: label }).click();
  await page.fill("#move-page", "9");
  await page.click("#move-ok");
  await sleep(200);
  check(tag("Move to page: 9 of 6 is refused"), await page.evaluate(() => document.getElementById("dlg-move").open && window.__pdfe.S.overlays[0].page === 0 && !!document.getElementById("move-page").getAttribute("aria-invalid")));
  await page.keyboard.press("Escape");

  // 6. Korean words exist for the new controls
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  check(tag("Korean words for Move to page"), await page.evaluate(() => window.__pdfe.t("insp.move") !== "insp.move" && /쪽/.test(window.__pdfe.t("insp.move"))));
  check(tag("no page errors"), errors.length === 0, errors.slice(0, 5));
  await ctx.close();
}

(async () => {
  const home = await makeHome();
  const srv = await startServer(home);
  const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
  try {
    for (const m of MODES) {
      fs.rmSync(path.join(home, "Library"), { recursive: true, force: true });
      try { await run(m, browser); } catch (e) { check(`${m}: run finished`, false, String(e?.stack || e).split("\n").slice(0, 4).join(" | ")); }
    }
  } finally { await browser.close(); srv.kill(); fs.rmSync(home, { recursive: true, force: true }); }
  console.log(`\n${pass} passed, ${fail} failed`);
  process.exit(fail ? 1 : 0);
})();
