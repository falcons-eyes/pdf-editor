// The native frames' mirror scripts (web/native-frame/: core.js, panel.js, overlays.js) against the page, in the three
// layouts the frames host: desktop (macOS), compact (iOS-style phone layout) and Android. The scripts read the page's
// DOM, so any change to its sheets, menus, dialogs or toasts runs this first. A recording adapter stands in for the
// native side and keeps every post.
//
//   node test/workflows-native-frame.mjs [--layout desktop|compact|android] [--port 4527] [--headed]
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
const LAYOUTS = flag("--layout") ? [flag("--layout")] : ["desktop", "compact", "android"];
const PORT = +flag("--port", 4527);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-frame-"));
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

const VIEW = {
  desktop: { ctx: { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, locale: "en-US" }, q: "desktop=1&standalone=1" },
  compact: { ctx: { viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "en-US" }, q: "desktop=1&standalone=1&mobile=1" },
  android: { ctx: { viewport: { width: 412, height: 880 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, locale: "en-US" }, q: "desktop=1&standalone=1&sandboxed=1&os=android&mobile=1" },
};
const FILES = ["core.js", "panel.js", "overlays.js"];
const frameSource = () => FILES.map((f) => fs.readFileSync(path.join(ROOT, "web", "native-frame", f), "utf8")).join("\n;\n");
// the recording adapter: every post is kept as [name, raw string, sequence number]
const ADAPTER = `window.__posts = []; window.__postSeq = 0;
window.__nativePost = (n, v) => window.__posts.push([n, typeof v === "string" ? v : JSON.stringify(v), ++window.__postSeq]);`;

const STATE_KEYS = ["view", "title", "subtitle", "mode", "modes", "doneLabel", "doneDisabled", "doneItems", "openLabel", "homeLabel",
  "undoLabel", "redoLabel", "canUndo", "canRedo", "zoom", "stPage", "stItems", "stInstall", "langs", "langLabel", "aboutLabel",
  "privateLabel", "privateTip", // macOS PageState (spikes/mac-native-shell/Sources/SealworksShell/Shell.swift)
  "doneHidden", "backLabel", "moreLabel", "zoomIn", "zoomOut", "pill", "selBar", "libLabel", "libOpen", "verifyLabel", "verifyShown", "dark"]; // Android Model.kt

async function newPage(browser, layout, atStart) {
  const ctx = await browser.newContext(VIEW[layout].ctx);
  await ctx.route(/^https?:\/\//, (route) => {
    const u = route.request().url();
    if (u.startsWith(`http://localhost:${PORT}/`)) return route.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
    return route.abort();
  });
  if (atStart) await ctx.addInitScript({ content: ADAPTER + "\n" + frameSource() });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error" && !/net::ERR_FAILED|Failed to load resource/.test(m.text())) errors.push(m.text()); });
  await page.goto(`http://localhost:${PORT}/?${VIEW[layout].q}`);
  await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
  await page.evaluate(() => window.__pdfe.setLang("en"));
  return { ctx, page, errors };
}

// the newest post named `name` after sequence number `after`, waiting up to 2 s; raw string or undefined
async function lastRaw(page, name, after = 0, test = () => true) {
  for (let i = 0; i < 40; i++) {
    const hit = await page.evaluate(([n, a]) => window.__posts.filter((p) => p[0] === n && p[2] > a).map((p) => p[1]), [name, after]);
    for (let k = hit.length - 1; k >= 0; k--) if (test(hit[k])) return hit[k];
    await sleep(50);
  }
  return undefined;
}
const last = async (page, name, after, test = () => true) => {
  const raw = await lastRaw(page, name, after, (r) => { try { return test(JSON.parse(r)); } catch { return false; } });
  return raw === undefined ? undefined : JSON.parse(raw);
};
const mark = (page) => page.evaluate(() => window.__postSeq);
const refs = (nodes, out = []) => { for (const n of nodes || []) { if (n?.ref) out.push(n.ref); refs(n?.items, out); } return out; };

