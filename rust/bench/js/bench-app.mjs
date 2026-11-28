// Case 9, the current app: the installed GitHub build (/Applications/Sealworks.app), unmodified, run as a separate
// instance against a throwaway home (PDFE_HOME_OVERRIDE: the data store, Electron's userData and the single-instance
// lock all move into it, see desktop/src/main.js), so the owner's store and any open Sealworks window are untouched.
// It is driven over the Chromium DevTools port (--remote-debugging-port; the Node inspector fuse stays off).
//
//   cold start: spawn -> first contentful paint in the window (the window is shown on ready-to-show), and
//               -> the page booted (window.__pdfe with the disk store); file cache warm (no purge without sudo)
//   memory:     RSS of the instance's whole process tree (main + GPU + renderer + utility helpers) when idle, and
//               5 s after opening the 50-page PDF through the app's own path (desktop fs.readFile + openPdfBytes)
//   size:       du of the .app bundle
//
//   node rust/bench/js/bench-app.mjs [--runs 10] [--warmup 1] [--app /Applications/Sealworks.app]
//   node rust/bench/js/bench-app.mjs --rust-app rust/target/release/sealworks     # the Rust app, once it opens PDFs
import { spawn, execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { BENCH, FIX, OUT, require, stats, treeOf, procTable, writeJson, flag, sleep, machine } from "./common.mjs";

const APP = flag("--app", "/Applications/Sealworks.app");
const EXE = path.join(APP, "Contents", "MacOS", path.basename(APP, ".app"));
const RUNS = +flag("--runs", 10), WARMUP = +flag("--warmup", 1);
const { chromium } = require("playwright");
const WAITER = path.join(BENCH, "..", "target", "release", "sw-bench");

// the window poller (sw-bench wait-window): started and warmed up first, then handed the app's pid
async function windowWaiter() {
  if (!fs.existsSync(WAITER)) return null;
  const w = spawn(WAITER, ["wait-window", "--pid", "-", "--timeout-ms", "30000"], { stdio: ["pipe", "pipe", "ignore"] });
  let buf = "";
  const lines = [];
  let wake = null;
  w.stdout.on("data", (d) => { buf += d; let i; while ((i = buf.indexOf("\n")) >= 0) { lines.push(buf.slice(0, i)); buf = buf.slice(i + 1); wake?.(); } });
  const next = async () => { while (!lines.length) { if (w.exitCode !== null) return null; await new Promise((r) => { wake = r; setTimeout(r, 50); }); } return lines.shift(); };
  if ((await next()) !== "ready") return null;
  return { start: (pid) => w.stdin.write(pid + "\n"), shown: async () => { const l = await next(); return l ? +l : null; }, kill: () => w.kill() };
}

const plist = (k) => { try { return execFileSync("defaults", ["read", path.join(APP, "Contents", "Info.plist"), k], { encoding: "utf8" }).trim(); } catch { return "?"; } };
const otherInstances = () => procTable().filter((p) => p.cmd.startsWith(EXE) && !/--type=/.test(p.cmd)).map((p) => p.pid);

async function launchOnce(home, { memory = false } = {}) {
  const portFile = path.join(home, ".pdfe-electron", "DevToolsActivePort");
  fs.rmSync(portFile, { force: true });
  const env = { ...process.env, PDFE_HOME_OVERRIDE: home, PDFE_TEST_NO_DIALOGS: "1" };
  delete env.ELECTRON_RUN_AS_NODE;
  const waiter = await windowWaiter();
  const t0 = performance.timeOrigin + performance.now();
  const child = spawn(EXE, ["--remote-debugging-port=0"], { env, stdio: "ignore" });
  waiter?.start(child.pid);
  let browser = null;
  try {
    let port = null;
    for (let i = 0; i < 600 && !port; i++) { try { port = +fs.readFileSync(portFile, "utf8").split("\n")[0]; } catch {} if (!port) await sleep(10); }
    if (!port) throw new Error("no DevTools port");
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`);
    let page = null;
    for (let i = 0; i < 500 && !page; i++) { page = browser.contexts().flatMap((c) => c.pages()).find((p) => p.url().startsWith("app://")); if (!page) await sleep(10); }
    if (!page) throw new Error("no app window");
    await page.waitForFunction(() => window.__pdfe && window.__pdfe.S.fs && window.__pdfe.Store.disk, null, { timeout: 30000, polling: 5 });
    const tReady = performance.timeOrigin + performance.now();
    const nav = await page.evaluate(() => {
      const fcp = performance.getEntriesByType("paint").find((e) => e.name === "first-contentful-paint");
      const n = performance.getEntriesByType("navigation")[0];
      return { origin: performance.timeOrigin, fcp: fcp?.startTime ?? null, load: n?.loadEventEnd ?? null };
    });
    const shown = waiter ? await waiter.shown() : null;
    const r = { windowMs: shown == null ? null : shown - t0, fcpMs: nav.fcp == null ? null : nav.origin + nav.fcp - t0, navStartMs: nav.origin - t0, loadMs: nav.load == null ? null : nav.origin + nav.load - t0, readyMs: tReady - t0 };
    if (memory) {
      await sleep(3000);
      r.idleTreeMiB = treeOf(child.pid).reduce((a, p) => a + p.rss, 0);
      const opened = await page.evaluate(async () => {
        const d = await window.claude.use("desktop"), b = await d.fs.readFile("~/Documents/text50.pdf");
        return window.__pdfe.openPdfBytes(new Uint8Array(b), "text50.pdf", { path: "~/Documents/text50.pdf", quiet: true });
      });
      if (!opened) throw new Error("open failed");
      await page.waitForFunction(() => window.__pdfe.S.pages.length === 50 && document.querySelector(".page canvas.render"), null, { timeout: 30000 });
      await sleep(5000);
      const tree = treeOf(child.pid);
      r.openTreeMiB = tree.reduce((a, p) => a + p.rss, 0);
      r.openProcs = tree.map((p) => ({ pid: p.pid, rssMiB: +p.rss.toFixed(1), type: (/--type=([\w-]+)/.exec(p.cmd) || [, "main"])[1] }));
      r.renderedPages = await page.evaluate(() => window.__pdfe.S.pages.filter((p) => p.canvas).length);
    }
    return r;
  } finally {
    waiter?.kill();
    try { await browser?.close(); } catch {}
    child.kill("SIGTERM");
    for (let i = 0; i < 100 && child.exitCode === null && child.signalCode === null; i++) await sleep(50);
    if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
    await sleep(300);
  }
}

// the Rust app (rust/app, Slint), when it can open a PDF: --rust-app <executable or .app>. Start -> first window,
// RSS of its process tree when idle, and 5 s after starting it with the 50-page PDF as its argument (the usual
// "open with" path; change OPEN_ARGS if the app takes files another way), size of the bundle or binary.
async function rustApp(exe) {
  if (exe.endsWith(".app")) exe = path.join(exe, "Contents", "MacOS", fs.readdirSync(path.join(exe, "Contents", "MacOS"))[0]);
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "sw-bench-rsapp-")));
  fs.mkdirSync(path.join(home, "Documents"), { recursive: true });
  const pdf = path.join(home, "Documents", "text50.pdf");
  fs.copyFileSync(path.join(FIX, "text50.pdf"), pdf);
  const once = async (args, settle) => {
    const waiter = await windowWaiter();
    if (!waiter) throw new Error("build sw-bench (release) first: it has the window poller");
    const t0 = performance.timeOrigin + performance.now();
    const child = spawn(exe, args, { env: { ...process.env, PDFE_HOME_OVERRIDE: home }, stdio: "ignore" });
    waiter.start(child.pid);
    try {
      const shown = await waiter.shown();
      if (shown == null) throw new Error("the Rust app showed no window");
      await sleep(settle);
      return { windowMs: shown - t0, treeMiB: treeOf(child.pid).reduce((a, p) => a + p.rss, 0) };
    } finally { waiter.kill(); child.kill("SIGTERM"); await sleep(300); if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL"); }
  };
  try {
    const runs = [];
    for (let i = 0; i < WARMUP + RUNS; i++) { const r = await once([], 0); if (i >= WARMUP) runs.push(r); console.log(`  rust app start ${i + 1}: window ${r.windowMs.toFixed(0)} ms`); }
    const idle = await once([], 3000), open = await once([pdf], 5000);
    const bundle = /^(.*\.app)\//.exec(exe)?.[1] || exe;
    const du = +execFileSync("du", ["-sk", bundle], { encoding: "utf8" }).split(/\s/)[0];
    const res = { case: "c9", side: "rust", exe, start: { window: stats(runs.map((r) => r.windowMs)), runs }, memory: { idleTreeMiB: idle.treeMiB, openTreeMiB: open.treeMiB }, installedMiB: du / 1024, env: { machine: machine(), runs: RUNS, warmup: WARMUP } };
    writeJson(path.join(OUT, "rust", "c9.json"), res);
    console.log(`c9 rust  window median ${res.start.window.median.toFixed(0)} ms; idle ${idle.treeMiB.toFixed(0)} MiB, with the PDF ${open.treeMiB.toFixed(0)} MiB; size ${(du / 1024).toFixed(1)} MiB`);
  } finally { fs.rmSync(home, { recursive: true, force: true }); }
}

async function main() {
  if (flag("--rust-app")) return rustApp(path.resolve(flag("--rust-app")));
  if (!fs.existsSync(EXE)) throw new Error(`no app at ${APP}`);
  const before = otherInstances();
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "sw-bench-app-")));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for rust/bench/js/bench-app.mjs\n");
  fs.mkdirSync(path.join(home, "Documents"), { recursive: true });
  fs.copyFileSync(path.join(FIX, "text50.pdf"), path.join(home, "Documents", "text50.pdf"));
  const env = { app: APP, version: plist("CFBundleShortVersionString"), bundleId: plist("CFBundleIdentifier"), electron: (() => { try { return execFileSync("defaults", ["read", path.join(APP, "Contents", "Frameworks", "Electron Framework.framework", "Resources", "Info.plist"), "CFBundleVersion"], { encoding: "utf8" }).trim(); } catch { return "?"; } })(), machine: machine(), runs: RUNS, warmup: WARMUP, home };
  console.log(`${APP} ${env.version} (Electron ${env.electron}), home ${home}; other Sealworks instances: ${before.join(", ") || "none"}`);
  const runs = [];
  try {
    for (let i = 0; i < WARMUP + RUNS; i++) {
      const r = await launchOnce(home);
      if (i >= WARMUP) runs.push(r);
      console.log(`  start ${i < WARMUP ? "(warm-up)" : i - WARMUP + 1}: window ${r.windowMs?.toFixed(0)} ms, first paint ${r.fcpMs?.toFixed(0)} ms, booted ${r.readyMs.toFixed(0)} ms`);
    }
    const mem = await launchOnce(home, { memory: true });
    console.log(`  memory: idle ${mem.idleTreeMiB.toFixed(0)} MiB, with the 50-page PDF open ${mem.openTreeMiB.toFixed(0)} MiB (${mem.renderedPages} pages rendered)`);
    const du = +execFileSync("du", ["-sk", APP], { encoding: "utf8" }).split(/\s/)[0];
    const after = otherInstances();
    const res = {
      case: "c9", side: "js", title: "App: cold start, memory with the 50-page PDF open, installed size",
      start: { window: runs.every((r) => r.windowMs != null) ? stats(runs.map((r) => r.windowMs)) : null, fcp: stats(runs.map((r) => r.fcpMs)), ready: stats(runs.map((r) => r.readyMs)), runs },
      memory: mem, installedMiB: du / 1024, otherInstancesBefore: before, otherInstancesAfter: after, env,
    };
    writeJson(path.join(OUT, "js", "c9.json"), res);
    console.log(`c9   window median ${res.start.window?.median.toFixed(0)} ms, first paint median ${res.start.fcp.median.toFixed(0)} ms (p95 ${res.start.fcp.p95.toFixed(0)}), booted median ${res.start.ready.median.toFixed(0)} ms; open-PDF RSS ${mem.openTreeMiB.toFixed(0)} MiB; installed ${(du / 1024).toFixed(0)} MiB`);
    if (before.join() !== after.join()) console.warn("WARNING: the set of other Sealworks instances changed", before, after);
  } finally { fs.rmSync(home, { recursive: true, force: true }); }
}
main().catch((e) => { console.error(e); process.exit(1); });
