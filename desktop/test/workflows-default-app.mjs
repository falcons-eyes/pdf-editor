// The offer, after a person's first saved 완료, to make Sealworks the default PDF app: when the card shows, how often,
// and what its three buttons do to the counts. Runs through the dev server's desktop and Android stand-ins
// (&defaultApp=yes|no|unknown|reject|hang|off) in throwaway home folders.
//
//   node test/workflows-default-app.mjs [--mode desktop|android] [--port 4527] [--headed]
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument } from "pdf-lib";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(DESKTOP, "..");
const argv = process.argv.slice(2);
const flag = (name, d) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : d; };
const MODES = flag("--mode", "both") === "both" ? ["desktop", "android"] : [flag("--mode")];
const PORT = +flag("--port", 4527);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}

async function makeHome() {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-dflt-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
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
const findFile = (dir, name) => {
  for (const e of fs.existsSync(dir) ? fs.readdirSync(dir, { withFileTypes: true }) : []) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) { const r = findFile(p, name); if (r) return r; } else if (e.name === name) return p;
  }
  return null;
};

// one page in a fresh browser context; `qs` are the stand-in's extra parameters ("defaultApp=no"), `plain` loads without desktop=1
async function openPage(browser, mode, qs = "", plain = false) {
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
  const base = plain ? "" : android ? "desktop=1&standalone=1&sandboxed=1&os=android&mobile=1" : "desktop=1&standalone=1";
  page.url0 = `http://localhost:${PORT}/?${base}${qs ? "&" + qs : ""}`;
  await page.goto(page.url0);
  await page.waitForFunction(() => window.__pdfe?.S?.samples?.length && (window.__pdfe.S.fs || !window.__pdfe.S.desktop), null, { timeout: 20000 });
  await page.evaluate(() => window.__pdfe.setLang("en"));
  return { ctx, page, errors };
}
const CARD = "Open PDFs in Sealworks from now on?";
const openTwo = async (page, android) => {
  await page.evaluate(() => { window.__shimDialogNext = ["~/Documents/two.pdf"]; });
  await page.click(android ? "#bb-open" : "#btn-open");
  await page.waitForFunction(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.rec && window.__pdfe.S.pages.length > 0 && window.__pdfe.S.doc.name === "two.pdf", null, { timeout: 8000 });
};
const save = (page) => page.evaluate(() => window.__pdfe.performSave("x.pdf", "~/Documents", false));
const saved = (page) => page.evaluate(() => window.__pdfe.S.rec?.export?.name === "x.pdf");
const card = (page) => page.evaluate((c) => [...document.querySelectorAll(".toast")].filter((x) => x.textContent.includes(c)).map((x) => [...x.querySelectorAll("button")].map((b) => b.textContent.trim())), CARD);
const cardUp = async (page, wait = 900) => { const end = Date.now() + wait; for (;;) { const c = await card(page); if (c.length || Date.now() > end) return c[0] || null; await sleep(100); } };
const press = (page, label) => page.evaluate(([c, l]) => { const t = [...document.querySelectorAll(".toast")].find((x) => x.textContent.includes(c)); [...t.querySelectorAll("button")].find((b) => b.textContent.trim() === l).click(); }, [CARD, label]);
const ask = (page) => page.evaluate(() => JSON.parse(JSON.stringify(window.__pdfe.S.prefs.defaultAppAsk)));
const logs = (page, op) => page.evaluate((o) => (window.__shimLog || []).filter((a) => a[0] === o).length, op);
const BUTTONS = ["Later", "Don't ask again", "Show me how →"];

// each scenario: a fresh home folder state, a fresh page; `body(page)` does the saves and checks
async function scenario(browser, mode, home, qs, body, { plain = false } = {}) {
  fs.rmSync(path.join(home, "Library"), { recursive: true, force: true });
  const { ctx, page, errors } = await openPage(browser, mode, qs, plain);
  try { if (!plain) await openTwo(page, mode === "android"); await body(page, errors); }
  catch (e) { check(`${mode}: scenario "${qs}" ran`, false, String(e?.stack || e).split("\n").slice(0, 6).join(" | ")); }
  finally { await ctx.close(); }
}

