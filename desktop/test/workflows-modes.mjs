// The four editor modes (서명·도장 / 가리기 / 쪽 / 점검): the switch on desktop, the bar on the phone, the mode a document
// remembers. Runs through the dev server's desktop and Android stand-ins in a throwaway home folder.
//
//   node test/workflows-modes.mjs [--mode desktop|android] [--port 4509] [--headed]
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
const PORT = +flag("--port", 4509);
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
  check(tag("no page errors"), errors.length === 0, errors);
}

const home = await makeHome();
const srv = await startServer(home);
const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
try {
  for (const m of MODES) {
    fs.rmSync(path.join(home, "Library"), { recursive: true, force: true });
    try { await run(m, browser); } catch (e) { check(`${m}: run finished`, false, String(e?.stack || e).split("\n").slice(0, 4).join(" | ")); }
  }
  console.log(`\n${pass} passed, ${fail} failed`);
} finally { await browser.close(); srv.kill(); fs.rmSync(home, { recursive: true, force: true }); }
process.exit(fail ? 1 : 0);