async function run(layout, browser) {
  console.log(`\n== ${layout} ==`);
  const tag = (s) => `${layout}: ${s}`;
  const { ctx, page, errors } = await newPage(browser, layout, false);
  try {
    const openBefore = await page.evaluate(async () => { window.__desk = await window.claude.use("desktop"); window.__openBefore = window.__desk?.dialog?.open; return typeof window.__openBefore; });
    await page.evaluate(ADAPTER);
    await page.evaluate(frameSource());

    const st = await last(page, "state", 0);
    check(tag("state carries every key both frames read"), !!st && STATE_KEYS.every((k) => k in st), st ? STATE_KEYS.filter((k) => !(k in st)) : "no state post");
    check(tag("home state"), st?.view === "home" && JSON.stringify(st.modes?.map((m) => m.id)) === '["sign","cover","pages","check"]', st && { view: st.view, modes: st.modes });
    check(tag("dialog.open untouched without __nativePick"), openBefore === "function" && await page.evaluate(async () => { await new Promise((r) => setTimeout(r, 300)); return window.__desk.dialog.open === window.__openBefore; }));

    // a toast: the page's own "open a document first", from placing an item with no document open
    let m0 = await mark(page);
    const firstText = await page.evaluate(() => window.__pdfe.t("open.first"));
    await page.evaluate(() => window.__pdfe.placeAsset());
    const ts = await last(page, "toast", m0, (x) => Array.isArray(x) && x.some((t) => t.text === firstText));
    check(tag("toast mirrored"), !!ts, await lastRaw(page, "toast", m0));

    // open six.pdf the way each layout does
    m0 = await mark(page);
    await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/six.pdf"]; });
    const opener = await page.evaluate(() => ["#bb-open", "#btn-open"].find((s) => { const e = document.querySelector(s); return e && e.getBoundingClientRect().width > 0; }));
    await page.click(opener);
    await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 6, null, { timeout: 10000 });
    const st2 = await last(page, "state", m0, (s) => s.view === "editor" && /six/.test(s.title + s.subtitle));
    check(tag("editor state"), !!st2, await lastRaw(page, "state", m0));

    // the side panel follows the mode; in the phone layouts it is a sheet that must be open
    m0 = await mark(page);
    const bar = await page.evaluate(() => ["#mode-bar", "#mode-switch"].find((s) => { const e = document.querySelector(s); return e && e.getBoundingClientRect().width > 0; }));
    await page.click(`${bar} [data-mode-btn=cover]`);
    if (layout !== "desktop" && !(await page.evaluate(() => window.__pdfe.SHEET.side))) await page.evaluate(() => window.__pdfe.openSheet());
    const coverTitle = await page.evaluate(() => window.__pdfe.t("mode.cover"));
    const p = await last(page, "panel", m0, (x) => x.title === coverTitle && x.nodes?.length > 0 && x.open === (layout !== "desktop"));
    check(tag("panel follows the mode"), p?.side === "ed-side" && p.title === coverTitle && p.nodes.length > 0, p ? { side: p.side, title: p.title, n: p.nodes?.length } : await lastRaw(page, "panel", m0));
    check(tag("panel open flag"), p?.open === (layout !== "desktop"), p?.open);
    const dead = p ? await page.evaluate((rs) => rs.filter((r) => !document.querySelector(`[data-nref="${r}"]`)), refs(p.nodes)) : ["no panel"];
    check(tag("every panel ref is a live element"), dead.length === 0 && refs(p?.nodes).length > 0, dead);
    if (layout !== "desktop") await page.evaluate(() => window.__pdfe.closeSheet());

    // 완료 menu
    m0 = await mark(page);
    await page.evaluate(() => document.getElementById("btn-done").click());
    const exportLabel = await page.evaluate(() => window.__pdfe.t("export.btn"));
    const m = await last(page, "menu", m0);
    check(tag("완료 menu mirrored"), !!m && m.items.some((i) => i.label === exportLabel) && m.items.every((i) => i.t !== "item" || i.ref), m);
    if (m) await page.evaluate((r) => window.__shellMenu(r, null), m.ref);
    await sleep(300);
    const left = await page.evaluate((a) => ({ open: [...document.querySelectorAll(".menu")].map((e) => e.dataset.nref), menus: window.__posts.filter((x) => x[0] === "menu" && x[2] > a).length }), m0);
    check(tag("menu closes through __shellMenu"), left.open.length === 0, { ...left, posted: m?.ref });

    // a mirrored dialog
    m0 = await mark(page);
    await page.evaluate(() => window.__pdfe.openAbout());
    const d = await last(page, "dialog", m0, (x) => x && x.id === "dlg-about");
    check(tag("mirrored dialog"), !!d && !!d.title && Array.isArray(d.body), d && { id: d.id, title: d.title });
    m0 = await mark(page);
    await page.evaluate(() => document.getElementById("dlg-about").close());
    check(tag("dialog closes"), (await lastRaw(page, "dialog", m0)) === "null", await lastRaw(page, "dialog", m0));

    // labels come from the page's string table
    m0 = await mark(page);
    await page.evaluate(() => window.__pdfe.setLang("ko"));
    const koSign = await page.evaluate(() => window.__pdfe.t("mode.sign"));
    const st3 = await last(page, "state", m0, (s) => s.modes?.[0]?.label === koSign);
    check(tag("labels follow setLang"), !!st3 && koSign !== st.modes[0].label, { koSign, en: st.modes[0].label });

    // injected a second time into the same document: observers must not double
    await page.evaluate(frameSource());
    await sleep(300);
    m0 = await mark(page);
    await page.evaluate(() => window.__pdfe.setLang("en"));
    await page.evaluate(() => window.__pdfe.openAbout());
    await sleep(800);
    const twice = await page.evaluate((a) => ({
      state: window.__posts.filter((x) => x[0] === "state" && x[2] > a).length,
      dialog: window.__posts.filter((x) => x[0] === "dialog" && x[2] > a && x[1].includes('"dlg-about"')).length }), m0);
    check(tag("second injection adds no duplicate posts"), twice.state === 1 && twice.dialog === 1, twice);
    await page.evaluate(() => document.getElementById("dlg-about").close());

    check(tag("no page errors"), errors.length === 0, errors);
  } finally {
    await ctx.close();
  }
}

// the frame injects at document start: the scripts wait for the page instead of failing
async function runAtStart(browser) {
  console.log("\n== desktop, injected at document start ==");
  const { ctx, page, errors } = await newPage(browser, "desktop", true);
  try {
    const st = await last(page, "state", 0);
    const p = await last(page, "panel", 0);
    check("works when injected at document start", !!st && !!p, { state: !!st, panel: !!p });
    check("document start: no page errors", errors.length === 0, errors);
  } finally {
    await ctx.close();
  }
}

const home = await makeHome();
let srv, browser;
try {
  srv = await startServer(home);
  browser = await chromium.launch({ headless: !argv.includes("--headed"), executablePath: chromiumPath() });
  for (const l of LAYOUTS) await run(l, browser).catch((e) => check(`${l}: ran to the end`, false, String(e).split("\n")[0]));
  if (LAYOUTS.includes("desktop")) await runAtStart(browser).catch((e) => check("document start: ran to the end", false, String(e).split("\n")[0]));
} finally {
  await browser?.close();
  srv?.kill();
  fs.rmSync(home, { recursive: true, force: true });
}
console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