async function run(mode, browser, home) {
  console.log(`\n== ${mode} ==`);
  const android = mode === "android", tag = (s) => `${mode}: card: ${s}`;

  await scenario(browser, mode, home, "defaultApp=no", async (page, errors) => {
    await save(page);
    const c = await cardUp(page);
    check(tag('first save, check "no" → card with three buttons'), JSON.stringify(c) === JSON.stringify(BUTTONS) && (await saved(page)), c);
    check(tag("the card shows in Korean too"), await page.evaluate(() => { window.__pdfe.setLang("ko"); return window.__pdfe.t("dflt.ask"); }) === "다음부터 PDF를 열면 Sealworks로 바로 열리게 할까요?");
    check(tag("shown is 1 once it has shown"), JSON.stringify(await ask(page)) === JSON.stringify({ shown: 1, savesSinceLater: 0, never: false }), await ask(page));
    check(tag("no page errors"), errors.length === 0, errors);
  });

  await scenario(browser, mode, home, "defaultApp=yes", async (page) => {
    await sleep(400); const c0 = await logs(page, "defaultApp.check"); // the page's own check at start-up (for the menu)
    await save(page);
    check(tag('check "yes" → no card, shown stays 0'), (await cardUp(page, 900)) === null && (await ask(page)).shown === 0 && (await logs(page, "defaultApp.check")) === c0 + 1 && (await saved(page)));
  });
  await scenario(browser, mode, home, "defaultApp=unknown", async (page) => {
    await save(page);
    check(tag('check "unknown" → card'), (await cardUp(page)) !== null);
  });
  await scenario(browser, mode, home, "defaultApp=reject", async (page) => {
    await save(page);
    check(tag("check rejects → card, and the file is saved"), (await cardUp(page)) !== null && (await saved(page)));
  });
  await scenario(browser, mode, home, "defaultApp=hang", async (page) => {
    const t0 = Date.now(); await save(page); const took = Date.now() - t0;
    check(tag("check never answers → the save itself is not held up"), took < 2500 && (await saved(page)), took);
    check(tag("…and no card before the 3 s timeout"), (await card(page)).length === 0);
    const c = await cardUp(page, 4500);
    check(tag("…then the card, after the timeout"), c !== null && Date.now() - t0 >= 2900, Date.now() - t0);
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    // a save that is cancelled (no permission for the folder, and the save panel is dismissed)
    await page.evaluate(() => { window.__shimSaveNext = null; window.__pdfe.S.fs.writeFile = async () => { throw new Error("EPERM: operation not permitted"); }; });
    await save(page);
    check(tag("save cancelled → no card, shown stays 0"), (await cardUp(page, 900)) === null && (await ask(page)).shown === 0 && !(await saved(page)));
    await page.evaluate(() => { window.__pdfe.S.fs.writeFile = async () => { throw new Error("EIO: disk full"); }; });
    await save(page);
    check(tag("save fails → no card, shown stays 0"), (await cardUp(page, 900)) === null && (await ask(page)).shown === 0);
  });

  await scenario(browser, mode, home, "defaultApp=off", async (page) => {
    check(tag("defaultApp=off: the object is absent"), await page.evaluate(() => !window.__pdfe.S.desktop.defaultApp));
    await save(page);
    check(tag("defaultApp=off → no card"), (await cardUp(page, 900)) === null && (await ask(page)).shown === 0 && (await saved(page)));
  });
  if (!android) {
    await scenario(browser, mode, home, "", async (page) => {
      await page.evaluate(() => window.__pdfe.showHome());
      check(tag("browser (no desktop): no card, nothing to ask"), await page.evaluate(async () => { await window.__pdfe.maybeOfferDefaultApp(); return ![...document.querySelectorAll(".toast")].length && !window.__pdfe.S.desktop; }));
    }, { plain: true });
  }

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await save(page);
    await cardUp(page); await press(page, "Later");
    const seen = [];
    for (let k = 2; k <= 5; k++) { await save(page); seen.push(await cardUp(page, 700)); } // saves 2-5: the four saves after the card's; the fifth save after it (save 6) is the second ask
    check(tag("나중에 → none on saves 2-5"), seen.slice(0, 3).every((x) => x === null) && seen[3] === null, seen);
    const a = await ask(page);
    check(tag("…counts moved by one per save"), a.savesSinceLater === 4 && a.shown === 1, a);
    await save(page);
    const c = await cardUp(page);
    check(tag("…and the card on the 5th save after it (save 6)"), JSON.stringify(c) === JSON.stringify(BUTTONS), c);
    check(tag("…shown is 2"), (await ask(page)).shown === 2);
    await press(page, "Later");
    let more = 0;
    for (let k = 0; k < 6; k++) { await save(page); if (await cardUp(page, 500)) more++; }
    check(tag("after that, never again"), more === 0 && (await ask(page)).shown === 2, more);
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await save(page);
    await cardUp(page); await press(page, "Don't ask again");
    check(tag("다시 묻지 않기 sets never"), (await ask(page)).never === true);
    let more = 0;
    for (let k = 0; k < 10; k++) { await save(page); if (await cardUp(page, 300)) more++; }
    check(tag("다시 묻지 않기 → no card on 10 more saves"), more === 0, more);
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await save(page);
    await cardUp(page);
    await save(page); // another save finishes while the card is up (it re-reads the prefs)
    await sleep(300);
    await press(page, "Don't ask again");
    await sleep(900); // prefs.json is written a moment later
    const file = findFile(home, "prefs.json");
    const onDisk = file ? JSON.parse(fs.readFileSync(file, "utf8")).defaultAppAsk : null;
    check(tag("다시 묻지 않기 after another save → never is true in memory and in prefs.json"), (await ask(page)).never === true && onDisk?.never === true, { mem: await ask(page), onDisk });
    let more = 0;
    for (let k = 0; k < 6; k++) { await save(page); if (await cardUp(page, 300)) more++; }
    check(tag("…and the card never returns"), more === 0, more);
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    // the window is not in front (another viewer opened, or the person switched apps): no card, nothing counted
    await page.evaluate(() => { window.__fg = false; document.hasFocus = () => window.__fg; Object.defineProperty(document, "hidden", { configurable: true, get: () => !window.__fg }); });
    await save(page);
    await sleep(1500);
    check(tag("saved while the window is not in front → no card, shown stays 0"), (await card(page)).length === 0 && (await ask(page)).shown === 0 && (await saved(page)), await ask(page));
    await page.evaluate(() => { window.__fg = true; window.dispatchEvent(new Event("focus")); });
    const c = await cardUp(page, 2500);
    check(tag("…back in front → the card shows and counts"), JSON.stringify(c) === JSON.stringify(BUTTONS) && (await ask(page)).shown === 1, { c, a: await ask(page) });
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await save(page);
    await cardUp(page); await press(page, "Show me how →");
    const opened = await page.evaluate(() => document.getElementById("dlg-default-app")?.open ? 1 : 0);
    const a = await ask(page);
    check(tag("알려주세요 opens the guide and counts as 나중에"), opened === 1 && a.shown === 1 && a.savesSinceLater === 0 && !a.never, { opened, a });
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await sleep(400);
    const c0 = await logs(page, "defaultApp.check");
    await page.evaluate(() => { const d = document.createElement("dialog"); d.id = "t-dlg"; d.textContent = "open"; document.body.append(d); d.showModal(); });
    await save(page);
    await sleep(1200);
    const during = (await card(page)).length, checked = (await logs(page, "defaultApp.check")) - c0;
    await page.evaluate(() => document.getElementById("t-dlg").close());
    const c = await cardUp(page, 2000);
    check(tag("due while a dialog is open → appears only after it closes"), during === 0 && checked === 0 && c !== null, { during, checked, c });
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await save(page);
    await cardUp(page); await press(page, "Later");
    await page.waitForFunction(() => true); await sleep(900); // prefs.json is written a moment later
    const file = findFile(home, "prefs.json");
    const onDisk = file ? JSON.parse(fs.readFileSync(file, "utf8")).defaultAppAsk : null;
    check(tag("counts are in prefs.json"), onDisk && onDisk.shown === 1 && onDisk.savesSinceLater === 0, onDisk);
    await page.goto(page.url0);
    await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 20000 });
    await page.waitForFunction(() => window.__pdfe.S.prefs.defaultAppAsk.shown === 1, null, { timeout: 5000 }).catch(() => {});
    await page.evaluate(() => window.__pdfe.setLang("en"));
    check(tag("counts survive a reload"), JSON.stringify(await ask(page)) === JSON.stringify({ shown: 1, savesSinceLater: 0, never: false }), await ask(page));
    await openTwo(page, android);
    await save(page);
    check(tag("…and keep counting after it"), (await cardUp(page, 600)) === null && (await ask(page)).savesSinceLater === 1);
  });
}

// ---- the guide and the menu entries ----
const GUIDE = "#dlg-default-app";
const gOpen = (page) => page.evaluate(() => { window.__pdfe.openDefaultAppGuide(); });
const gText = (page) => page.evaluate((g) => document.querySelector(g)?.open ? document.querySelector(g).innerText : null, GUIDE);
const gBtns = (page) => page.evaluate((g) => [...document.querySelectorAll(g + " .dlg-body button")].map((b) => b.textContent.trim()), GUIDE);
const gClick = (page, label) => page.evaluate(([g, l]) => { [...document.querySelectorAll(g + " .dlg-body button")].find((b) => b.textContent.trim() === l).click(); }, [GUIDE, label]);
const shimLog = (page, op) => page.evaluate((o) => (window.__shimLog || []).filter((a) => a[0] === o), op);
const waitText = async (page, re, ms = 3000) => { const end = Date.now() + ms; let t = null; for (;;) { t = await gText(page); if (t && re.test(t) || Date.now() > end) return t; await sleep(100); } };
const DONE = /PDFs now open in Sealworks ✓/;

async function runGuide(mode, browser, home) {
  console.log(`\n== ${mode} (guide) ==`);
  const android = mode === "android", tag = (s) => `${mode}: ${s}`;

  if (!android) {
    await scenario(browser, mode, home, "defaultApp=no&dkind=mac", async (page, errors) => {
      await gOpen(page);
      const b = await gBtns(page);
      check(tag("guide mac: one button with the macOS copy"), JSON.stringify(b.filter((x) => x !== "Close")) === JSON.stringify(["Make Sealworks the default PDF app"]), b);
      await gClick(page, "Make Sealworks the default PDF app");
      const txt = await waitText(page, DONE);
      check(tag('guide mac: set() called → check "yes" → done line'), (await shimLog(page, "defaultApp.set")).length === 1 && DONE.test(txt || ""), txt);
      check(tag("guide mac: no page errors"), errors.length === 0, errors);
    });
    await scenario(browser, mode, home, "defaultApp=no&dkind=mac", async (page) => {
      await page.evaluate(() => { window.__shimDefaultAppSet = "fail"; });
      await gOpen(page); await gClick(page, "Make Sealworks the default PDF app");
      const txt = await waitText(page, /Get Info/i);
      check(tag("guide mac: set() rejects → Finder steps shown"), /Get Info/.test(txt || "") && /Open with/.test(txt || "") && /Change All/.test(txt || ""), txt);
      const k = await page.evaluate(() => { window.__pdfe.setLang("ko"); return document.querySelector("#dlg-default-app").innerText; });
      check(tag("guide mac: switch to ko while open → Finder steps in Korean"), /정보 가져오기/.test(k) && /다음으로 열기/.test(k) && /모두 변경/.test(k), k);
    });
    for (const kind of ["win", "win-store"]) {
      await scenario(browser, mode, home, `defaultApp=no&dkind=${kind}`, async (page) => {
        await gOpen(page);
        const txt = await gText(page);
        check(tag(`guide ${kind}: Windows 11 and 10 steps shown`), /Windows 11/.test(txt) && /Windows 10/.test(txt), txt);
        await gClick(page, "Open Settings");
        check(tag(`guide ${kind}: 설정 열기 → openSettings() called`), (await shimLog(page, "defaultApp.openSettings")).length === 1);
      });
    }
  }

  if (android) {
    await scenario(browser, mode, home, "defaultApp=no&dother=com.x:X%20Viewer", async (page) => {
      await gOpen(page);
      await waitText(page, /X Viewer/);
      const b = await gBtns(page);
      check(tag("guide android, other app default → button names X Viewer"), b.some((x) => x.includes("X Viewer")), b);
      await gClick(page, b.find((x) => x.includes("X Viewer")));
      const l = await shimLog(page, "defaultApp.openSettings");
      check(tag('…→ openSettings("com.x")'), l.length === 1 && l[0][1] === "com.x", l);
      check(tag("…then the sample step"), (await gBtns(page)).includes("Try it now with a sample PDF"));
    });
    await scenario(browser, mode, home, "defaultApp=no", async (page) => {
      await gOpen(page);
      const b0 = await gBtns(page);
      check(tag("guide android, no other app: sample step, no app-info button"), b0.includes("Try it now with a sample PDF") && !b0.some((x) => /info/i.test(x)), b0);
      await gClick(page, "Try it now with a sample PDF");
      await sleep(600);
      const info = await page.evaluate(async () => { const p = `${window.__pdfe.Store.DIR}/_default-app-check.pdf`; return { p, shim: window.__shimTrySample, ex: await window.__pdfe.S.fs.exists(p) }; });
      check(tag("guide android: 샘플 → trySample(<Store.DIR>/_default-app-check.pdf) and that file exists"), info.shim === info.p && info.ex === true, info);

      const snap = () => page.evaluate(async () => ({ lib: window.__pdfe.Store.docs?.length ?? window.__pdfe.S.docs?.length ?? null, name: window.__pdfe.S.doc.name, view: window.__pdfe.S.view, ex: await window.__pdfe.S.fs.exists(`${window.__pdfe.Store.DIR}/_default-app-check.pdf`) }));
      const before = await snap();
      const checks0 = await logs(page, "defaultApp.check");
      await page.evaluate(() => { window.__shimDefaultApp = "no"; window.__shimDefaultAppProof(); });
      const t1 = await waitText(page, /Not the default yet/);
      for (let i = 0; i < 30 && (await snap()).ex; i++) await sleep(100); // the sample is deleted before the check runs
      const after = await snap();
      check(tag('guide android: proof, check "no" → says to choose Always, not done'), /Not the default yet/.test(t1 || "") && /Always/.test(t1 || "") && !DONE.test(t1 || ""), t1);
      check(tag("…editor keeps the document, library count unchanged, sample file deleted, check() called again"),
        after.name === before.name && after.view === "editor" && after.lib === before.lib && after.ex === false && (await logs(page, "defaultApp.check")) > checks0, { before, after });
      await page.evaluate(() => { window.__shimDefaultApp = "yes"; window.__shimDefaultAppProof(); });
      const t2 = await waitText(page, DONE);
      check(tag('…proof with check "yes" → done line'), DONE.test(t2 || ""), t2);
    });
  }

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await gOpen(page);
    await page.evaluate(() => { window.__shimDefaultApp = "yes"; window.dispatchEvent(new Event("focus")); });
    await waitText(page, DONE);
    await page.evaluate(() => document.querySelector("#dlg-default-app .dflt-done").click());
    await sleep(100);
    check(tag("guide: once default, the next tap in the dialog closes it"), await page.evaluate(() => !document.getElementById("dlg-default-app").open));
  });
  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await gOpen(page);
    await sleep(300);
    await page.evaluate(() => {
      const da = window.__pdfe.S.desktop.defaultApp, calls = [];
      window.__slowFirst = calls;
      da.check = () => { const n = calls.push(1); return n === 1 ? new Promise((r) => setTimeout(() => r({ state: "no" }), 700)) : Promise.resolve({ state: "yes" }); };
      window.dispatchEvent(new Event("focus")); window.dispatchEvent(new Event("focus")); // the first (slow, "no") answer arrives last
    });
    await sleep(1200);
    check(tag("guide: an older check answer arriving late is ignored"), DONE.test((await gText(page)) || ""), await gText(page));
  });
  await scenario(browser, mode, home, android ? "defaultApp=no&dother=com.x:X%20Viewer" : "defaultApp=no&dkind=win", async (page) => {
    await gOpen(page);
    await page.evaluate(() => { window.__pdfe.S.desktop.defaultApp.openSettings = async () => { throw new Error("nope"); }; });
    const b = await gBtns(page);
    await gClick(page, android ? b.find((x) => x.includes("X Viewer")) : "Open Settings");
    await sleep(300);
    const toasts = await page.evaluate(() => [...document.querySelectorAll(".toast")].map((x) => x.textContent));
    check(tag("guide: settings failing to open → \"Couldn't open Settings\" (not the sample message)"), toasts.some((x) => x.includes("Couldn't open Settings")) && !toasts.some((x) => x.includes("sample")), toasts);
    check(tag("…and in Korean"), await page.evaluate(() => { window.__pdfe.setLang("ko"); return window.__pdfe.t("dflt.openFail"); }) === "설정을 열지 못했습니다");
  });
  if (!android) await scenario(browser, mode, home, "defaultApp=no&dkind=mac", async (page) => {
    await gOpen(page);
    await page.evaluate(() => { const b = document.querySelector("#dlg-default-app .dlg-body button"); b.click(); b.click(); });
    await sleep(500);
    check(tag("guide mac: a double tap runs set() once"), (await shimLog(page, "defaultApp.set")).length === 1, await shimLog(page, "defaultApp.set"));
  });
  if (android) await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await gOpen(page);
    await page.evaluate(() => { const b = [...document.querySelectorAll("#dlg-default-app .dlg-body button")].find((x) => /sample/i.test(x.textContent)); b.click(); b.click(); });
    await sleep(700);
    check(tag("guide android: a double tap runs trySample() once"), (await shimLog(page, "defaultApp.trySample")).length === 1, await shimLog(page, "defaultApp.trySample"));
  });

  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await gOpen(page);
    await page.evaluate(() => { window.__shimDefaultApp = "yes"; window.dispatchEvent(new Event("focus")); });
    const t = await waitText(page, DONE);
    check(tag("guide: re-check on focus turns the dialog to the done line"), DONE.test(t || ""), t);
  });
  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await gOpen(page);
    await page.evaluate(() => { window.__shimDefaultApp = "yes"; document.dispatchEvent(new Event("visibilitychange")); });
    const t = await waitText(page, DONE);
    check(tag("guide: re-check on visibilitychange turns the dialog to the done line"), DONE.test(t || ""), t);
  });
  await scenario(browser, mode, home, "defaultApp=no", async (page) => {
    await gOpen(page);
    const k = await page.evaluate(() => { window.__pdfe.setLang("ko"); return document.querySelector("#dlg-default-app").innerText; });
    check(tag("guide: switch to ko while open → Korean copy"), /PDF 기본 앱/.test(k) && !/Try it now|Make Sealworks the default/.test(k), k);
  });

  const menuLabels = (page) => android
    ? page.evaluate(async () => { document.querySelector("#btn-more").click(); await new Promise((r) => setTimeout(r, 200)); return [...document.querySelectorAll('[role="menuitem"], [role="menuitemradio"]')].map((x) => x.textContent.trim()); })
    : page.evaluate(() => { const v = (window.__shimMenu || []).find((m) => m.label === "View"); return (v?.submenu || []).map((x) => x.label).filter(Boolean); });
  for (const [qs, name, ok] of [
    ["defaultApp=no", "menu: entry present", (l) => l.includes("Make default PDF app…")],
    ["defaultApp=yes", 'menu: check "yes" → "✓ Default app"', (l) => l.includes("✓ Default app") && !l.includes("Make default PDF app…")],
    ["defaultApp=off", "menu: defaultApp=off → no entry", (l) => !l.some((x) => /default (PDF )?app/i.test(x))],
  ]) await scenario(browser, mode, home, qs, async (page) => {
    if (android) await page.evaluate(() => window.__pdfe.showHome());
    await sleep(900);
    const l = await menuLabels(page);
    check(tag(name), ok(l), l);
  });
  if (!android) {
    await scenario(browser, mode, home, "defaultApp=no", async (page) => {
      await sleep(500);
      const pos = await page.evaluate(() => window.__shimMenu.find((m) => m.label === "View").submenu.map((x) => x.label || x.type));
      check(tag("menu: entry sits after Language in View"), pos.indexOf("Make default PDF app…") > pos.indexOf("Language"), pos);
    });
  }
}

const home = await makeHome();
const srv = await startServer(home);
const browser = await chromium.launch({ executablePath: chromiumPath(), headless: !argv.includes("--headed") });
try {
  for (const m of MODES) {
    try { await run(m, browser, home); await runGuide(m, browser, home); } catch (e) { check(`${m}: run finished`, false, String(e?.stack || e).split("\n").slice(0, 14).join(" | ")); }
  }
  console.log(`\n${pass} passed, ${fail} failed`);
} finally { await browser.close(); srv.kill(); fs.rmSync(home, { recursive: true, force: true }); }
process.exit(fail ? 1 : 0);
