// Emulator test for the Android app: boots the Pixel_7 AVD headless (read-only, its own port), installs
// the debug APK, and drives the WebView over the Chrome DevTools Protocol (debug builds only:
// WebView.setWebContentsDebuggingEnabled). Checks the page boots offline (CSP, no request leaves
// https://localhost), the desktop shim (fs, paths, EPERM/ENOENT), the example document, placing a
// signature, saving through the save panel (the debug test hook answers it with a file in
// filesDir/test-docs, served by the app's own FileProvider and written through the ContentResolver),
// sealing and verifying (Keystore-protected key), .p12 backup/import, the back button, PDFs sent
// with VIEW/SEND intents while running and at cold start, and — without the test hook — the real
// system save and open panels (DocumentsUI, tapped through uiautomator). Screenshots go to test/out/.
//
//   node test/android.mjs [--build] [--keep-emulator] [--serial emulator-5554] [--no-frame]
//                         [--scan-only [--shots <dir>]]
// --scan-only runs the boot checks and then only scan with the camera (checkScan), its screenshots in --shots (test/out).
//   node test/android.mjs --kiosk-only        sign here mode's frame checks alone (checkKiosk), after the page boots
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { REAL_SCAN, REAL_SCAN_OK } from "../../desktop/test/real-scan.mjs";

const require = createRequire(import.meta.url);
const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const APP_VERSION = JSON.parse(fs.readFileSync(path.join(MOBILE, "package.json"), "utf8")).version;
const DESKTOP = path.resolve(MOBILE, "..", "desktop");
const OUT = path.join(MOBILE, "test", "out");
const SDK = process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT || path.join(os.homedir(), "Library", "Android", "sdk");
const ADB = path.join(SDK, "platform-tools", "adb");
const EMULATOR = path.join(SDK, "emulator", "emulator");
const PKG = "com.falconoon.sealworks.dev"; // the debug build's id (applicationIdSuffix), beside any store install
const ACT = `${PKG}/com.falconoon.sealworks.MainActivity`;
// this test uninstalls and reinstalls the app it drives: never anything but the debug build (a phone may have the
// store app, com.falconoon.sealworks, with the owner's documents and sealer key in it)
if (!PKG.endsWith(".dev")) throw new Error(`refusing to drive ${PKG}: only the .dev debug build may be uninstalled here`);
const APK = path.join(MOBILE, "android", "app", "build", "outputs", "apk", "debug", "app-debug.apk");
const AVD = process.env.SEALWORKS_AVD || "Pixel_7";
const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const PORT = 5584;
let SERIAL = arg("--serial") || `emulator-${PORT}`;
const startEmulator = !arg("--serial");
const CDP_PORT = 9333;
// debug builds draw the native frame unless built with -PsealworksFrame=false: pass --no-frame for such a build
const EXPECT_FRAME = !process.argv.includes("--no-frame");
// the names of the files the run saves through the system's panels (in the folder DocumentsUI offers, Download)
const SAVED = new Set();
// the settings the checks change (each puts its own back in a finally), as they were when the device came up: Ctrl-C or
// a kill skips those finally blocks, so the signal handler puts these back instead
let BASELINE = null;
const SETTINGS = [["system", "font_scale"], ["global", "animator_duration_scale"], ["system", "accelerometer_rotation"], ["system", "user_rotation"]];
const takeBaseline = () => ({
  size: /Override size: (\d+x\d+)/.exec(sh("wm size"))?.[1] || null,
  night: sh("cmd uimode night").trim(),
  settings: SETTINGS.map(([ns, k]) => [ns, k, sh(`settings get ${ns} ${k}`).trim()]),
});
const putBack = (b) => {
  for (const cmd of [b.size ? `wm size ${b.size}` : "wm size reset", `cmd uimode night ${/yes/.test(b.night) ? "yes" : /auto/.test(b.night) ? "auto" : "no"}`,
    ...b.settings.map(([ns, k, v]) => (!v || v === "null" ? `settings delete ${ns} ${k}` : `settings put ${ns} ${k} ${v}`))])
    try { sh(cmd); } catch {}
};
const { PDFDocument } = require("pdf-lib");
let deskSig = null;
try { deskSig = require(path.join(DESKTOP, "src", "pdfsig.js")); } catch {}

fs.mkdirSync(OUT, { recursive: true });
const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? ` — ${typeof detail === "string" ? detail : JSON.stringify(detail)}` : ""}`);
  return !!ok;
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const adb = (...a) => execFileSync(ADB, ["-s", SERIAL, ...a], { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] }).trim();
const adbBuf = (...a) => execFileSync(ADB, ["-s", SERIAL, ...a], { maxBuffer: 64 * 1024 * 1024 });
const sh = (cmd) => adb("shell", cmd);
// a foldable has two displays, and screencap without -d writes a warning before the PNG: capture the first one
// SurfaceFlinger lists (the main screen; the emulator's only one), as test/device-touch.mjs does
let DISPLAY = null;
const shot = (name) => {
  if (DISPLAY === null) DISPLAY = (/Display (\d+)/.exec(sh("dumpsys SurfaceFlinger --display-id")) || [])[1] || "";
  fs.writeFileSync(path.join(OUT, `${name}.png`), adbBuf("exec-out", "screencap", "-p", ...(DISPLAY ? ["-d", DISPLAY] : [])));
  console.log(`     screenshot test/out/${name}.png`);
};

/* ---------------- CDP ---------------- */
class Cdp {
  static async connect(port) {
    let target = null;
    for (let i = 0; i < 60 && !target; i++) {
      try {
        const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
        target = list.find((t) => t.type === "page" && /^https:\/\/localhost\//.test(t.url));
      } catch {}
      if (!target) await sleep(500);
    }
    if (!target) throw new Error("no WebView page target over CDP");
    const c = new Cdp();
    c.ws = new WebSocket(target.webSocketDebuggerUrl);
    c.next = 1; c.pending = new Map(); c.handlers = [];
    c.ws.onmessage = (ev) => {
      const m = JSON.parse(ev.data);
      if (m.id && c.pending.has(m.id)) { const p = c.pending.get(m.id); c.pending.delete(m.id); m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result); }
      else if (m.method) for (const h of c.handlers) h(m);
    };
    await new Promise((res, rej) => { c.ws.onopen = res; c.ws.onerror = () => rej(new Error("CDP socket error")); });
    return c;
  }
  send(method, params = {}) {
    const id = this.next++;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((resolve, reject) => { this.pending.set(id, { resolve, reject }); setTimeout(() => { if (this.pending.delete(id)) reject(new Error(`CDP timeout: ${method}`)); }, 180_000); });
  }
  on(fn) { this.handlers.push(fn); }
  async eval(fn, ...args) {
    const expr = `(${fn})(...${JSON.stringify(args)})`;
    const r = await this.send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true, userGesture: true });
    if (r.exceptionDetails) throw new Error(`page: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
    return r.result.value;
  }
  async waitFor(fn, ms = 30_000, ...args) {
    const end = Date.now() + ms;
    for (;;) {
      try { if (await this.eval(fn, ...args)) return true; } catch {}
      if (Date.now() > end) return false;
      await sleep(250);
    }
  }
  close() { try { this.ws.close(); } catch {} }
}

async function attach() {
  let pid = "";
  for (let i = 0; i < 40 && !pid; i++) { try { pid = sh(`pidof ${PKG}`); } catch {} if (!pid) await sleep(250); }
  if (!pid) throw new Error("app process not running");
  try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
  adb("forward", `tcp:${CDP_PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  const c = await Cdp.connect(CDP_PORT);
  await c.send("Runtime.enable");
  return { c, pid };
}

/* ---------------- uiautomator (real system panels) ---------------- */
function uiNodes() {
  sh("uiautomator dump /sdcard/sw-ui.xml >/dev/null 2>&1 || true");
  const xml = adb("exec-out", "cat", "/sdcard/sw-ui.xml");
  return [...xml.matchAll(/<node [^>]*>/g)].map((m) => {
    // attribute values are XML-escaped ("Sign &amp; stamp")
    const a = (k) => ((new RegExp(`${k}="([^"]*)"`).exec(m[0]) || [])[1] || "")
      .replace(/&#(x?)([0-9a-f]+);/gi, (_, x, n) => String.fromCodePoint(parseInt(n, x ? 16 : 10)))
      .replace(/&(lt|gt|quot|apos|amp);/g, (_, e) => ({ lt: "<", gt: ">", quot: '"', apos: "'", amp: "&" })[e]);
    const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(a("bounds"));
    return { text: a("text"), desc: a("content-desc"), id: a("resource-id"), pkg: a("package"), cls: a("class"), selected: a("selected") === "true",
      focused: a("focused") === "true", enabled: a("enabled") !== "false",
      l: b ? +b[1] : 0, t: b ? +b[2] : 0, r: b ? +b[3] : 0, b: b ? +b[4] : 0, x: b ? (+b[1] + +b[3]) >> 1 : 0, y: b ? (+b[2] + +b[4]) >> 1 : 0 };
  });
}
// the app's own controls in the uiautomator dump (3b): clickable, checkable or a text field, outside the WebView's
// subtree (the page's DOM is the page's own a11y), with their name (text or content-desc)
function frameControls() {
  sh("uiautomator dump /sdcard/sw-ui.xml >/dev/null 2>&1 || true");
  const xml = adb("exec-out", "cat", "/sdcard/sw-ui.xml");
  // a control's name may come from inside it, as TalkBack reads it (an icon button's label sits on its icon): [name]
  // is the control's own text or content-desc, else the first one in its subtree
  const out = [], stack = [{ web: false, ctl: null }];
  for (const m of xml.matchAll(/<node [^>]*?(\/?)>|<\/node>/g)) {
    if (m[0] === "</node>") { stack.pop(); continue; }
    const a = (k) => ((new RegExp(` ${k}="([^"]*)"`).exec(m[0]) || [])[1] || "");
    const up = stack[stack.length - 1];
    const inWeb = up.web || a("class") === "android.webkit.WebView";
    const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(a("bounds"));
    const sized = b && +b[3] > +b[1] && +b[4] > +b[2];
    let ctl = up.ctl;
    if (!inWeb && sized && a("package") === PKG && (a("clickable") === "true" || a("checkable") === "true" || a("class") === "android.widget.EditText")) {
      ctl = { cls: a("class"), id: a("resource-id"), text: a("text"), desc: a("content-desc"), bounds: a("bounds"), enabled: a("enabled") !== "false",
        name: a("text") || a("content-desc") };
      out.push(ctl);
    } else if (ctl && !ctl.name) ctl.name = a("text") || a("content-desc");
    if (!m[1]) stack.push({ web: inWeb, ctl });
  }
  return out;
}
// types [want] into the field a tap ([node]) just focused, as a keyboard would: it waits for the field to take focus,
// selects all (CTRL+A) and types over it, until the field shows [want] (up to four tries). Keys injected in a burst are
// sometimes dropped (3b: a run of deletes lost one by one), which a person typing doesn't do
async function typeNative(node, want) {
  if (!node) return false;
  const focusedField = () => uiNodes().find((n) => n.cls === "android.widget.EditText" && n.focused);
  let f = null;
  for (let i = 0; i < 20 && !(f = focusedField()); i++) await sleep(300);
  if (!f) return false;
  for (let a = 0; a < 4; a++) {
    sh("input keycombination 113 29");
    await sleep(200);
    sh(`input text ${want}`);
    await sleep(600);
    if (focusedField()?.text === want) return true;
  }
  return false;
}
async function tapWhere(pred, ms = 15_000) {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    const n = uiNodes().find(pred);
    if (n) { sh(`input tap ${n.x} ${n.y}`); return n; }
    await sleep(700);
  }
  return null;
}

/* ---------------- the activity and the process going away (3c) ---------------- */
// the low-memory kill: the app goes to the background (HOME, then 1.5s so onSaveInstanceState has run) and its process
// is killed, as Android does to a background app it needs the memory of. The task and its saved state stay
const savedState = () => /mHaveState=true/.test(sh(`dumpsys activity activities | grep -A40 'Hist .*${PKG}/' | grep -m1 mHaveState || true`));
async function killInBackground() {
  sh("input keyevent KEYCODE_HOME");
  await sleep(1500);
  // a loaded machine can be slow to stop the activity: kill only once it has saved its state
  for (let i = 0; i < 20 && !savedState(); i++) await sleep(250);
  const pid = sh(`pidof ${PKG}`).trim();
  if (pid) sh(`run-as ${PKG} kill -9 ${pid}`);
  for (let i = 0; i < 40 && sh(`pidof ${PKG} || true`).trim(); i++) await sleep(250);
}
// back to the task through Recents (app switch, the top card), as a person does: the activity is recreated from its
// saved state with the intent it was created with (a launcher-style \`am start -n\` after the process died starts it from
// a plain intent instead). Then a new CDP client
const onTop = () => sh("dumpsys activity activities | grep -E 'topResumedActivity' | head -1").includes(PKG);
async function relaunch() {
  if (!onTop()) {
    const [w, h] = (/(\d+)x(\d+)/.exec(sh("wm size")) || [0, 1080, 2400]).slice(1).map(Number);
    sh("input keyevent KEYCODE_APP_SWITCH");
    await sleep(2000);
    sh(`input tap ${w >> 1} ${h >> 1}`);
    for (let i = 0; i < 20 && !onTop(); i++) await sleep(300);
    if (!onTop()) sh(`am start -W -n ${PKG}/com.falconoon.sealworks.MainActivity`);
  }
  const { c } = await attach();
  await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 30_000);
  await c.eval(() => { window.__pdfe.setEasy?.(false); return true; }); // these test the editor and the Library, not the phone's steps
  return c;
}

// "Don't keep activities" (Developer options): every activity is destroyed when it leaves the screen, keeping its saved
// state and the process. Setting always_finish_activities from the shell isn't read after boot; Developer options
// sets it through the activity manager, so the switch is flipped there. Developer options are turned on for it if they
// were off, and stay on: turning them off turns off USB debugging too, and adb loses the device. The test emulator runs
// read-only (-read-only), so a restart drops it. Never run on a phone (android.mjs is emulator-only)
async function dontKeepActivities(on) {
  if (on) sh("settings put global development_settings_enabled 1");
  sh("am start -W -a android.settings.APPLICATION_DEVELOPMENT_SETTINGS");
  await sleep(1500);
  let row = null;
  for (let i = 0; i < 30 && !row; i++) {
    row = uiNodes().find((n) => /^Don.t keep activities$/.test(n.text));
    if (!row) { sh("input swipe 540 1700 540 1000 300"); await sleep(600); }
  }
  const want = on ? "1" : "0";
  if (row && sh("settings get global always_finish_activities").trim() !== want) { sh(`input tap ${row.x} ${row.y}`); await sleep(1200); }
  const done = sh("settings get global always_finish_activities").trim() === want;
  sh("input keyevent KEYCODE_HOME");
  await sleep(800);
  return done;
}

/* ---------------- the native frame ---------------- */
// Phase 2a (docs/superpowers/plans/2026-12-07-android-native-frame-phase2a-chrome.md): the page in Compose, edge to
// edge, with the top bar, the editor's mode bar (a rail at 600dp and wider) and the Library bar drawn natively. Phase
// 2b (…-phase2b-sheet.md): the sheet, the selection bar and the floating controls too; the page keeps its menus and
// dialogs. Starts and ends in the editor with the example document.
const sysBars = () => {
  const ws = sh("dumpsys window");
  const barPx = (type, i) => Math.max(0, ...[...ws.matchAll(new RegExp(`type=${type} frame=\\[(\\d+),(\\d+)\\]\\[(\\d+),(\\d+)\\]`, "g"))].map((m) => +m[i]));
  const ime = /type=ime frame=\[(\d+),(\d+)\]\[(\d+),(\d+)\][^\n]*? visible=true/.exec(ws);
  return { statusPx: Math.max(barPx("statusBars", 4), barPx("displayCutout", 4)), navTop: barPx("navigationBars", 2), imeTop: ime ? +ime[2] : null };
};
// one pixel of the screen (screencap's raw RGBA after its header), as luminance 0..1
const luminanceAt = (x, y) => {
  if (DISPLAY === null) DISPLAY = (/Display (\d+)/.exec(sh("dumpsys SurfaceFlinger --display-id")) || [])[1] || "";
  const buf = adbBuf("exec-out", "screencap", ...(DISPLAY ? ["-d", DISPLAY] : []));
  const w = buf.readUInt32LE(0), h = buf.readUInt32LE(4), head = buf.length - w * h * 4, o = head + (y * w + x) * 4;
  const lin = (v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  return 0.2126 * lin(buf[o]) + 0.7152 * lin(buf[o + 1]) + 0.0722 * lin(buf[o + 2]);
};
// 3c: runs [fn] with the setting [ns] [key] at [value], then puts back what was set (deleting the setting when there was
// none). [settle] ms after each change, for one the app takes as a configuration change
async function withSetting(ns, key, value, fn, settle = 0) {
  const old = sh(`settings get ${ns} ${key}`).trim();
  sh(`settings put ${ns} ${key} ${value}`);
  if (settle) await sleep(settle);
  try { return await fn(); } finally {
    if (!old || old === "null") sh(`settings delete ${ns} ${key}`); else sh(`settings put ${ns} ${key} ${old}`);
    if (settle) await sleep(settle);
  }
}
// 3b: runs [fn] with the system's text size at [scale] (Settings › Display › Font size)
const withFontScale = (scale, fn) => withSetting("system", "font_scale", scale, fn, 1500);

// 3b: text at 200%. The document stays open through the change; the bars keep their labels inside them in en and ko;
// the page still clears the top bar; a dialog's buttons can be reached. Returns the CDP connection (a new one if the
// page's target changed)
async function checkLargeFonts(c) {
  const byId = (ns, id) => ns.find((n) => n.id === id);
  const screenW = +(/Physical size: (\d+)x\d+/.exec(sh("wm size"))?.[1] || 0);
  const screenH = +(/Physical size: \d+x(\d+)/.exec(sh("wm size"))?.[1] || 0);
  // the page's global, or null when the connection is gone (a recreated activity has a new target)
  const peek = (conn) => Promise.race([conn.eval(() => ({ keep: window.__keep ?? null, view: window.__pdfe?.S?.view ?? null })).catch(() => null), sleep(4000).then(() => null)]);
  const reconnect = async () => { let p = await peek(c); if (p && p.view) return p; try { c.close(); } catch {} ({ c } = await attach());
    await c.waitFor(() => !!window.__pdfe?.S, 30_000); return peek(c); };
  const toEditor = async () => { if (await c.eval(() => window.__pdfe.S.view) !== "editor") { await c.eval(() => window.__pdfe.loadSample()); }
    await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000); await sleep(900); };
  await toEditor();
  await c.eval(() => { window.__keep = 1; document.querySelector(".stage").scrollTop = 0; return true; });
  const bodyPx = () => c.eval(() => parseFloat(getComputedStyle(document.body).fontSize));
  const px1 = await bodyPx();
  await withFontScale(2.0, async () => {
    await sleep(3000);
    const kept = await reconnect();
    check("frame: a font size change keeps the open document", !!kept && kept.keep === 1 && kept.view === "editor", JSON.stringify(kept));
    // the page's text follows the size, as it does when the app starts at it (the WebView's text zoom)
    const px2 = await bodyPx();
    check("frame: the page's text follows the font size", Math.abs(px2 - px1 * 2) <= 1, JSON.stringify({ px1, px2 }));
    await toEditor();
    const fit = (n, box) => n.l >= box.l - 1 && n.r <= box.r + 1 && n.t >= box.t - 1 && n.b <= box.b + 1 && n.r <= screenW;
    const bars = {};
    for (const lang of ["en", "ko"]) {
      // at the document's top, where the top bar shows: the example document opens with an item selected and scrolled
      // into view, so nothing selected first
      const want = await c.eval((l) => { window.__pdfe.setLang(l); window.__pdfe.select(null); const t = window.__pdfe.t;
        return { open: t("open.new"), modes: ["sign", "cover", "pages", "check"].map((m) => t("mode." + m)) }; }, lang);
      for (let i = 0; i < 3; i++) {
        await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
        await sleep(1200);
        if (await c.eval(() => document.querySelector(".stage").scrollTop < 2)) break;
      }
      await sleep(600);
      let ns = uiNodes();
      const out = [];
      for (const id of ["frame-topbar", "frame-modebar"]) { const box = byId(ns, id); if (!box) { out.push(`${id} missing`); continue; }
        for (const n of ns) if ((n.text || n.desc) && n.x >= box.l && n.x <= box.r && n.y >= box.t && n.y <= box.b && n !== box && !fit(n, box)) out.push(`${id}: ${n.text || n.desc} [${n.t},${n.b}] in [${box.t},${box.b}]`); }
      const mb = byId(ns, "frame-modebar");
      const modeTexts = mb ? ns.filter((n) => n.text && n.x >= mb.l && n.x <= mb.r && n.y >= mb.t && n.y <= mb.b).map((n) => n.text) : [];
      if (!want.modes.every((m) => modeTexts.includes(m))) out.push(`mode labels ${JSON.stringify(modeTexts)}`);
      // the Library bar: Back from the editor, then the example document again
      sh("input keyevent KEYCODE_BACK");
      await c.waitFor(() => window.__pdfe.S.view === "home", 5000);
      await sleep(1500);
      ns = uiNodes();
      const lb = byId(ns, "frame-librarybar");
      if (!lb) out.push("frame-librarybar missing");
      else {
        for (const n of ns) if ((n.text || n.desc) && n.x >= lb.l && n.x <= lb.r && n.y >= lb.t && n.y <= lb.b && n !== lb && !fit(n, lb)) out.push(`librarybar: ${n.text || n.desc} [${n.t},${n.b}] in [${lb.t},${lb.b}]`);
        if (!ns.some((n) => (n.text === want.open || n.desc === want.open) && n.x >= lb.l && n.x <= lb.r && n.y >= lb.t && n.y <= lb.b)) out.push(`no ${want.open} in the Library bar`);
      }
      await toEditor();
      bars[lang] = out;
    }
    await c.eval(() => { window.__pdfe.setLang("en"); return true; });
    await sleep(900);
    check("frame: at 200% text the bars hold their labels", bars.en.length === 0 && bars.ko.length === 0, JSON.stringify(bars));
    // the page clears the top bar (as the edge-to-edge check)
    await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
    await sleep(1200);
    let ns = uiNodes();
    const dpr = await c.eval(() => devicePixelRatio);
    const web = ns.find((n) => n.cls === "android.webkit.WebView"), top = byId(ns, "frame-topbar");
    const firstPage = await c.eval(() => document.querySelector(".pages .page").getBoundingClientRect().top);
    check("frame: at 200% text the page still clears the top bar", !!web && !!top && web.t + firstPage * dpr >= top.b - 1,
      JSON.stringify({ web: web && web.t, firstPage, dpr, top: top && top.b }));
    // 저장's primary button can be reached (one swipe up inside the sheet if needed)
    await c.eval(() => { window.__pdfe.openSaveDialog({ check: true }); return true; });
    await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 4000);
    await sleep(1800);
    const okLabel = await c.eval(() => document.getElementById("save-ok")?.textContent.trim() || "");
    const reach = () => { const ns2 = uiNodes(); return ns2.find((n) => n.text === okLabel && n.t >= 0 && n.b <= screenH && n.r > n.l); };
    let ok = reach(), swiped = false;
    if (!ok) { const box = byId(uiNodes(), "frame-dialog"); if (box) { sh(`input swipe ${box.x} ${Math.round(box.t + (box.b - box.t) * 0.7)} ${box.x} ${Math.round(box.t + (box.b - box.t) * 0.3)} 400`); swiped = true; await sleep(1200); ok = reach(); } }
    sh("input keyevent KEYCODE_BACK");
    await sleep(900);
    if (await c.eval(() => !!document.querySelector("dialog#dlg-save[open]"))) await c.eval(() => { document.getElementById("dlg-save").close(); return true; });
    check("frame: at 200% text a dialog's buttons can be reached", !!okLabel && !!ok, JSON.stringify({ okLabel, ok: ok && [ok.t, ok.b], swiped, screenH }));
  });
  // back at the usual size: the run goes on with the example document in the editor
  await sleep(2000);
  await reconnect();
  await toEditor();
  return c;
}

// 3c: turns the screen to [rot] (0 portrait, 1 landscape; the caller holds accelerometer_rotation at 0) and waits until
// the page has the new shape and the frame has drawn again, up to 4s
async function turnTo(c, rot) {
  sh(`settings put system user_rotation ${rot}`);
  const land = rot % 2 === 1, end = Date.now() + 4000;
  while (Date.now() < end) {
    const shaped = await c.eval((l) => (innerWidth > innerHeight) === l, land).catch(() => false);
    if (shaped && uiNodes().some((n) => n.id.startsWith("frame-"))) { await sleep(900); return true; }
    await sleep(300);
  }
  return false;
}

// 3c: turning the screen, and a wider window (as unfolding gives), keep what is open. The activity stays through both
// (configChanges), so the page is never reloaded (window.__keep), and what the frame holds itself (the sheet's snap, a
// field's text, a menu) is kept or fitted to the new window. Starts and ends in the editor with the example document,
// in portrait
async function checkTurns(c) {
  const byId = (ns, id) => ns.find((n) => n.id === id);
  const keep = () => c.eval(() => window.__keep ?? null).catch(() => null);
  const P = (fn, ...a) => c.eval(fn, ...a);
  await withSetting("system", "accelerometer_rotation", "0", async () => {
    const oldRot = sh("settings get system user_rotation").trim();
    sh("settings put system user_rotation 0");
    await sleep(1500);
    try {
      // [probe] after a turn to landscape and after the turn back; each entry also says whether the turn landed and
      // whether the page is the same page
      const turnRound = async (probe) => {
        await P(() => { window.__keep = 1; return true; });
        const out = [];
        for (const rot of [1, 0]) { const turned = await turnTo(c, rot); out.push({ rot, turned, keep: await keep(), ...(await probe()) }); }
        return out;
      };
      const same = (r) => r.every((x) => x.turned && x.keep === 1);
      const dialogEdit = (want) => uiNodes().find((n) => n.cls === "android.widget.EditText" && n.text === want);

      // an expanded sheet: a mode's panel that is taller than its rest, opened all the way with the handle
      const hLabels = await P(() => ({ expand: window.__pdfe.t("sheet.expand"), shrink: window.__pdfe.t("sheet.shrink") }));
      const handle = () => { const h = byId(uiNodes(), "frame-sheet-handle"); return { h, desc: h ? frameControls().find((n) => n.id === "frame-sheet-handle")?.name ?? "" : null }; };
      let hMode = null;
      for (const m of ["sign", "cover", "pages", "check"]) {
        await P((id) => { window.__pdfe.select(null); document.querySelector(`#mode-bar [data-mode-btn="${id}"]`)?.click(); return true; }, m);
        await sleep(600);
        await P(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
        await sleep(1400);
        if (handle().desc === hLabels.expand) { hMode = m; break; }
      }
      const h0 = handle();
      if (hMode && h0.h) sh(`input tap ${h0.h.x} ${h0.h.y}`);
      await sleep(1400);
      const expanded = handle().desc === hLabels.shrink;
      const sheetRound = await turnRound(async () => ({ open: await P(() => document.getElementById("ed-side").classList.contains("open")), desc: handle().desc }));
      // landscape may fit the whole panel (nothing to expand: the handle offers only to close); it must not fall back to
      // its rest, and portrait must be expanded again
      check("frame: turning keeps an expanded sheet expanded", !!hMode && expanded && same(sheetRound) && sheetRound.every((x) => x.open && x.desc !== hLabels.expand)
        && sheetRound[1].desc === hLabels.shrink, JSON.stringify({ mode: hMode, expanded, sheetRound }));
      await P(() => { window.__pdfe.closeSheet(); window.__pdfe.setMode("sign"); return true; });
      await sleep(900);

      // 저장 open, with a name typed in its field
      const openSave = async (wait) => { await P(() => { window.__pdfe.openSaveDialog({ check: true }); return true; });
        const opened = await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 4000); await sleep(wait); return opened; };
      // Back only while 저장 is open (the first may only put the keyboard away): one Back too many leaves the editor
      const closeSave = async () => {
        for (let i = 0; i < 3 && await P(() => !!document.querySelector("dialog#dlg-save[open]")); i++) { sh("input keyevent KEYCODE_BACK"); await sleep(900); }
        if (await P(() => !!document.querySelector("dialog#dlg-save[open]"))) await P(() => { document.getElementById("dlg-save").close(); return true; });
        await sleep(600);
      };
      await openSave(1800);
      const name0 = await P(() => document.getElementById("save-name").value);
      const nameNode = dialogEdit(name0);
      if (nameNode) sh(`input tap ${nameNode.x} ${nameNode.y}`);
      const typed = await typeNative(nameNode, "turn");
      const saveRound = await turnRound(async () => ({ open: await P(() => !!document.querySelector("dialog#dlg-save[open]")),
        page: await P(() => document.getElementById("save-name").value), native: !!dialogEdit("turn") }));
      check("frame: turning keeps 저장 open with what was typed", typed && same(saveRound) && saveRound.every((x) => x.open && x.page === "turn" && x.native),
        JSON.stringify({ typed, saveRound }));
      await closeSave();
      // turned right as it opens, before the sheet has settled: it settles open, on screen
      const fastOpened = await openSave(100);
      const fastRound = await turnRound(async () => { const d = byId(uiNodes(), "frame-dialog");
        return { open: await P(() => !!document.querySelector("dialog#dlg-save[open]")), sheet: d ? [d.t, d.b] : null }; });
      check("frame: turning right as 저장 opens settles it open", fastOpened && same(fastRound) && fastRound.every((x) => x.open && x.sheet && x.sheet[1] - x.sheet[0] > 100 && x.sheet[0] >= 0),
        JSON.stringify({ fastOpened, fastRound }));
      await closeSave();

      // the keyboard up in 쪽 이동's number field, with a number typed
      await P(async () => { const Q = window.__pdfe; Q.select(Q.S.overlays[0].id); await new Promise((r) => setTimeout(r, 500)); document.getElementById("sb-move").click(); return true; });
      await c.waitFor(() => !!document.getElementById("move-page")?.closest("dialog")?.open, 4000);
      await sleep(1500);
      const mv0 = await P(() => document.getElementById("move-page")?.value ?? "");
      const mvWant = mv0 === "7" ? "8" : "7";
      const mvNode = uiNodes().find((n) => n.cls === "android.widget.EditText" && n.text === mv0) || uiNodes().find((n) => n.cls === "android.widget.EditText");
      if (mvNode) sh(`input tap ${mvNode.x} ${mvNode.y}`);
      const mvTyped = await typeNative(mvNode, mvWant);
      const imeRound = await turnRound(async () => ({ ime: sysBars().imeTop != null, native: !!dialogEdit(mvWant), page: await P(() => document.getElementById("move-page")?.value ?? null) }));
      // what was typed reaches the page: now, or when the keyboard goes
      if (sysBars().imeTop != null) sh("input keyevent KEYCODE_BACK");
      const mvSent = await c.waitFor((w) => document.getElementById("move-page")?.value === w, 4000, mvWant);
      check("frame: turning with the keyboard up keeps what was typed", mvTyped && same(imeRound) && imeRound.every((x) => x.native || x.page === mvWant) && mvSent,
        JSON.stringify({ mv0, mvWant, mvTyped, imeRound, mvSent }));
      if (await P(() => !!document.getElementById("move-page")?.closest("dialog")?.open)) sh("input keyevent KEYCODE_BACK");
      if (!await c.waitFor(() => !document.getElementById("move-page")?.closest("dialog")?.open, 3000)) await P(() => { document.getElementById("move-page").closest("dialog").close(); return true; });
      await P(() => { window.__pdfe.select(null); return true; });
      await sleep(800);

      // an item's menu: after a turn the frame and the page agree on whether a menu is open
      await P(() => { const Q = window.__pdfe; Q.openItemMenu(Q.S.overlays[0], { x: 120, y: 320 }); return true; });
      await sleep(1500);
      const menuBefore = !!byId(uiNodes(), "frame-menu") && await P(() => !!document.querySelector(".menu"));
      const menuRound = await turnRound(async () => ({ native: !!byId(uiNodes(), "frame-menu"), page: await P(() => !!document.querySelector(".menu")) }));
      check("frame: turning with a page menu open leaves the frame and the page agreeing", menuBefore && same(menuRound) && menuRound.every((x) => x.native === x.page),
        JSON.stringify({ menuBefore, menuRound }));
      await P(() => { document.querySelector(".menu")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); window.__pdfe.select(null); return true; });
      await sleep(900);
      if (byId(uiNodes(), "frame-menu")) { sh("input keyevent KEYCODE_BACK"); await sleep(900); }
    } finally {
      if (!oldRot || oldRot === "null") sh("settings delete system user_rotation"); else sh(`settings put system user_rotation ${oldRot}`);
      await sleep(1500);
    }
  });

  // a wider window, as a foldable gives open: about 670dp wide on the Pixel 7 (the rail is at 600dp), the page still in
  // its phone layout (under 880px)
  if (await c.eval(() => window.__pdfe.S.view) !== "editor") await c.eval(() => { window.__pdfe.loadSample(); return true; });
  await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000);
  await sleep(1200);
  await c.eval(() => { window.__keep = 1; return true; });
  const doc0 = await c.eval(() => ({ id: window.__pdfe.S.rec?.id ?? null, pages: window.__pdfe.S.pages.length, title: document.getElementById("doc-title")?.textContent }));
  let wide = null, narrow = null;
  try {
    sh("wm size 1768x2208");
    await sleep(2500);
    const ns = uiNodes();
    wide = { rail: !!byId(ns, "frame-moderail"), bar: !!byId(ns, "frame-modebar"), keep: await keep(),
      doc: await c.eval(() => ({ view: window.__pdfe.S.view, id: window.__pdfe.S.rec?.id ?? null, pages: window.__pdfe.S.pages.length, title: document.getElementById("doc-title")?.textContent })) };
  } finally {
    sh("wm size reset");
    await sleep(2500);
  }
  const ns2 = uiNodes();
  narrow = { rail: !!byId(ns2, "frame-moderail"), bar: !!byId(ns2, "frame-modebar"), keep: await keep() };
  check("frame: a wider window (unfolded) brings the rail and keeps the document", !!wide && wide.rail && !wide.bar && wide.keep === 1 && wide.doc.view === "editor"
    && wide.doc.id === doc0.id && wide.doc.pages === doc0.pages && wide.doc.title === doc0.title && narrow.bar && !narrow.rail && narrow.keep === 1,
    JSON.stringify({ doc0, wide, narrow }));
  return c;
}

// 3c: the save that hung in the spike (완료 stayed dimmed and the next save never started). Ten saves in a row through
// the frame's 완료 and 저장, the first right after a cold start, then a double press of 저장: each settles within 10s, with
// both 완료 buttons bright again and no error. The test hook answers the save panel. Returns the new CDP connection
// 2d: 쪽 정리 (#dlg-pages) is a native sheet: one card per page with its number and four buttons named by the page (the
// first can't move up, the last can't move down), a card's buttons act on the page, and a long press then drag moves a
// page through the page's own drag and drop. A fresh start with the example document, made three pages long (page 1
// again at the end), with a signature placed on page 1 so the page that moves can be followed (an item goes with its
// page). Three cards are taller than the sheet: the checks scroll it as a person would
async function checkPageSorter(c) {
  const byId = (ns, id) => ns.find((n) => n.id === id);
  const centre = (n) => { const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(n.bounds); return { x: (+b[1] + +b[3]) >> 1, y: (+b[2] + +b[4]) >> 1 }; };
  try { c.close(); } catch {}
  sh(`am force-stop ${PKG}`);
  sh(`am start -W -n ${PKG}/com.falconoon.sealworks.MainActivity`);
  ({ c } = await attach());
  await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 30_000);
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: true }); window.__pdfe.setLang("en"); await window.__pdfe.loadSample(); return true; });
  await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000);
  await sleep(1500);
  const mine = await c.eval(async () => { const P = window.__pdfe, n = P.S.pages.length;
    if (n < 3) await P.applyPagePlan([...Array(n).keys()].map((i) => ({ from: i })).concat(Array.from({ length: 3 - n }, () => ({ from: 0 }))), {});
    const a = [...P.S.assets.values()].find((x) => x.sample) || [...P.S.assets.values()][0];
    const ids = new Set(P.S.overlays.map((o) => o.id)); await P.placeAsset(a.id, 0); P.select(null);
    return P.S.overlays.find((o) => !ids.has(o.id))?.id || null; });
  await c.waitFor(() => window.__pdfe.S.pages.length === 3, 10_000);
  await sleep(1000);
  const pageOf = () => c.eval((id) => window.__pdfe.S.overlays.find((o) => o.id === id)?.page ?? null, mine);
  const L = await c.eval(() => { const t = window.__pdfe.t, ns = [1, 2, 3];
    return { title: t("pages.title"), up: ns.map((n) => t("pages.up", { n })), down: ns.map((n) => t("pages.down", { n })),
      rot: ns.map((n) => t("pages.rot", { n })), del: ns.map((n) => t("pages.del", { n })), card: ns.map((n) => t("pages.card", { n })),
      go: ns.map((n) => [t("pages.card.go", { n }), t("pages.card.go.has", { n })]) }; });
  const isOpen = () => c.eval(() => !!document.querySelector("dialog#dlg-pages[open]"));
  // opens 쪽 정리 afresh (at the top of its list), as 쪽's button does
  const openSorter = async () => {
    if (await isOpen()) { await c.eval(() => { document.getElementById("dlg-pages").close(); return true; }); await sleep(900); }
    await c.eval(() => { window.__pdfe.openPagesDlg(); return true; });
    await c.waitFor(() => !!document.querySelector("dialog#dlg-pages[open]") && document.querySelectorAll("#pg-list .pg-card").length > 0, 5000);
    await sleep(1500);
  };
  // the sheet's list scrolled up by a swipe on the cards' column gap (a quick swipe, so no card is picked up)
  const scrollSheet = () => { const ns = uiNodes(), d = byId(ns, "frame-dialog"); if (!d) return;
    const x = (d.l + d.r) >> 1; sh(`input swipe ${x} ${d.b - 300} ${x} ${d.b - 1000} 400`); };
  await openSorter();
  const seen = { nums: [false, false, false], ctl: new Map(), title: false, sheet: false };
  const look = () => { const ns = uiNodes(); seen.sheet ||= !!byId(ns, "frame-dialog"); seen.title ||= ns.some((n) => n.text === L.title);
    L.card.forEach((t, i) => { seen.nums[i] ||= ns.some((n) => n.text === t); });
    for (const k of frameControls()) if (k.name) seen.ctl.set(k.name, k); };
  look(); scrollSheet(); await sleep(900); look();
  const inert = await c.eval(() => document.getElementById("dlg-pages").inert);
  const named = [0, 1, 2].every((i) => [L.up[i], L.down[i], L.rot[i], L.del[i]].every((l) => seen.ctl.has(l)));
  const firstUp = seen.ctl.get(L.up[0]), lastDown = seen.ctl.get(L.down[2]);
  const shown = { sheet: seen.sheet, title: seen.title, inert, nums: seen.nums, named,
    firstUpOff: firstUp ? firstUp.enabled === false : null, lastDownOff: lastDown ? lastDown.enabled === false : null };
  check("frame: the page sorter's cards", shown.sheet && shown.title && shown.inert === true && shown.nums.every(Boolean) && named && shown.firstUpOff === true && shown.lastDownOff === true,
    JSON.stringify(shown));
  // a card's buttons: rotate turns the second page (its width and height swap), delete takes the last page away (then
  // undone through the page)
  const size = () => c.eval(() => window.__pdfe.S.pages.map((p) => [Math.round(p.w), Math.round(p.h)]));
  const tapCtl = async (label) => { for (let k = 0; k < 2; k++) { const n = frameControls().find((m) => m.name === label);
    if (n && n.enabled) { const p = centre(n); sh(`input tap ${p.x} ${p.y}`); return true; } scrollSheet(); await sleep(900); } return false; };
  await openSorter();
  const s0 = await size();
  const r = await tapCtl(L.rot[1]);
  await c.waitFor((w) => Math.round(window.__pdfe.S.pages[1].w) === w, 8000, s0[1][1]);
  await sleep(1200);
  const s1 = await size();
  const dl = await tapCtl(L.del[2]);
  const gone = await c.waitFor(() => window.__pdfe.S.pages.length === 2, 8000);
  await sleep(1200);
  const cardsAfter = await c.eval(() => document.querySelectorAll("#pg-list .pg-card").length);
  await c.eval(async () => { await window.__pdfe.undo(); return true; });
  await c.waitFor(() => window.__pdfe.S.pages.length === 3, 8000);
  await sleep(1500);
  check("frame: a card's buttons act on the page", r && s1[1][0] === s0[1][1] && s1[1][1] === s0[1][0] && dl && gone && cardsAfter === 2,
    JSON.stringify({ rot: r, s0, s1, del: dl, gone, cardsAfter }));
  // a long press (held past the long-press time, as a finger is), then a drag to the last card's right half: the first
  // page goes to the end. Done twice: the signature's page goes 0 → 2 (it was first), then 2 → 1 (the first page,
  // another one, goes behind it)
  const drag = async () => {
    await openSorter();
    const ns = uiNodes(), thumb = (i) => ns.find((n) => L.go[i].includes(n.desc));
    const a = thumb(0), b = thumb(2);
    if (!a || !b) return { first: !!a, last: !!b };
    const before = await pageOf(), tx = b.x + Math.round((b.r - b.l) / 3);
    sh(`input motionevent DOWN ${a.x} ${a.y}`);
    await sleep(900);
    for (let k = 1; k <= 8; k++) sh(`input motionevent MOVE ${Math.round(a.x + (tx - a.x) * k / 8)} ${Math.round(a.y + (b.y - a.y) * k / 8)}`);
    await sleep(300);
    sh(`input motionevent UP ${tx} ${b.y}`);
    await c.waitFor((p) => window.__pdfe.S.overlays.find((o) => o.id === p.id)?.page !== p.before, 8000, { id: mine, before });
    await sleep(1500);
    return { before, after: await pageOf() };
  };
  const d1 = await drag(), d2 = await drag();
  if (await isOpen()) await c.eval(() => { document.getElementById("dlg-pages").close(); return true; });
  check("frame: a long press and drag moves a page", !!mine && d1.before === 0 && d1.after === 2 && d2.after === 1, JSON.stringify({ mine: !!mine, d1, d2 }));
  return c;
}

async function checkSaves(c) {
  const byId = (ns, id) => ns.find((n) => n.id === id);
  const inside = (ns, box) => box ? ns.filter((n) => (n.text || n.desc) && n.y >= box.t && n.y <= box.b && n.x >= box.l && n.x <= box.r) : [];
  try { c.close(); } catch {}
  sh(`am force-stop ${PKG}`);
  sh(`am start -W -n ${PKG}/com.falconoon.sealworks.MainActivity`);
  ({ c } = await attach());
  await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 30_000);
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: true }); window.__pdfe.setLang("en"); await window.__pdfe.loadSample(); return true; });
  await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000);
  await sleep(1500);
  await c.eval(() => { const { S, placeAsset } = window.__pdfe; const a = [...S.assets.values()].find((x) => x.sample) || [...S.assets.values()][0]; placeAsset(a.id, 0); window.__pdfe.select(null);
    window.__errToasts = 0; new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.classList?.contains("toast") && n.classList.contains("err")) window.__errToasts++; })
      .observe(document.body, { subtree: true, childList: true }); return true; });
  await sleep(800);
  const doneLabel = await c.eval(() => document.getElementById("btn-done").textContent.trim());
  // a native control: inside the frame's box [id], named [text], looked for up to 3s (a menu or sheet still arriving)
  const findIn = async (id, text) => { for (let i = 0; i < 6; i++) { const ns = uiNodes(); const n = inside(ns, byId(ns, id)).find((m) => m.text === text); if (n) return n; await sleep(500); } return null; };
  // after a run that didn't settle: the page's menu and 저장 closed, so the next run starts clean
  const tidy = async () => { await c.eval(() => { document.querySelector(".menu")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); document.querySelector("dialog#dlg-save[open]")?.close(); return true; }); await sleep(1200); };
  // one save: the native 완료, the menu's first item (save as file), then the native 저장 ([double]: pressed twice at once)
  const once = async (double) => {
    await c.eval(() => { window.__pdfeLastExport = null; document.querySelector(".stage").scrollTop = 0; return true; });
    await sleep(900);
    const t0 = Date.now(), info = {};
    const done = await findIn("frame-topbar", doneLabel);
    if (!done) return { ok: false, info: "no native 완료" };
    sh(`input tap ${done.x} ${done.y}`);
    await sleep(800);
    const first = await c.eval(() => { const b = document.querySelector(".menu [role^=menuitem]"); return b ? (b.querySelector("span")?.textContent || b.textContent).trim() : null; });
    if (first) { const it = await findIn("frame-menu", first); if (!it) { await tidy(); return { ok: false, info: "no menu item " + first }; } sh(`input tap ${it.x} ${it.y}`); }
    if (!await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 4000)) { await tidy(); return { ok: false, info: "저장 did not open" }; }
    // a seal remembered from earlier asks for the device credential, which this check doesn't answer: a plain save
    info.sealOff = await c.eval(() => { const x = document.getElementById("save-seal"); if (x?.checked && !x.disabled) { x.click(); return true; } return false; });
    // 저장's label names what it will do, and the page can change it (and the sheet's height, so the button moves) just
    // after opening, as a seal left on turns off: read it once it has held for 700ms
    const label = () => c.eval(() => document.getElementById("save-ok").textContent.trim() + "|" + document.getElementById("dlg-save").getBoundingClientRect().height);
    let held = await label();
    for (let i = 0; i < 8; i++) { await sleep(700); const now = await label(); if (now === held) break; held = now; }
    await sleep(500);
    const saveLabel = held.split("|")[0];
    const ok = await findIn("frame-dialog", saveLabel);
    if (!ok) { await tidy(); return { ok: false, info: "no native 저장 " + saveLabel }; }
    sh(double ? `input tap ${ok.x} ${ok.y}; input tap ${ok.x} ${ok.y}` : `input tap ${ok.x} ${ok.y}`);
    const settled = await c.waitFor(() => !document.querySelector("dialog#dlg-save[open]") && !document.getElementById("btn-done").disabled && (window.__pdfeLastExport?.length || 0) > 0, 10_000);
    await sleep(700);
    const nativeDone = frameControls().find((n) => n.name === doneLabel);
    info.ms = Date.now() - t0; info.nativeDone = nativeDone ? nativeDone.enabled : null; info.err = await c.eval(() => window.__errToasts);
    if (!settled) { info.page = await c.eval(() => ({ open: !!document.querySelector("dialog#dlg-save[open]"), done: !document.getElementById("btn-done").disabled, wrote: window.__pdfeLastExport?.length || 0,
      msg: document.getElementById("save-msg")?.textContent.trim() || "", seal: !!document.getElementById("save-seal")?.checked, label: document.getElementById("save-ok")?.textContent.trim(), okOff: !!document.getElementById("save-ok")?.disabled })); info.saveLabel = saveLabel; await tidy(); }
    return { ok: settled && nativeDone?.enabled === true && info.err === 0, info };
  };
  const runs = [];
  for (let i = 0; i < 10; i++) runs.push(await once(false));
  check("frame: ten saves in a row, the first right after a cold start", runs.every((r) => r.ok), JSON.stringify(runs.map((r, i) => r.ok ? null : [i, r.info]).filter(Boolean).concat([runs.map((r) => r.info?.ms)])));
  const dbl = await once(true);
  check("frame: a double press of 저장 settles", dbl.ok, JSON.stringify(dbl));
  return c;
}

async function checkFrame(c, getPhase, setPhase, errorsIn) {
  const before = getPhase();
  setPhase("frame");
  const loaded = await c.eval(() => ({ shell: document.documentElement.classList.contains("native-shell"), chrome: document.documentElement.classList.contains("native-chrome"), core: !!window.__frameCore, panel: !!window.__framePanel, overlays: !!window.__frameOverlays }));
  check("frame: html.native-shell and native-chrome, core.js, panel.js and overlays.js loaded", loaded.shell && loaded.chrome && loaded.core && loaded.panel && loaded.overlays, JSON.stringify(loaded));
  const labels = await c.eval(() => ["sign", "cover", "pages", "check"].map((m) => window.__pdfe.t("mode." + m)));
  const webBar = await c.eval(() => getComputedStyle(document.getElementById("mode-bar")).display);
  const byId = (ns, id) => ns.find((n) => n.id === id);
  // 3b: every native control has a name, read in several places along the way
  const unnamed = [], swept = [];
  // a control cut off by a scrolling edge (under 40dp of it showing) shows no words: TalkBack scrolls it in first
  const sweep = (where) => { const cs = frameControls(); swept.push([where, cs.length]);
    for (const n of cs) { const [, , t, , bt] = (/\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(n.bounds) || []).map(Number); if (!n.name && bt - t >= 40 * dpr) unnamed.push({ where, ...n }); } };
  const inside = (ns, box) => box ? ns.filter((n) => (n.text || n.desc) && n.y >= box.t && n.y <= box.b && n.x >= box.l && n.x <= box.r) : [];
  const inBar = (ns) => inside(ns, byId(ns, "frame-modebar")).filter((n) => n.text);
  const screenH = +(/Physical size: \d+x(\d+)/.exec(sh("wm size"))?.[1] || 0);
  const screenW = +(/Physical size: (\d+)x\d+/.exec(sh("wm size"))?.[1] || 0);
  const dpr = await c.eval(() => devicePixelRatio);
  // the run so far left the document scrolled: start at its top, with the bars shown
  await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
  await sleep(1200);
  let ns = uiNodes();
  const shown = inBar(ns).map((n) => n.text);
  check("frame: the web mode bar is hidden; the native bar shows the page's four mode labels in order", webBar === "none" && shown.join("|") === labels.join("|"), JSON.stringify({ webBar, shown, labels }));
  shot("10-frame-editor");

  // the top bar: the document's title and 완료, in place of the page's titlebar
  const head = await c.eval(() => ({ title: document.getElementById("doc-title").textContent, done: window.__pdfe.t("done.btn"), back: document.getElementById("btn-back").getAttribute("aria-label") || window.__pdfe.t("lib.name"), titlebar: document.querySelector(".titlebar").getBoundingClientRect().height }));
  const top = byId(ns, "frame-topbar");
  const inTop = (ns) => inside(ns, byId(ns, "frame-topbar"));
  check("frame: the top bar shows the document's title and 완료; the page's titlebar is gone",
    !!top && inTop(ns).some((n) => n.text === head.title) && inTop(ns).some((n) => n.text === head.done) && head.titlebar === 0, JSON.stringify({ top: !!top, inTop: inTop(ns).map((n) => n.text || n.desc), ...head }));

  // edge to edge: the WebView runs from the screen's top, under the top bar, and the page starts below the bar
  const web = ns.find((n) => n.cls === "android.webkit.WebView");
  const firstPage = await c.eval(() => document.querySelector(".pages .page").getBoundingClientRect().top);
  check("frame: the page runs edge to edge under the top bar and clears it", !!web && web.t === 0 && !!top && web.t + firstPage * dpr >= top.b - 1,
    JSON.stringify({ webTop: web && web.t, firstPage: firstPage * dpr, topBottom: top && top.b }));

  // reading down tucks the top bar away (the status bar keeps a scrim); opening a mode's sheet brings it back
  const { statusPx } = sysBars();
  for (let i = 0; i < 8; i++) { await c.eval(() => { document.querySelector(".stage").scrollBy(0, 75); return true; }); await sleep(120); }
  await sleep(900);
  ns = uiNodes();
  const nativeBar = await c.eval(() => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--native-bar")));
  const away = !byId(ns, "frame-topbar") && Math.abs(nativeBar - statusPx / dpr) <= 1;
  const cover = inBar(ns).find((n) => n.text === labels[1]);
  if (cover) sh(`input tap ${cover.x} ${cover.y}`);
  const moded = await c.waitFor(() => window.__pdfe.S.mode === "cover", 3000);
  await sleep(900);
  ns = uiNodes();
  const sel = inBar(ns).find((n) => n.text === labels[1]);
  const selected = !!sel && ns.some((n) => n.selected && n.l <= sel.x && sel.x <= n.r && n.t <= sel.y && sel.y <= n.b);
  check("frame: tapping the native cover label sets __pdfe.S.mode to \"cover\" and that item is selected", !!cover && moded && selected, JSON.stringify({ tapped: !!cover, moded, selected }));
  check("frame: tuck away (reading down hides the top bar and --native-bar is the status bar; the sheet brings it back)",
    away && inTop(ns).some((n) => n.text === head.title), JSON.stringify({ away, nativeBar, statusCss: statusPx / dpr }));
  shot("11-frame-cover-sheet");

  // 2b: the sheet is native. It rests on the mode bar; the page's own sheet stays laid out off screen for the mirror
  // a native sheet "shows" when its node is on screen above the bottom bar (a hidden one may stay in the tree below it)
  const sheetUp = (ns) => { const f = byId(ns, "frame-sheet"), floor = byId(ns, "frame-modebar")?.t ?? byId(ns, "frame-librarybar")?.t ?? screenH; return f && f.b - f.t > 40 && f.t < floor - 40 ? f : null; };
  const inSheet = (ns) => inside(ns, sheetUp(ns));
  // the WebView keeps the page's own (off-screen) sheet in the accessibility tree, with zero-size bounds: a native
  // node is one inside the native sheet
  const sheetNodes = (ns) => { const f = sheetUp(ns); return f ? ns.filter((n) => n.r > n.l && n.x >= f.l && n.x <= f.r && n.y >= f.t && n.y <= f.b) : []; };
  const tapInSheet = async (pred, ms = 5000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) { const n = sheetNodes(uiNodes()).find(pred); if (n) { sh(`input tap ${n.x} ${n.y}`); return n; } await sleep(700); }
    return null;
  };
  const sheetTitle = await c.eval(() => document.getElementById("ed-sheet-title").textContent.trim());
  ns = uiNodes();
  const fs = sheetUp(ns), bar = byId(ns, "frame-modebar");
  const edSide = await c.eval(() => ({ right: document.getElementById("ed-side").getBoundingClientRect().right, side: window.__pdfe.SHEET.side?.id || null }));
  check("frame: the native sheet rests on the mode bar and the page's sheet is off screen",
    !!fs && inSheet(ns).some((n) => n.text === sheetTitle) && !!bar && Math.abs(fs.b - bar.t) <= 2 && edSide.right <= 0 && edSide.side === "ed-side",
    JSON.stringify({ sheet: fs && [fs.t, fs.b], bar: bar && [bar.t, bar.b], sheetTitle, inSheet: inSheet(ns).map((n) => n.text || n.desc).slice(0, 12), edSide }));

  // 3a (…-phase3a-motion.md): a mode's panel slides in. Four mode taps faster than the motion settle on the last mode's
  // panel alone; with "Remove animations" on, a panel lands at once. The leaving panel says nothing to TalkBack, so a
  // dump lists the panel that stays
  const titles = (ns) => { const f = sheetUp(ns); return f ? ns.filter((n) => n.id.endsWith("frame-sheet-title") && n.y >= f.t && n.y <= f.b).map((n) => n.text) : []; };
  ns = uiNodes();
  const fastTaps = [1, 2, 3, 0].map((i) => inBar(ns).find((n) => n.text === labels[i]));
  if (fastTaps.every(Boolean)) sh(fastTaps.map((n) => `input tap ${n.x} ${n.y}`).join("; "));
  const fastSign = await c.waitFor(() => window.__pdfe.S.mode === "sign", 5000);
  await sleep(1500);
  const fastTitles = titles(uiNodes()), signTitle = await c.eval(() => document.getElementById("ed-sheet-title").textContent.trim());
  check("frame: fast mode switches settle on the last panel", fastTaps.every(Boolean) && fastSign && fastTitles.length === 1 && fastTitles[0] === signTitle,
    JSON.stringify({ tapped: fastTaps.map((n) => !!n), fastSign, fastTitles, signTitle }));
  const scale0 = sh("settings get global animator_duration_scale");
  try {
    sh("settings put global animator_duration_scale 0");
    const coverTap = inBar(uiNodes()).find((n) => n.text === labels[1]);
    if (coverTap) sh(`input tap ${coverTap.x} ${coverTap.y}`);
    const coverOn = await c.waitFor(() => window.__pdfe.S.mode === "cover", 3000);
    const atOnce = titles(uiNodes()), coverTitle = await c.eval(() => document.getElementById("ed-sheet-title").textContent.trim());
    check("frame: with animations removed a panel lands at once", !!coverTap && coverOn && atOnce.length === 1 && atOnce[0] === coverTitle,
      JSON.stringify({ tapped: !!coverTap, coverOn, atOnce, coverTitle }));
  } finally {
    sh(scale0 === "null" || scale0 === "" ? "settings delete global animator_duration_scale" : `settings put global animator_duration_scale ${scale0}`);
  }

  // the selected item's sheet (조정: the page's inspector) has the choices and a text field the mode panels don't
  const openInspector = () => c.eval(async () => {
    const P = window.__pdfe, w = (ms) => new Promise((r) => setTimeout(r, ms));
    if (P.S.mode !== "sign") { document.querySelector('#mode-bar [data-mode-btn="sign"]').click(); await w(400); }
    P.select(P.S.overlays[0].id); await w(500);
    document.getElementById("sb-adjust").click(); await w(600);
    return document.getElementById("ed-side").dataset.mode === "insp" && P.SHEET.side?.id === "ed-side";
  });
  // the first of the editor sheet's nodes (panel.js's walk, depth first) that [pred] maps to something
  const walkSide = async (pred) => {
    const find = (a) => { for (const n of a) { const r = pred(n) || (n.items && find(n.items)); if (r) return r; } return null; };
    return find(await c.eval(() => window.__shellKit.walk(document.querySelector("#ed-side .side-body"))));
  };

  // a choice in the sheet (a segment or a swatch that isn't on) reaches the page's own button (and is put back after)
  const insp = await openInspector();
  await sleep(1200);
  const seg = await walkSide((n) => { if (n.t !== "seg" && n.t !== "swatches") return null; const it = n.items.find((i) => !i.on && !i.disabled && i.label), was = n.items.find((i) => i.on); return it ? { ref: it.ref, label: it.label, was: was?.label || null } : null; });
  // the page redraws the selection's sheet after a change (new refs): its buttons are found again by label
  const pressedNamed = (l) => [...document.querySelectorAll("#ed-side .side-body button[aria-pressed]")].some((b) => (b.innerText || b.textContent || b.getAttribute("aria-label") || b.title || "").trim().replace(/\s+/g, " ") === l && b.getAttribute("aria-pressed") === "true");
  const segTap = seg && await tapInSheet((n) => n.text === seg.label);
  const segOn = !!seg && await c.waitFor(pressedNamed, 3000, seg.label);
  check("frame: a choice in the sheet reaches the page", insp && !!segTap && segOn, JSON.stringify({ insp, seg, tapped: !!segTap, segOn }));
  if (seg?.was) await c.eval((l) => { const b = [...document.querySelectorAll("#ed-side .side-body button[aria-pressed]")].find((x) => (x.innerText || x.textContent || x.getAttribute("aria-label") || x.title || "").trim().replace(/\s+/g, " ") === l); b?.click(); return true; }, seg.was);
  await sleep(600);

  // a field in the sheet: the selected item's X (the example's sheets have no text field; X is the page's
  // inputmode=decimal input). A new number typed natively reaches the page, and the field stays above the IME
  const xField = await c.eval(() => { const el = document.getElementById("f-x"); return el ? { old: el.value, want: String(Math.max(1, Math.round(parseFloat(el.value)) - 3)) } : null; });
  let fieldOk = false, fieldInfo = { field: xField };
  if (xField) {
    const fieldNode = await tapInSheet((n) => n.cls === "android.widget.EditText" && n.text === xField.old);
    let imeTop = null;
    for (let i = 0; i < 20 && imeTop == null; i++) { await sleep(300); imeTop = sysBars().imeTop; }
    await typeNative(fieldNode, xField.want);
    const typed = uiNodes().find((n) => n.cls === "android.widget.EditText" && n.text === xField.want);
    sh("input keyevent 66");
    const got = await c.waitFor((w) => parseFloat(document.getElementById("f-x")?.value) === parseFloat(w), 4000, xField.want);
    if (sysBars().imeTop != null) sh("input keyevent KEYCODE_BACK");
    await sleep(600);
    fieldOk = !!fieldNode && got && imeTop != null && !!typed && typed.b <= imeTop;
    fieldInfo = { field: xField, tapped: !!fieldNode, imeTop, typed: typed && [typed.t, typed.b], got };
    // the page redraws the selection's sheet after a change: its X has a new ref
    await c.eval((v) => { const el = document.getElementById("f-x"); window.__shellAct(window.__shellKit.R(el), "commit", v); return true; }, xField.old);
  }
  check("frame: a field in the sheet", fieldOk, JSON.stringify(fieldInfo));

  // a field keeps what was typed while another control in the sheet acts (the page redraws the selection's sheet,
  // with new refs), commits it once on done, and commits it when a web dialog opens over the sheet. Each scenario starts
  // from the editor with nothing selected, and puts the page back (its history, the selection) when it is done
  const recordCommits = () => c.eval(() => { if (!window.__shellAct.__rec) { const o = window.__shellAct; window.__shellAct = (r, op, v) => { if (op === "commit") window.__commits.push([r, v]); return o(r, op, v); }; window.__shellAct.__rec = 1; } window.__commits = []; return window.__pdfe.S.history.length; });
  const putBack = (h0) => c.eval(async (h) => { const P = window.__pdfe; for (let i = 0; i < 6 && P.S.history.length > h; i++) { P.undo(); await new Promise((r) => setTimeout(r, 200)); } P.select(null); P.closeSheet(); return P.S.history.length; }, h0);
  const typeInto = async (id, want) => {
    const old = await c.eval((i) => document.getElementById(i)?.value ?? null, id);
    const n = old != null && await tapInSheet((m) => m.cls === "android.widget.EditText" && m.text === old);
    for (let i = 0; i < 20 && sysBars().imeTop == null; i++) await sleep(300);
    return typeNative(n, want);
  };
  const sheetFieldWithRedraw = async () => {
    await openInspector();
    await sleep(1200);
    const h0 = await recordCommits();
    const w0 = await c.eval(() => document.getElementById("f-w").value), wWant = String(Math.round(parseFloat(w0)) + 2);
    const wTyped = await typeInto("f-w", wWant);
    const sw2 = await walkSide((n) => n.t === "swatches" ? n.items.find((i) => !i.on && i.label) || null : null);
    const sw2Tap = sw2 && await tapInSheet((n) => n.text === sw2.label);
    await sleep(1500);
    const kept = uiNodes().some((n) => n.cls === "android.widget.EditText" && n.text === wWant);
    sh("input keyevent 66");
    const gotW = await c.waitFor((v) => parseFloat(document.getElementById("f-w")?.value) === parseFloat(v), 4000, wWant);
    await sleep(1500);
    const wCommits = (await c.eval(() => window.__commits)).filter(([, v]) => v === wWant).length;
    if (sysBars().imeTop != null) sh("input keyevent KEYCODE_BACK");
    await sleep(600);
    await putBack(h0);
    await sleep(600);
    return { ok: wTyped && !!sw2Tap && kept && gotW && wCommits === 1, info: { wWant, typed: wTyped, swatch: !!sw2Tap, kept, gotW, wCommits } };
  };
  const sheetFieldUnderWebDialog = async () => {
    await openInspector();
    await sleep(1200);
    const h0 = await recordCommits();
    const y0 = await c.eval(() => document.getElementById("f-y").value), yWant = String(Math.round(parseFloat(y0)) + 1);
    const yTyped = await typeInto("f-y", yWant);
    await c.eval(() => { document.getElementById("dlg-about").showModal(); return true; });
    const gotY = await c.waitFor((v) => parseFloat(document.getElementById("f-y")?.value) === parseFloat(v), 4000, yWant);
    await sleep(800);
    const imeAfter = sysBars().imeTop;
    await c.eval(() => { document.getElementById("dlg-about").close(); return true; });
    if (imeAfter != null) sh("input keyevent KEYCODE_BACK");
    await sleep(800);
    await putBack(h0);
    await sleep(600);
    return { ok: yTyped && gotY && imeAfter == null, info: { yWant, typed: yTyped, gotY, imeAfter } };
  };
  let r = await sheetFieldWithRedraw();
  check("frame: a sheet field keeps what was typed while the sheet redraws, and commits it once", r.ok, JSON.stringify(r.info));
  r = await sheetFieldUnderWebDialog();
  check("frame: a sheet field commits when a web dialog opens over the sheet (and the keyboard goes)", r.ok, JSON.stringify(r.info));

  // closing from either side: a drag down closes the page's sheet; the page closing its sheet hides the native one
  // (and nothing reopens it)
  await c.eval(() => { const P = window.__pdfe; if (P.S.mode !== "cover") document.querySelector('#mode-bar [data-mode-btn="cover"]').click(); return true; });
  await sleep(500);
  await c.eval(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
  await sleep(1200);
  ns = uiNodes();
  const titleNode = inSheet(ns).find((n) => n.text === sheetTitle);
  if (titleNode) sh(`input swipe ${titleNode.x} ${titleNode.y} ${titleNode.x} ${screenH - 4} 400`);
  const dragged = await c.waitFor(() => !window.__pdfe.SHEET.side, 3000);
  await c.eval(() => { window.__pdfe.openSheet(); return true; });
  await sleep(1200);
  const reopened = !!sheetUp(uiNodes());
  await c.eval(() => { window.__pdfe.closeSheet(); return true; });
  await sleep(1500);
  const after = { up: !!sheetUp(uiNodes()), side: await c.eval(() => window.__pdfe.SHEET.side?.id || null) };
  check("frame: closing from either side", !!titleNode && dragged && reopened && !after.up && after.side === null, JSON.stringify({ title: !!titleNode, dragged, reopened, after }));

  // a web dialog over the sheet (the sealer, still the page's own) shows over the page: the native sheet steps aside
  // and comes back when it closes, with the page's sheet still open
  await c.eval(() => { document.querySelector('#mode-bar [data-mode-btn="sign"]').click(); return true; });
  await sleep(500);
  await c.eval(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
  await sleep(1200);
  const drawLabel = await c.eval(() => { const b = document.querySelector("#ed-side [data-add=draw]"); return b ? (b.innerText || b.textContent).trim().replace(/\s+/g, " ") : null; });
  // the page's own (off-screen) sheet is inert: only the native sheet's controls reach accessibility (Design 8)
  const a11y = uiNodes().filter((n) => n.text === drawLabel || n.desc === drawLabel);
  check("frame: the page's hidden sheet is out of the accessibility tree", a11y.length === 1 && a11y[0].r > a11y[0].l, JSON.stringify(a11y.map((n) => [n.cls, n.l, n.t, n.r, n.b])));
  await c.eval(() => { document.getElementById("dlg-sealer").showModal(); return true; });
  const webOpen = await c.waitFor(() => !!document.querySelector("dialog#dlg-sealer[open]"), 3000);
  await sleep(900);
  const during = { up: !!sheetUp(uiNodes()), side: await c.eval(() => window.__pdfe.SHEET.side?.id || null) };
  await c.eval(() => { document.getElementById("dlg-sealer").close(); return true; });
  const webClosed = await c.waitFor(() => !document.querySelector("dialog#dlg-sealer[open]"), 3000);
  await sleep(1200);
  const back2 = !!sheetUp(uiNodes());
  check("frame: a web dialog over the sheet", webOpen && !during.up && during.side === "ed-side" && webClosed && back2,
    JSON.stringify({ webOpen, during, webClosed, back: back2 }));

  // 2d: 직접 서명 is a native sheet with a native pad. A stroke on it is the page's (its canvas gets the points), a
  // downward one leaves the sheet where it is, 실행 취소 takes it back, and the foot's primary button adds the signature
  {
    const L = await c.eval(() => ({ title: window.__pdfe.t("draw.title"), undo: window.__pdfe.t("draw.undo"), add: window.__pdfe.t("lib.add") }));
    const ink = () => c.eval(() => { const cv = document.getElementById("pad"); if (!cv.width) return -1;
      const d = cv.getContext("2d").getImageData(0, 0, cv.width, cv.height).data; let k = 0;
      for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128 && d[i] + d[i + 1] + d[i + 2] < 480) k++; return k; });
    const drawTap = drawLabel && await tapInSheet((n) => n.text === drawLabel);
    const drawOpen = await c.waitFor(() => !!document.querySelector("dialog#dlg-draw[open]"), 3000);
    await sleep(1200);
    let ns = uiNodes();
    const dlg = ns.find((n) => n.id === "frame-dialog"), pad = ns.find((n) => n.id === "frame-pad");
    const inert = await c.eval(() => document.getElementById("dlg-draw").inert);
    const native = { sheet: !!dlg, title: ns.some((n) => n.text === L.title), pad: !!pad, inert, desc: pad?.desc || null };
    let stroke = null, undone = null, added = null;
    if (pad && dlg) {
      const before = await ink(), top = dlg.t;
      sh(`input swipe ${pad.x - 40} ${pad.t + 20} ${pad.x + 40} ${pad.b - 20} 700`);
      await sleep(1200);
      ns = uiNodes();
      stroke = { before, after: await ink(), topBefore: top, topAfter: ns.find((n) => n.id === "frame-dialog")?.t ?? null };
      const u = ns.find((n) => n.text === L.undo);
      if (u) sh(`input tap ${u.x} ${u.y}`);
      await sleep(1000);
      undone = { tapped: !!u, ink: await ink() };
      sh(`input swipe ${pad.l + 40} ${pad.y} ${pad.r - 40} ${pad.y + 10} 600`);
      await sleep(1200);
      const n0 = await c.eval(() => window.__pdfe.S.overlays.length);
      const d2 = uiNodes().find((n) => n.id === "frame-dialog");
      // the foot's primary button, by the page's own label for it now ("Add and place" from the editor)
      const addLabel = await c.eval(() => document.getElementById("pad-save")?.textContent.trim() || window.__pdfe.t("lib.add"));
      const a = d2 && uiNodes().find((n) => n.text === addLabel && n.y >= d2.t && n.y <= d2.b);
      if (a) sh(`input tap ${a.x} ${a.y}`);
      await c.waitFor(() => !document.querySelector("dialog#dlg-draw[open]"), 5000);
      await sleep(1200);
      added = { tapped: !!a, n0, n1: await c.eval(() => window.__pdfe.S.overlays.length), sheetGone: !uiNodes().some((n) => n.id === "frame-dialog") };
    }
    if (await c.eval(() => !!document.querySelector("dialog#dlg-draw[open]"))) await c.eval(() => { document.getElementById("dlg-draw").close(); return true; });
    check("frame: the signature pad is a native sheet, and a stroke on it is the page's",
      !!drawTap && drawOpen && native.sheet && native.title && native.pad && native.inert === true && native.desc === L.title
      && stroke && stroke.before === 0 && stroke.after > 0 && stroke.topAfter !== null && Math.abs(stroke.topAfter - stroke.topBefore) <= 8
      && undone?.tapped && undone.ink === 0 && added?.tapped && added.n1 === added.n0 + 1 && added.sheetGone,
      JSON.stringify({ drawLabel, tapped: !!drawTap, drawOpen, native, stroke, undone, added }));
    // in dark mode the pad stays white (a signature is ink on white, as the page's canvas is)
    const night = sh("cmd uimode night").trim();
    let dark = null;
    try {
      sh("cmd uimode night yes");
      await sleep(2000);
      await c.eval(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
      await sleep(800);
      await c.eval(() => { document.querySelector("#ed-side [data-add=draw]").click(); return true; });
      await c.waitFor(() => !!document.querySelector("dialog#dlg-draw[open]"), 3000);
      await sleep(1500);
      const p2 = uiNodes().find((n) => n.id === "frame-pad");
      dark = { pad: !!p2, lum: p2 ? luminanceAt(p2.l + 40, p2.t + 40) : null };
    } finally {
      await c.eval(() => { document.getElementById("dlg-draw").close(); return true; });
      sh(`cmd uimode night ${/yes/.test(night) ? "yes" : /auto/.test(night) ? "auto" : "no"}`);
      await sleep(1500);
    }
    check("frame: the signature pad is white in dark mode", dark?.pad && dark.lum > 0.9, JSON.stringify({ night, ...dark }));
    // a wider window (as unfolding gives) keeps the activity and the open pad, and widens the page's canvas: a stroke
    // across the whole native pad reaches the canvas's far side (the pad maps points with the canvas's new size)
    let wide = null;
    try {
      await c.eval(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
      await sleep(800);
      await c.eval(() => { document.querySelector("#ed-side [data-add=draw]").click(); return true; });
      await c.waitFor(() => !!document.querySelector("dialog#dlg-draw[open]"), 3000);
      await sleep(1500);
      const cw0 = await c.eval(() => document.getElementById("pad").getBoundingClientRect().width);
      sh("wm size 1768x2208");
      await sleep(2500);
      const p3 = uiNodes().find((n) => n.id === "frame-pad");
      const cw1 = await c.eval(() => document.getElementById("pad").getBoundingClientRect().width);
      if (p3) sh(`input swipe ${p3.l + 30} ${p3.y} ${p3.r - 30} ${p3.y + 10} 700`);
      await sleep(1500);
      const reach = await c.eval(() => { const cv = document.getElementById("pad"); if (!cv.width) return null;
        const d = cv.getContext("2d").getImageData(0, 0, cv.width, cv.height).data; let r = -1;
        for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 128 && d[i] + d[i + 1] + d[i + 2] < 480) r = Math.max(r, (i / 4) % cv.width);
        return r < 0 ? 0 : r / cv.width; });
      wide = { pad: !!p3, cw0, cw1, reach };
    } finally {
      sh("wm size reset");
      await sleep(1500);
      if (await c.eval(() => !!document.querySelector("dialog#dlg-draw[open]"))) await c.eval(() => { document.getElementById("dlg-draw").close(); return true; });
      await sleep(1000);
    }
    check("frame: a stroke on the pad in a wider window reaches the canvas's far side", wide?.pad && wide.cw1 > wide.cw0 + 50 && wide.reach > 0.85,
      JSON.stringify(wide));
  }

  // under 360dp: short button rows go two to a row
  try {
    await c.eval(() => { document.querySelector('#mode-bar [data-mode-btn="cover"]').click(); return true; });
    await sleep(500);
    await c.eval(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
    sh("wm density 520");
    await sleep(2500);
    ns = uiNodes();
    const btns = sheetNodes(ns).filter((n) => n.cls === "android.widget.Button");
    const rows = new Map(); for (const b of btns) { const k = [...rows.keys()].find((t) => Math.abs(t - b.t) <= 4) ?? b.t; rows.set(k, (rows.get(k) || 0) + 1); }
    shot("13-frame-sheet-narrow");
    check("frame: under 360dp → two-up button rows", btns.length > 0 && [...rows.values()].every((v) => v <= 2), JSON.stringify({ buttons: btns.map((b) => [b.text || b.desc, b.t]), rows: [...rows.values()] }));
  } finally {
    sh("wm density reset");
  }
  await sleep(2000);
  await c.eval(() => { window.__pdfe.closeSheet(); return true; });
  await sleep(600);

  // 2b: the selection bar and the floating undo/redo, zoom and page number are native too. An item placed (and
  // selected), the sheet closed, the editor at its top
  const fl = await c.eval(async () => {
    const P = window.__pdfe, w = (ms) => new Promise((r) => setTimeout(r, ms));
    if (P.S.mode !== "sign") { document.querySelector('#mode-bar [data-mode-btn="sign"]').click(); await w(400); }
    P.closeSheet();
    P.placeAsset([...P.S.assets.values()][0].id, 0); await w(300);
    const id = P.S.overlays[P.S.overlays.length - 1].id;
    P.select(id); P.closeSheet();
    document.querySelector(".stage").scrollTop = 0;
    return { id, undo: P.t("ed.undo"), redo: P.t("ed.redo"), zoomIn: P.t("ed.zoomIn"), zoomOut: P.t("ed.zoomOut") };
  });
  const webSel = () => c.eval(() => { const sb = document.getElementById("sel-bar"); return sb && !sb.hidden && !sb.classList.contains("away")
    ? [...sb.querySelectorAll(".btn")].filter((b) => !b.hidden).map((b) => ({ id: b.id, label: (b.innerText || b.textContent || "").trim().replace(/\s+/g, " ") || b.getAttribute("aria-label") || "" })) : []; });
  const reselect = async () => { await c.eval((id) => { const P = window.__pdfe; P.select(id); P.closeSheet(); return true; }, fl.id); await sleep(1200); };
  await sleep(1500);
  let selW = await webSel();
  ns = uiNodes();
  const inSel = (ns) => inside(ns, byId(ns, "frame-selbar")).map((n) => n.text || n.desc);
  const inFloat = (ns) => inside(ns, byId(ns, "frame-floating"));
  check("frame: the page's floating controls are native",
    selW.length > 0 && inSel(ns).join("|") === selW.map((b) => b.label).join("|") && [fl.undo, fl.zoomIn, fl.zoomOut].every((d) => inFloat(ns).some((n) => n.desc === d)),
    JSON.stringify({ web: selW.map((b) => b.label), native: inSel(ns), floating: inFloat(ns).map((n) => n.text || n.desc) }));
  shot("14-frame-floating");
  // a native node by its label inside one of the frame's tagged boxes (the WebView's own nodes for the page's hidden
  // controls carry the same labels)
  const tapIn = async (tag, pred, ms = 5000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      const ns = uiNodes(), box = byId(ns, tag);
      const n = box && ns.find((m) => m.r > m.l && m.x >= box.l && m.x <= box.r && m.y >= box.t && m.y <= box.b && pred(m));
      if (n) { sh(`input tap ${n.x} ${n.y}`); return n; }
      await sleep(700);
    }
    return null;
  };
  // the page's toasts are native snackbars (2c), above what floats: a probe toast in the page's own toast host, whose
  // button records its click. nativeToast leaves it up (dropToast takes it away)
  const nativeToast = async (text, ms = 5000) => {
    const hidden = await c.eval((t) => {
      const h = document.getElementById("toasts");
      const el = document.createElement("div"); el.className = "toast"; el.id = "t-probe";
      el.innerHTML = `<span>${t}</span><button type=button>Probe</button>`; el.querySelector("button").onclick = () => { window.__probeClicked = t; };
      h.append(el); return getComputedStyle(h).visibility === "hidden";
    }, text);
    const end = Date.now() + ms;
    let ns = [], box = null;
    while (Date.now() < end && !(box && inside(ns, box).some((n) => n.text === text))) { await sleep(500); ns = uiNodes(); box = byId(ns, "frame-toasts"); }
    const f = byId(ns, "frame-floating");
    const toast = box && inside(ns, box).some((n) => n.text === text) ? [box.t, box.b] : null;
    // not shown: what the page holds, and what the frame shows instead
    const why = toast ? undefined : { page: await c.eval(() => [...document.querySelectorAll("#toasts .toast")].map((t) => [t.querySelector("span")?.textContent, t.parentElement.parentElement?.id || t.parentElement.parentElement?.tagName])),
      native: box ? inside(ns, box).map((n) => n.text || n.desc).filter(Boolean) : "no frame-toasts" };
    return { hidden, toast, floatTop: f ? f.t : null, why };
  };
  const dropToast = () => c.eval(() => { document.getElementById("t-probe")?.remove(); return true; });
  const tc1 = await nativeToast("probe one");
  check("frame: a page toast is a native snackbar above the floating controls", tc1.hidden && !!tc1.toast && tc1.floatTop != null && tc1.toast[1] <= tc1.floatTop, JSON.stringify(tc1));
  await c.eval(() => { window.__probeClicked = null; return true; });
  const probeTap = await tapIn("frame-toasts", (n) => n.text === "Probe");
  const probed = await c.waitFor(() => window.__probeClicked === "probe one", 3000);
  check("frame: a snackbar's action runs the page's", !!probeTap && probed, JSON.stringify({ tapped: !!probeTap, probed }));
  // 3a: a snackbar fades out when the page takes its toast away, and then it is gone
  await dropToast();
  let toastGone = false;
  for (const end = Date.now() + 1500; Date.now() < end && !toastGone;) { toastGone = !byId(uiNodes(), "frame-toasts"); if (!toastGone) await sleep(200); }
  check("frame: a snackbar leaves when the page's toast does", toastGone);

  // the selection bar presses the page's own buttons: 복제 adds an item, 삭제 takes it away again
  const selTap = async (id) => { const b = (await webSel()).find((x) => x.id === id); return b && await tapIn("frame-selbar", (n) => n.text === b.label || n.desc === b.label); };
  const n0 = await c.eval(() => window.__pdfe.S.overlays.length);
  const dupTap = await selTap("sb-dup");
  const dup = await c.waitFor((n) => window.__pdfe.S.overlays.length === n + 1, 3000, n0);
  await sleep(900);
  const delTap = await selTap("sb-del");
  const del = await c.waitFor((n) => window.__pdfe.S.overlays.length === n, 3000, n0);
  check("frame: the selection bar acts on the page", !!dupTap && dup && !!delTap && del, JSON.stringify({ n0, dup: !!dupTap && dup, del: !!delTap && del }));

  // undo, redo and zoom press the page's own buttons
  await reselect();
  const h0 = await c.eval(() => window.__pdfe.S.history.length);
  const undoTap = await tapIn("frame-floating", (n) => n.desc === fl.undo);
  const undone = await c.waitFor((h) => window.__pdfe.S.history.length === h - 1, 3000, h0);
  await sleep(900);
  const redoTap = await tapIn("frame-floating", (n) => n.desc === fl.redo);
  const redone = await c.waitFor((h) => window.__pdfe.S.history.length === h, 3000, h0);
  const z0 = await c.eval(() => document.getElementById("zoom-val").textContent);
  const zinTap = await tapIn("frame-floating", (n) => n.desc === fl.zoomIn);
  const zoomed = await c.waitFor((z) => document.getElementById("zoom-val").textContent !== z, 3000, z0);
  // the zoom text fits the width: what the page's own fit-width gives
  const fit = await c.eval(async () => { document.getElementById("btn-fit-w").click(); await new Promise((r) => setTimeout(r, 400)); const f = document.getElementById("zoom-val").textContent; document.getElementById("btn-zoom-in").click(); await new Promise((r) => setTimeout(r, 400)); return f; });
  await sleep(900);
  const zNow = await c.eval(() => document.getElementById("zoom-val").textContent);
  const fitTap = await tapIn("frame-floating", (n) => n.text === zNow);
  const fitted = await c.waitFor((f) => document.getElementById("zoom-val").textContent === f, 3000, fit);
  check("frame: undo, redo and zoom", !!undoTap && undone && !!redoTap && redone && !!zinTap && zoomed && !!fitTap && fitted,
    JSON.stringify({ h0, undo: !!undoTap && undone, redo: !!redoTap && redone, z0, zoomIn: !!zinTap && zoomed, fit, zNow, fitted: !!fitTap && fitted }));

  // with the cover mode's sheet resting, the floating controls sit above it
  await c.eval(() => { const P = window.__pdfe; P.select(null); document.querySelector('#mode-bar [data-mode-btn="cover"]').click(); if (!P.SHEET.side) P.openSheet(); document.querySelector(".stage").scrollTop = 0; return true; });
  await sleep(1500);
  ns = uiNodes();
  const undoN = inFloat(ns).find((n) => n.desc === fl.undo), sheetN = sheetUp(ns);
  check("frame: the floating controls sit above the sheet", !!undoN && !!sheetN && undoN.b <= sheetN.t, JSON.stringify({ undo: undoN && [undoN.t, undoN.b], sheet: sheetN && [sheetN.t, sheetN.b] }));
  const tc2 = await nativeToast("probe two");
  check("frame: with the sheet resting, the snackbar sits above the floating controls", !!tc2.toast && tc2.floatTop != null && tc2.toast[1] <= tc2.floatTop, JSON.stringify(tc2));
  await dropToast();

  // 완료 opens the page's save dialog (main's save flow), which the frame draws as a dialog sheet; closing it there
  // brings the resting sheet back
  const doneText = await c.eval(() => document.getElementById("btn-done").textContent.trim());
  const nativeSheetVar = () => c.eval(() => getComputedStyle(document.documentElement).getPropertyValue("--native-sheet").trim());
  ns = uiNodes();
  const doneBtn = inside(ns, byId(ns, "frame-topbar")).find((n) => n.text === doneText);
  const doneTap = await tapIn("frame-topbar", (n) => n.text === doneText);
  const saveOpen = await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 3000);
  await sleep(1500);
  const saveSheet = !!byId(uiNodes(), "frame-dialog");
  await c.eval(() => { document.getElementById("dlg-save")?.close(); return true; });
  let saveGone = false;
  for (let i = 0; i < 6 && !saveGone; i++) { await sleep(500); saveGone = !byId(uiNodes(), "frame-dialog"); }
  check("frame: 완료 opens the save dialog as a native sheet, and it goes when the page closes it", !!doneBtn && !!doneTap && saveOpen && saveSheet && saveGone,
    JSON.stringify({ done: doneBtn && [doneBtn.t, doneBtn.b], doneTap: !!doneTap, saveOpen, saveSheet, saveGone }));

  // the page's menus are native (2c): an item's touch-and-hold menu, with the page's items in order. A native menu is a
  // window of its own (uiautomator then reads only it), so what it leaves alone is read from the page
  const openMenu = () => c.eval(() => { const { S, openItemMenu } = window.__pdfe; const o = S.overlays.at(-1); if (!o) return false; openItemMenu(o, { x: innerWidth / 2, y: innerHeight / 2 }); return true; });
  const sheetVar0 = await nativeSheetVar();
  const menuAsked = await openMenu();
  await sleep(1500);
  ns = uiNodes();
  const menuBox = byId(ns, "frame-menu");
  const pageItems = await c.eval(() => [...document.querySelectorAll(".menu [role^=menuitem]")].map((b) => (b.querySelector("span")?.textContent || b.textContent).trim()));
  const nativeItems = inside(ns, menuBox).map((n) => n.text).filter(Boolean);
  const sheetVar1 = await nativeSheetVar();
  shot("15-frame-menu");
  sweep("item menu");
  // outside the menu: the top bar's title, which isn't a control (a tap on the page could start a cover here)
  sh(`input tap ${Math.round(screenW * 0.25)} ${doneBtn ? doneBtn.y : 200}`);
  await sleep(1200);
  const menuGone = !byId(uiNodes(), "frame-menu") && await c.eval(() => !document.querySelector(".menu"));
  check("frame: an item's menu is native, on screen, with the page's items", menuAsked && !!menuBox && menuBox.t >= 0 && menuBox.b <= screenH
    && pageItems.length > 0 && nativeItems.join("|") === pageItems.join("|") && menuGone,
    JSON.stringify({ menuAsked, menu: menuBox && [menuBox.t, menuBox.b], pageItems, nativeItems, menuGone }));
  check("frame: a menu doesn't move the sheet", !!sheetVar0 && sheetVar0 !== "0px" && sheetVar1 === sheetVar0, JSON.stringify({ sheetVar0, sheetVar1 }));
  // the page drops its menu (Escape is a Tab keydown to it, as overlays.js dismisses): the native one goes too
  await openMenu();
  await sleep(1200);
  const openedAgain = !!byId(uiNodes(), "frame-menu");
  await c.eval(() => { document.querySelector(".menu")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true })); return true; });
  let closedToo = false;
  for (let i = 0; i < 3 && !closedToo; i++) { await sleep(500); closedToo = !byId(uiNodes(), "frame-menu"); }
  check("frame: a menu the page closes, closes", openedAgain && closedToo, JSON.stringify({ openedAgain, closedToo }));
  await c.eval(() => { const P = window.__pdfe; P.closeSheet(); document.querySelector('#mode-bar [data-mode-btn="sign"]').click(); return true; });
  await sleep(600);

  // under 360dp the selection bar is icons, its labels their descriptions
  try {
    await reselect();
    sh("wm density 520");
    await sleep(2500);
    selW = await webSel();
    ns = uiNodes();
    const selN = inside(ns, byId(ns, "frame-selbar"));
    shot("14b-frame-selbar-narrow");
    check("frame: under 360dp → the selection bar is icons", selW.length > 0 && selW.every((b) => selN.some((n) => n.desc === b.label)) && !selN.some((n) => selW.some((b) => n.text === b.label)),
      JSON.stringify({ web: selW.map((b) => b.label), native: selN.map((n) => [n.text, n.desc]) }));
  } finally {
    sh("wm density reset");
  }
  await sleep(2500);

  // a web dialog is over the page: nothing native floats over it
  await reselect();
  await c.eval(() => { document.getElementById("dlg-about").showModal(); return true; });
  await sleep(1200);
  ns = uiNodes();
  const over = { floating: !!byId(ns, "frame-floating"), selbar: !!byId(ns, "frame-selbar") };
  sh("input keyevent KEYCODE_BACK");
  const aboutClosed = await c.waitFor(() => !document.querySelector("dialog#dlg-about[open]"), 3000);
  if (!aboutClosed) await c.eval(() => { document.getElementById("dlg-about").close(); return true; });
  check("frame: nothing floats over a web dialog", !over.floating && !over.selbar && aboutClosed, JSON.stringify({ ...over, aboutClosed }));

  // the page's dialogs are native sheets (2c). A dialog sheet is a window of its own: uiautomator then reads only it,
  // so what happens under it is read from the page
  const dialogNodes = async (ms = 4000) => { const end = Date.now() + ms; let ns = [];
    while (Date.now() < end) { ns = uiNodes(); const box = byId(ns, "frame-dialog"); if (box) return { box, ns, in: inside(ns, box) }; await sleep(500); }
    return { box: null, ns, in: [] }; };
  const pageDlg = (id) => c.eval((i) => { const d = document.getElementById(i); return { open: !!d?.open, inert: !!d?.inert,
    title: d?.querySelector(".dlg-head h2")?.textContent.trim() || "", foot: [...(d?.querySelectorAll(".dlg-foot button") || [])].filter((b) => !b.hidden && getComputedStyle(b).display !== "none").map((b) => (b.textContent || "").trim()).filter(Boolean) }; }, id);
  await c.eval(() => { window.__pdfe.openAbout(); return true; });
  let dn = await dialogNodes();
  let about = await pageDlg("dlg-about");
  shot("16-frame-dialog-sheet");
  check("frame: a page dialog is a native sheet", !!dn.box && about.open && about.inert && dn.in.some((n) => n.text === about.title) && about.foot.length > 0 && about.foot.every((l) => dn.in.some((n) => n.text === l)),
    JSON.stringify({ sheet: !!dn.box, about, native: dn.in.map((n) => n.text || n.desc) }));
  // Back on the sheet is the page's Back (handleBack: a menu first, the sealer's views, stopping 여러 개), not the
  // dialog's cancel
  await c.eval(() => { const P = window.__pdfe, h = P.handleBack; window.__backs = 0; P.handleBack = (...a) => { window.__backs++; return h(...a); }; return true; });
  sh("input keyevent KEYCODE_BACK");
  const aboutGone = await c.waitFor(() => !document.querySelector("dialog#dlg-about[open]"), 3000);
  await sleep(900);
  const backs = await c.eval(() => window.__backs);
  check("frame: Back closes the dialog sheet, not the document", aboutGone && backs === 1 && !byId(uiNodes(), "frame-dialog") && await c.eval(() => window.__pdfe.S.view) === "editor", JSON.stringify({ aboutGone, backs }));

  // a toast the page raises while a dialog is up shows over the dialog's sheet (the page moves its toasts into the dialog)
  await c.eval(() => { window.__pdfe.openAbout(); return true; });
  await dialogNodes();
  await c.eval(() => { const el = document.createElement("div"); el.className = "toast"; el.id = "t-probe"; el.innerHTML = "<span>probe dialog</span>"; document.getElementById("toasts").append(el); return true; });
  let overDlg = null;
  for (let i = 0; i < 8 && !overDlg; i++) { await sleep(500); const ns = uiNodes(), d = byId(ns, "frame-dialog"), t = byId(ns, "frame-toasts");
    if (d && t && inside(ns, t).some((n) => n.text === "probe dialog")) overDlg = { dialog: [d.t, d.b], toast: [t.t, t.b] }; }
  await c.eval(() => { document.getElementById("t-probe")?.remove(); return true; });
  check("frame: a toast over a dialog sheet", !!overDlg && overDlg.toast[0] >= overDlg.dialog[0] && overDlg.toast[1] <= overDlg.dialog[1], JSON.stringify(overDlg));

  // stacked: 라이선스 over 정보; Back closes only the top one
  await c.eval(() => { document.getElementById("dlg-licenses").showModal(); return true; });
  const lic = await pageDlg("dlg-licenses");
  await sleep(1200);
  dn = await dialogNodes();
  const licShown = dn.in.some((n) => n.text === lic.title);
  sh("input keyevent KEYCODE_BACK");
  await sleep(1500);
  about = await pageDlg("dlg-about");
  dn = await dialogNodes();
  const aboutBack = about.open && !(await pageDlg("dlg-licenses")).open && dn.in.some((n) => n.text === about.title);
  if (await c.eval(() => !!document.querySelector("dialog[open]"))) sh("input keyevent KEYCODE_BACK");
  const noneOpen = await c.waitFor(() => !document.querySelector("dialog[open]"), 3000);
  check("frame: stacked dialogs", licShown && aboutBack && noneOpen, JSON.stringify({ lic: lic.title, licShown, aboutBack, noneOpen }));

  // a dialog that refuses to be cancelled (as 여러 개 does while it runs) keeps its sheet: a tap on the scrim asks the
  // page (Back is the page's own Back, which decides for itself: it stops 여러 개 rather than closing it)
  await c.eval(() => { window.__pdfe.openAbout(); document.getElementById("dlg-about").addEventListener("cancel", (e) => e.preventDefault(), { once: true }); return true; });
  const refusing = await dialogNodes();
  sh(`input tap ${Math.round(screenW / 2)} ${Math.max(200, (refusing.box?.t ?? 800) - 200)}`);
  await sleep(1500);
  const refused = { open: (await pageDlg("dlg-about")).open, sheet: !!byId(uiNodes(), "frame-dialog") };
  if (refused.open) sh("input keyevent KEYCODE_BACK");
  const thenClosed = await c.waitFor(() => !document.querySelector("dialog#dlg-about[open]"), 3000);
  await sleep(900);
  check("frame: a dialog that refuses to close stays up", refused.open && refused.sheet && thenClosed, JSON.stringify({ refused, thenClosed }));

  // typing in a dialog: each keystroke reaches the page's field (저장 checks the target as you type); nothing is saved
  const dialogField = async () => {
    await c.eval(() => { window.__pdfe.openSaveDialog({ check: true }); return true; });
    const saveOpen = await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 4000);
    const name0 = await c.eval(() => document.getElementById("save-name").value);
    // the sheet's box shows before it has settled: wait for the field itself
    let nameField = null;
    for (let i = 0; i < 10 && !nameField; i++) {
      const dn = await dialogNodes();
      nameField = dn.ns.find((n) => n.cls === "android.widget.EditText" && n.text === name0 && n.r > n.l);
      if (!nameField) await sleep(400);
    }
    if (!nameField) {
      // no keys without the field: Enter and Back would reach the editor (Back leaves the document)
      await c.eval(() => { document.getElementById("dlg-save")?.close(); return true; });
      await sleep(900);
      return { ok: false, info: { saveOpen, name0, field: false } };
    }
    sh(`input tap ${nameField.x} ${nameField.y}`);
    for (let i = 0; i < 20 && sysBars().imeTop == null; i++) await sleep(300);
    await typeNative(nameField, "ab");
    const typed = await c.waitFor(() => document.getElementById("save-name").value === "ab", 4000);
    await sleep(600);
    const imeTop = sysBars().imeTop, abField = uiNodes().find((n) => n.cls === "android.widget.EditText" && n.text === "ab");
    shot("17-frame-dialog-field");
    // the keyboard's done key puts the keyboard away; it doesn't press 저장 (the page saves on Enter only from fields it
    // chose, and a field of several left blank would be saved blank)
    await c.eval(() => { window.__saves = 0; window.__saveSpy = (e) => { window.__saves++; e.stopImmediatePropagation(); e.preventDefault(); };
      document.getElementById("save-ok")?.addEventListener("click", window.__saveSpy, { capture: true }); return true; });
    sh("input keyevent KEYCODE_ENTER");
    await sleep(1200);
    const doneKey = await c.eval(() => { document.getElementById("save-ok")?.removeEventListener("click", window.__saveSpy, { capture: true });
      return { saves: window.__saves, open: !!document.querySelector("dialog#dlg-save[open]"), name: document.getElementById("save-name").value }; });
    sh("input keyevent KEYCODE_BACK");
    await sleep(800);
    if (await c.eval(() => !!document.querySelector("dialog#dlg-save[open]"))) sh("input keyevent KEYCODE_BACK");
    const saveClosed = await c.waitFor(() => !document.querySelector("dialog#dlg-save[open]"), 3000);
    if (!saveClosed) await c.eval(() => { document.getElementById("dlg-save").close(); return true; });
    await sleep(900);
    return { ok: saveOpen && !!nameField && typed && imeTop != null && !!abField && abField.b <= imeTop && saveClosed
    && doneKey.saves === 0 && doneKey.open && doneKey.name === "ab",
      info: { saveOpen, doneKey, name0, field: !!nameField, typed, imeTop, abField: abField && [abField.t, abField.b], saveClosed } };
  };
  r = await dialogField();
  check("frame: a dialog field", r.ok, JSON.stringify(r.info));

  // 3b: the three typing scenarios, five times each: what is typed reaches the page every time
  const typingRuns = [];
  for (let i = 0; i < 5; i++) {
    for (const [name, fn] of [["redraw", sheetFieldWithRedraw], ["webDialog", sheetFieldUnderWebDialog], ["dialog", dialogField]]) {
      const rr = await fn();
      if (!rr.ok) typingRuns.push({ i, name, info: rr.info });
    }
  }
  check("frame: typing reaches the page, five times over", typingRuns.length === 0, JSON.stringify({ failed: typingRuns.length, of: 15, runs: typingRuns }));

  // 3b: the keyboard next to the sheet. While it is up the bottom bar and what floats step aside (the sheet gets the
  // room); Back puts only the keyboard away and brings them back, the sheets stay open. The page resizes at most twice
  // each way, and a number field gets a number keyboard
  await c.eval(() => { window.__resizes = 0; if (!window.__resizeCount) { window.__resizeCount = true; addEventListener("resize", () => window.__resizes++); } return true; });
  await openInspector();
  await sleep(1200);
  const xOld = await c.eval(() => document.getElementById("f-x")?.value ?? null);
  ns = uiNodes();
  // in the selection's sheet nothing floats (the sheet covers that room): the floating controls come back as they were
  const kbBefore = { modebar: !!byId(ns, "frame-modebar"), floating: !!byId(ns, "frame-floating") };
  await c.eval(() => { window.__resizes = 0; return true; });
  const xNode = xOld != null && await tapInSheet((n) => n.cls === "android.widget.EditText" && n.text === xOld);
  let kbTop = null;
  for (let i = 0; i < 20 && kbTop == null; i++) { await sleep(300); kbTop = sysBars().imeTop; }
  // something is typed before Back: Back sends it (the field lets go with the keyboard, as done would)
  const xWant = xNode ? String(Math.round(parseFloat(xOld)) + 3) : null;
  const xTyped = !!xNode && await typeNative(xNode, xWant);
  await sleep(1200);
  const resUp = await c.eval(() => window.__resizes);
  ns = uiNodes();
  const aside = { modebar: !!byId(ns, "frame-modebar"), floating: !!byId(ns, "frame-floating") };
  await c.eval(() => { window.__resizes = 0; return true; });
  sh("input keyevent KEYCODE_BACK");
  let imeGone = false;
  for (let i = 0; i < 7 && !imeGone; i++) { await sleep(300); imeGone = sysBars().imeTop == null; }
  await sleep(1200);
  const resDown = await c.eval(() => window.__resizes);
  ns = uiNodes();
  const kbBack = { modebar: !!byId(ns, "frame-modebar"), floating: !!byId(ns, "frame-floating"), sheet: !!sheetUp(ns),
    pageSheet: await c.eval(() => document.getElementById("ed-side").classList.contains("open")) };
  check("frame: the bars and floating controls step aside for the keyboard", !!xNode && kbTop != null && kbBefore.modebar && !aside.modebar && !aside.floating
    && imeGone && kbBack.modebar && kbBack.floating === kbBefore.floating && kbBack.sheet && kbBack.pageSheet,
    JSON.stringify({ tapped: !!xNode, kbTop, before: kbBefore, aside, imeGone, back: kbBack }));
  check("frame: the keyboard resizes the page at most twice", kbTop != null && resUp <= 2 && resDown <= 2, JSON.stringify({ up: resUp, down: resDown }));
  const xSent = xTyped && await c.waitFor((v) => parseFloat(document.getElementById("f-x")?.value) === parseFloat(v), 4000, xWant);
  const xFocused = !!uiNodes().find((n) => n.cls === "android.widget.EditText" && n.focused);
  check("frame: Back with the keyboard up sends what was typed", xTyped && xSent && !xFocused,
    JSON.stringify({ xOld, xWant, xTyped, page: await c.eval(() => document.getElementById("f-x")?.value ?? null), stillFocused: xFocused }));
  await c.eval(() => { window.__pdfe.select(null); window.__pdfe.closeSheet(); return true; });
  await sleep(800);
  // 쪽 이동 (the selection's sb-move) asks for a page number: its field gets a number keyboard (EditorInfo's class)
  await c.eval(async () => { const P = window.__pdfe; P.select(P.S.overlays[0].id); await new Promise((r) => setTimeout(r, 500)); document.getElementById("sb-move").click(); return true; });
  const mvOpen = await c.waitFor(() => !!document.getElementById("move-page")?.closest("dialog")?.open, 4000);
  const mvVal = await c.eval(() => document.getElementById("move-page")?.value ?? "");
  const mvDn = await dialogNodes();
  const mvField = mvDn.in.find((n) => n.cls === "android.widget.EditText" && n.text === mvVal) || mvDn.in.find((n) => n.cls === "android.widget.EditText");
  if (mvField) sh(`input tap ${mvField.x} ${mvField.y}`);
  let mvIme = null;
  for (let i = 0; i < 20 && mvIme == null; i++) { await sleep(300); mvIme = sysBars().imeTop; }
  await sleep(500);
  // the EditorInfo the keyboard is serving now (curEditorInfo), not the history after it
  const served = /curEditorInfo:\s*inputType=0x([0-9a-f]+)/i.exec(sh("dumpsys input_method"));
  const mvType = served ? parseInt(served[1], 16) : null;
  if (mvIme != null) sh("input keyevent KEYCODE_BACK");
  await sleep(600);
  if (await c.eval(() => !!document.getElementById("move-page")?.closest("dialog")?.open)) sh("input keyevent KEYCODE_BACK");
  const mvClosed = await c.waitFor(() => !document.getElementById("move-page")?.closest("dialog")?.open, 3000);
  if (!mvClosed) await c.eval(() => { document.getElementById("move-page").closest("dialog").close(); return true; });
  await c.eval(() => { window.__pdfe.select(null); return true; });
  await sleep(800);
  check("frame: a number field gets a number keyboard", mvOpen && !!mvField && mvIme != null && mvType != null && (mvType & 0xf) === 2,
    JSON.stringify({ mvOpen, field: !!mvField, mvIme, mvType: mvType == null ? null : "0x" + mvType.toString(16) }));

  // 3b: TalkBack. Each mode's panel at rest, the selection's sheet and the 저장 dialog sheet are swept for unnamed
  // controls; a dimmed undo or redo says so; the sheet's handle names what a tap does, and does it
  for (const m of ["sign", "cover", "pages", "check"]) {
    await c.eval((id) => { document.querySelector(`#mode-bar [data-mode-btn="${id}"]`)?.click(); return true; }, m);
    await sleep(1400);
    sweep(`mode ${m}`);
  }
  await openInspector();
  await sleep(1200);
  sweep("selection sheet");
  await c.eval(() => { window.__pdfe.select(null); window.__pdfe.closeSheet(); return true; });
  await sleep(900);
  await c.eval(() => { window.__pdfe.openSaveDialog({ check: true }); return true; });
  if (await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 4000)) {
    await dialogNodes(); await sleep(900);
    sweep("저장 dialog");
  }
  await c.eval(() => { document.getElementById("dlg-save")?.close(); return true; });
  await sleep(900);

  // one change: undo is live, redo dimmed (and says so)
  const hist0 = await c.eval(async () => { const P = window.__pdfe; P.closeSheet(); const h = P.S.history.length;
    await P.placeAsset([...P.S.assets.keys()][0], 0); await new Promise((r) => setTimeout(r, 300)); P.select(null);
    return { h, undo: P.t("ed.undo"), redo: P.t("ed.redo") }; });
  await sleep(1500);
  const fl0 = frameControls();
  const undoDim = fl0.find((n) => n.name === hist0.undo), redoDim = fl0.find((n) => n.name === hist0.redo);
  const dimmed = { undo: undoDim ? undoDim.enabled : null, redo: redoDim ? redoDim.enabled : null };
  await c.eval((h) => { const P = window.__pdfe; while (P.S.history.length > h) P.undo(); return true; }, hist0.h);
  await sleep(600);
  check("frame: dimmed undo or redo says so", dimmed.undo === true && dimmed.redo === false, JSON.stringify(dimmed));

  // the handle: a mode's panel at rest that is taller than its rest opens all the way and back (a shorter one has
  // nothing to open: its handle offers only to close)
  const hLabels = await c.eval(() => ({ expand: window.__pdfe.t("sheet.expand"), shrink: window.__pdfe.t("sheet.shrink") }));
  // the handle's words, as TalkBack reads them (Compose puts a merged node's description on a child)
  const handleState = () => { const ns2 = uiNodes(); const h = byId(ns2, "frame-sheet-handle"), sh2 = byId(ns2, "frame-sheet");
    return { desc: h ? frameControls().find((n) => n.id === "frame-sheet-handle")?.name ?? "" : null, h, top: sh2?.t ?? null }; };
  const pageOpen = () => c.eval(() => document.getElementById("ed-side").classList.contains("open"));
  let hMode = null, hs0 = null;
  for (const m of ["sign", "cover", "pages", "check"]) {
    await c.eval((id) => { document.querySelector(`#mode-bar [data-mode-btn="${id}"]`)?.click(); return true; }, m);
    await sleep(600);
    await c.eval(() => { if (!window.__pdfe.SHEET.side) window.__pdfe.openSheet(); return true; });
    await sleep(1400);
    const st = handleState();
    if (st.desc === hLabels.expand) { hMode = m; hs0 = st; break; }
  }
  hs0 = hs0 || handleState();
  const open0 = await pageOpen();
  if (hs0.h) sh(`input tap ${hs0.h.x} ${hs0.h.y}`);
  await sleep(1400);
  const hs1 = handleState(), open1 = await pageOpen();
  if (hs1.h) sh(`input tap ${hs1.h.x} ${hs1.h.y}`);
  await sleep(1400);
  const hs2 = handleState(), open2 = await pageOpen();
  check("frame: the handle expands and shrinks the sheet", hs0.desc === hLabels.expand && hs1.desc === hLabels.shrink && hs2.desc === hLabels.expand
    && hs0.top != null && hs1.top != null && hs1.top < hs0.top - 40 && Math.abs(hs2.top - hs0.top) <= 4 && open0 && open1 && open2,
    JSON.stringify({ mode: hMode, labels: hLabels, rest: [hs0.desc, hs0.top], open: [hs1.desc, hs1.top], back: [hs2.desc, hs2.top], page: [open0, open1, open2] }));
  await c.eval(() => { window.__pdfe.closeSheet(); return true; });
  await sleep(800);

  // 3a: a dialog sheet follows a back swipe from the screen's edge (predictive back): it shrinks while the finger moves,
  // comes back whole when the swipe is cancelled (the page's Back doesn't run), and a finished swipe is the page's Back
  await c.eval(() => { window.__pdfe.openSaveDialog({ check: true }); return true; });
  const pbOpen = await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 4000);
  await sleep(1500);
  const dlgBox = () => byId(uiNodes(), "frame-dialog");
  const pbRest = dlgBox(), pbY = pbRest ? pbRest.y : screenH >> 1;
  const wid = (b) => b ? b.r - b.l : null;
  await c.eval(() => { const P = window.__pdfe; window.__pbHandle = P.handleBack; window.__pbBacks = 0; P.handleBack = (...a) => { window.__pbBacks++; return window.__pbHandle(...a); }; return true; });
  try {
    sh(`input motionevent DOWN 5 ${pbY}; input motionevent MOVE 150 ${pbY}; input motionevent MOVE 300 ${pbY}`);
    await sleep(300);
    const pbSwiped = dlgBox();
    check("frame: a dialog sheet shrinks under a back swipe", pbOpen && !!pbRest && !!pbSwiped && wid(pbRest) - wid(pbSwiped) >= 10,
      JSON.stringify({ pbOpen, rest: wid(pbRest), swiped: wid(pbSwiped) }));
    sh(`input motionevent MOVE 5 ${pbY}; input motionevent UP 5 ${pbY}`);
    await sleep(1000);
    const pbAfter = dlgBox(), pbStill = await c.eval(() => ({ open: !!document.querySelector("dialog#dlg-save[open]"), backs: window.__pbBacks }));
    check("frame: a cancelled back swipe leaves the dialog", pbStill.open && pbStill.backs === 0 && !!pbAfter && !!pbRest && Math.abs(wid(pbAfter) - wid(pbRest)) <= 2,
      JSON.stringify({ ...pbStill, rest: wid(pbRest), after: wid(pbAfter) }));
    sh(`input motionevent DOWN 5 ${pbY}; input motionevent MOVE 150 ${pbY}; input motionevent MOVE 400 ${pbY}; input motionevent UP 400 ${pbY}`);
    const pbClosed = await c.waitFor(() => !document.querySelector("dialog#dlg-save[open]"), 3000);
    const pbBacks = await c.eval(() => window.__pbBacks);
    check("frame: a finished back swipe is the page's Back", pbClosed && pbBacks === 1, JSON.stringify({ pbClosed, pbBacks }));
  } finally {
    await c.eval(() => { if (window.__pbHandle) window.__pdfe.handleBack = window.__pbHandle; delete window.__pbHandle;
      if (document.querySelector("dialog#dlg-save[open]")) document.getElementById("dlg-save").close(); return true; });
    await sleep(900);
  }

  // the native sheet and floating controls step aside under a dialog sheet, and come back after it
  await c.eval(() => { const P = window.__pdfe; P.select(null); if (!P.SHEET.side) P.openSheet(); document.querySelector(".stage").scrollTop = 0; return true; });
  await sleep(1500);
  const native = () => c.eval(() => getComputedStyle(document.documentElement).getPropertyValue("--native-sheet").trim());
  const aside0 = { sheet: !!byId(uiNodes(), "frame-sheet"), inset: await native() };
  await c.eval(() => { window.__pdfe.openAbout(); return true; });
  await dialogNodes();
  await sleep(1000);
  const aside1 = { inset: await native(), float: await c.eval(() => getComputedStyle(document.documentElement).getPropertyValue("--native-float").trim()) };
  await c.eval(() => { document.getElementById("dlg-about").close(); return true; });
  await sleep(1500);
  const aside2 = { sheet: !!byId(uiNodes(), "frame-sheet"), floating: !!byId(uiNodes(), "frame-floating"), inset: await native() };
  check("frame: the sheet steps aside aside1 a dialog sheet", aside0.sheet && aside0.inset !== "0px" && aside1.inset === "0px" && aside1.float === "0px" && aside2.sheet && aside2.floating && aside2.inset !== "0px",
    JSON.stringify({ before: aside0, under: aside1, after: aside2 }));
  await c.eval(() => { window.__pdfe.closeSheet(); return true; });
  await sleep(600);
  // the item placed for these checks goes again
  await c.eval((id) => { const P = window.__pdfe; P.select(id); document.getElementById("sb-del").click(); P.select(null); return true; }, fl.id);
  await sleep(600);

  // 600dp and wider: the modes are a rail at the side
  try {
    sh("wm density 240");
    await sleep(2500);
    ns = uiNodes();
    const rail = byId(ns, "frame-moderail");
    const pagesItem = inside(ns, rail).find((n) => n.text === labels[2]);
    if (pagesItem) sh(`input tap ${pagesItem.x} ${pagesItem.y}`);
    const railMode = await c.waitFor(() => window.__pdfe.S.mode === "pages", 3000);
    shot("13-frame-rail");
    check("frame: 600dp and wider → a rail (no bottom mode bar; a rail item sets the mode)", !!rail && !byId(ns, "frame-modebar") && railMode, JSON.stringify({ rail: !!rail, bar: !!byId(ns, "frame-modebar"), item: !!pagesItem, railMode }));
  } finally {
    sh("wm density reset");
  }
  await sleep(2000);
  // the page's wide layout (880px and up) keeps its own toolbar and panels: native draws no bars there, and the page's
  // own bars clear the system bars the frame reports (the window stays edge to edge)
  try {
    sh("wm density 160");
    await sleep(2500);
    ns = uiNodes();
    const wideP = await c.eval(() => {
      const d = document.createElement("div"); d.style.cssText = "position:fixed;top:0;width:1px;height:var(--sat)"; document.body.append(d);
      const sat = d.getBoundingClientRect().height; d.remove();
      return { chrome: document.documentElement.classList.contains("native-chrome"), titlebar: getComputedStyle(document.querySelector(".titlebar")).display, sat, dpr: devicePixelRatio, W: innerWidth };
    });
    const statusW = sysBars().statusPx;
    shot("13b-frame-wide");
    check("frame: the page's wide layout keeps its own bars (no native bars; its top safe area is the status bar)",
      wideP.W >= 880 && !wideP.chrome && wideP.titlebar !== "none" && !byId(ns, "frame-topbar") && !byId(ns, "frame-moderail") && !byId(ns, "frame-modebar") && Math.abs(wideP.sat * wideP.dpr - statusW) <= 3,
      JSON.stringify({ ...wideP, statusPx: statusW, top: !!byId(ns, "frame-topbar") }));
  } finally {
    sh("wm density reset");
  }
  await sleep(2500);
  await c.eval(() => { window.__pdfe.closeSheet(); return true; });

  // the language switch relabels the native bars
  const lang0 = await c.eval(() => document.documentElement.lang === "ko" ? "ko" : "en");
  const other = lang0 === "ko" ? "en" : "ko";
  await c.eval((l) => { window.__pdfe.setLang(l); return true; }, other);
  await sleep(800);
  const relabeled = await c.eval(() => ["sign", "cover", "pages", "check"].map((m) => window.__pdfe.t("mode." + m)));
  const shown2 = inBar(uiNodes()).map((n) => n.text);
  await c.eval((l) => { window.__pdfe.setLang(l); return true; }, lang0);
  await sleep(800);
  check(`frame: switching the language (${other}) relabels the native bar`, shown2.join("|") === relabeled.join("|") && relabeled.join() !== labels.join(), JSON.stringify({ shown2, relabeled }));

  // a web dialog is modal: a native mode tab waits behind it, and the native back closes it first, as Back does. The
  // language switch relaid the page out, which can tuck the bars away: scrolling up brings them back, as a reader would
  await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
  await sleep(1200);
  const mode0 = await c.eval(() => window.__pdfe.S.mode);
  await c.eval(() => { document.getElementById("dlg-sealer").showModal(); return true; });
  await sleep(600);
  const otherTab = inBar(uiNodes()).find((n) => n.text === labels[mode0 === "pages" ? 1 : 2]);
  if (otherTab) sh(`input tap ${otherTab.x} ${otherTab.y}`);
  await sleep(900);
  const held = await c.eval(() => ({ mode: window.__pdfe.S.mode, open: !!document.querySelector("dialog#dlg-sealer[open]") }));
  const backTap = await tapWhere((n) => n.desc === head.back, 5000);
  const dlgClosed = await c.waitFor(() => !document.querySelector("dialog#dlg-sealer[open]"), 3000);
  await sleep(600);
  const stayed = await c.eval(() => window.__pdfe.S.view);
  if (!dlgClosed) await c.eval(() => { document.getElementById("dlg-sealer").close(); return true; });
  check("frame: a web dialog is modal for the native bars (a mode tab waits; the native back closes the dialog, not the document)",
    !!otherTab && held.mode === mode0 && held.open && !!backTap && dlgClosed && stayed === "editor", JSON.stringify({ tab: !!otherTab, mode0, held, back: !!backTap, dlgClosed, stayed }));

  // 3a: the floating controls slide away under a web dialog and come back when it closes
  await c.eval(() => { document.getElementById("dlg-sealer").showModal(); return true; });
  let floatAway = false;
  for (const end = Date.now() + 3000; Date.now() < end && !floatAway;) { floatAway = !byId(uiNodes(), "frame-floating"); if (!floatAway) await sleep(200); }
  await c.eval(() => { document.getElementById("dlg-sealer").close(); return true; });
  const zoomOutLabel = await c.eval(() => window.__pdfe.t("ed.zoomOut"));
  let floatBack = false;
  for (const end = Date.now() + 1500; Date.now() < end && !floatBack;) { const ns2 = uiNodes(); floatBack = inside(ns2, byId(ns2, "frame-floating")).some((n) => n.desc === zoomOutLabel && n.b > n.t); if (!floatBack) await sleep(200); }
  check("frame: the floating controls come back after a web dialog", floatAway && floatBack, JSON.stringify({ floatAway, floatBack }));

  // the native back goes to the Library, whose bar is native too. The language switch relaid the page out, which can
  // tuck the bars away: scrolling up brings them back, as a reader would
  await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
  await sleep(1200);
  const back = await tapWhere((n) => n.desc === head.back, 5000);
  const atHome = await c.waitFor(() => window.__pdfe.S.view === "home", 5000);
  await sleep(900);
  ns = uiNodes();
  sweep("Library");
  const lib = await c.eval(() => { return { lib: document.querySelector("#bb-lib span")?.textContent || "", open: window.__pdfe.t("open.new") }; });
  const libBar = byId(ns, "frame-librarybar");
  const libIn = inside(ns, libBar);
  check("frame: the native back goes to the Library; the Library bar shows its three buttons",
    !!back && atHome && !!libBar && libIn.some((n) => n.text === lib.lib || n.desc === lib.lib) && libIn.some((n) => n.text === lib.open) && libBar.b >= screenH - 1,
    JSON.stringify({ back: !!back, atHome, bar: libBar && [libBar.t, libBar.b], screenH, inBar: libIn.map((n) => n.text || n.desc), lib }));
  shot("12-frame-home");

  // a native menu's item runs the page's: ⋮ → 정보 opens the page's about dialog
  const more = await c.eval(() => ({ label: document.getElementById("btn-more").getAttribute("aria-label") || "", about: window.__pdfe.t("about.btn") }));
  const moreTap = await tapIn("frame-topbar", (n) => n.desc === more.label);
  await sleep(1200);
  const aboutTap = await tapIn("frame-menu", (n) => n.text === more.about);
  const aboutOpen = await c.waitFor(() => !!document.querySelector("dialog#dlg-about[open]"), 3000);
  await c.eval(() => { document.getElementById("dlg-about").close(); return true; });
  await sleep(900);
  check("frame: a menu item runs the page's", !!moreTap && !!aboutTap && aboutOpen, JSON.stringify({ more, moreTap: !!moreTap, aboutTap: !!aboutTap, aboutOpen }));

  // the Library's sheet is native too, and opening it brings a tucked-away top bar back
  await c.eval(() => { const m = document.querySelector(".home-main"); m.scrollTop = 0; return true; });
  for (let i = 0; i < 6; i++) { await c.eval(() => { document.querySelector(".home-main").scrollBy(0, 80); return true; }); await sleep(120); }
  await sleep(600);
  const homeTitle = await c.eval(() => document.querySelector("#home-side .sheet-title")?.textContent.trim() || "");
  const libTap = await tapWhere((n) => (n.text === lib.lib || n.desc === lib.lib) && n.y > screenH / 2, 5000);
  await sleep(1500);
  ns = uiNodes();
  const libSheet = { up: !!sheetUp(ns), title: inSheet(ns).some((n) => n.text === homeTitle), topBar: !!byId(ns, "frame-topbar"), side: await c.eval(() => window.__pdfe.SHEET.side?.id || null) };
  shot("12b-frame-library-sheet");
  check("frame: the Library's sheet", !!libTap && libSheet.up && libSheet.title && libSheet.topBar && libSheet.side === "home-side", JSON.stringify({ tapped: !!libTap, homeTitle, ...libSheet }));
  await c.eval(() => { window.__pdfe.closeSheet(); document.querySelector(".home-main").scrollTop = 0; return true; });
  await sleep(1200);

  // a web dialog's header clears the native top bar (the page pads it by --sat, now --native-top). The sealer stays a
  // web dialog (its passwords); the others are native sheets from 2c and 2d
  await c.eval(() => { document.getElementById("dlg-sealer").showModal(); return true; });
  await c.waitFor(() => !!document.querySelector("dialog#dlg-sealer[open]"), 3000);
  await sleep(500);
  const topHome = byId(uiNodes(), "frame-topbar");
  const dlgTop = await c.eval(() => { const h = document.querySelector("dialog#dlg-sealer[open] .dlg-head"); return h ? h.getBoundingClientRect().top + parseFloat(getComputedStyle(h).paddingTop) : null; });
  shot("14-frame-dialog");
  sh("input keyevent KEYCODE_BACK");
  const closed = await c.waitFor(() => !document.querySelector("dialog#dlg-sealer[open]"), 3000);
  if (!closed) await c.eval(() => { document.getElementById("dlg-sealer").close(); return true; });
  check("frame: a web dialog clears the top bar (its header's content starts below the native bar; Back closes it)",
    dlgTop != null && !!topHome && dlgTop * dpr >= topHome.b - 1 && closed, JSON.stringify({ dlgTop: dlgTop && dlgTop * dpr, topBottom: topHome && topHome.b, closed }));

  // the keyboard pushes the page up: the WebView ends above it and a field near the page's bottom stays above it.
  // The Library's search shows only with documents in it, so a field the test adds stands in for the page's own
  const field = await c.eval(() => {
    const f = document.createElement("input"); f.id = "frame-kb-probe"; f.style.cssText = "position:fixed;left:24px;right:24px;bottom:24px;height:40px;z-index:999";
    document.body.append(f); const r = f.getBoundingClientRect(); return { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
  });
  sh(`input tap ${Math.round(field.x * dpr)} ${Math.round(field.y * dpr)}`);
  let ime = null;
  for (let i = 0; i < 20 && ime == null; i++) { await sleep(300); ime = sysBars().imeTop; }
  await sleep(800);
  const webK = uiNodes().find((n) => n.cls === "android.webkit.WebView");
  const fieldB = await c.eval(() => document.getElementById("frame-kb-probe").getBoundingClientRect().bottom);
  shot("15-frame-keyboard");
  if (ime != null) sh("input keyevent KEYCODE_BACK"); // only to close the keyboard: without it, Back leaves the Library
  check("frame: the keyboard (the WebView ends at or above the keyboard; a field at the page's bottom stays above it)",
    ime != null && !!webK && webK.b <= ime + 1 && webK.t + fieldB * dpr <= ime, JSON.stringify({ imeTop: ime, webBottom: webK && webK.b, field: webK && webK.t + fieldB * dpr }));
  await sleep(800);
  await c.eval(() => { document.getElementById("frame-kb-probe")?.remove(); return true; });

  // under 360dp: the Library bar's 서명·도장 is an icon
  try {
    sh("wm density 520");
    await sleep(2500);
    ns = uiNodes();
    const narrowIn = inside(ns, byId(ns, "frame-librarybar"));
    shot("16-frame-narrow");
    check("frame: under 360dp → the Library bar's 서명·도장 is an icon", narrowIn.some((n) => n.desc === lib.lib) && !narrowIn.some((n) => n.text === lib.lib), JSON.stringify(narrowIn.map((n) => [n.text, n.desc])));
  } finally {
    sh("wm density reset");
  }
  await sleep(2000);

  // dark mode follows the system: the page and the native bars
  try {
    sh("cmd uimode night yes");
    await sleep(2500);
    const darkPage = await c.eval(() => matchMedia("(prefers-color-scheme: dark)").matches);
    const t = byId(uiNodes(), "frame-topbar");
    const lum = t ? luminanceAt(t.x, t.b - 8) : 1;
    shot("17-frame-dark");
    check("frame: dark mode follows the system (the page's prefers-color-scheme and the native top bar)", darkPage && lum < 0.3, JSON.stringify({ darkPage, lum: +lum.toFixed(3) }));
  } finally {
    sh("cmd uimode night no");
  }
  await sleep(1500);

  // the system back key still reaches the page: editor → Library
  await c.eval(() => window.__pdfe.loadSample());
  await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000);
  await sleep(800);
  sh("input keyevent KEYCODE_BACK");
  const backHome = await c.waitFor(() => window.__pdfe.S.view === "home", 5000);
  check("frame: the system back key from the editor goes to the Library", backHome);

  check("frame: every native control has a name", unnamed.length === 0 && swept.length >= 8 && swept.every(([, n]) => n > 0),
    JSON.stringify({ swept, unnamed: unnamed.slice(0, 12) }));
  check("frame: no console errors in the frame section", !errorsIn("frame").length, errorsIn("frame"));
  // the rest of the run expects the example document in the editor. 3a: the Library bar (72dp) fades through to the
  // mode bar (64dp) without a size animation, so the page sees at most two resizes, not one per frame
  await c.eval(() => { window.__resizes = 0; if (!window.__resizeCount) { window.__resizeCount = true; addEventListener("resize", () => window.__resizes++); } return true; });
  await c.eval(() => window.__pdfe.loadSample());
  await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000);
  await sleep(1500);
  const resizes = await c.eval(() => window.__resizes);
  check("frame: a bar swap resizes the page at most twice", resizes >= 1 && resizes <= 2, resizes);
  // while the Library bar fades out the bars' box keeps its 72dp: the mode bar sits at the box's bottom from the start,
  // not at its top and then 8dp lower once the Library bar is gone. Animations slowed 20 times catch it mid-swap
  sh("input keyevent KEYCODE_BACK");
  await c.waitFor(() => window.__pdfe.S.view === "home", 5000);
  await sleep(1500);
  const swapScale0 = sh("settings get global animator_duration_scale");
  let midBar = null;
  try {
    sh("settings put global animator_duration_scale 20");
    await c.eval(() => window.__pdfe.loadSample());
    await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.modeBarShown !== false, 30_000);
    midBar = byId(uiNodes(), "frame-modebar");
  } finally {
    sh(swapScale0 === "null" || swapScale0 === "" ? "settings delete global animator_duration_scale" : `settings put global animator_duration_scale ${swapScale0}`);
  }
  await sleep(2500);
  const restBar = byId(uiNodes(), "frame-modebar");
  check("frame: the mode bar keeps to the bottom while the Library bar leaves", !!midBar && !!restBar && midBar.b === restBar.b,
    JSON.stringify({ mid: midBar && [midBar.t, midBar.b], rest: restBar && [restBar.t, restBar.b] }));
  setPhase(before);
}

/* ---------------- run ---------------- */
let emu = null;
const SCAN_ONLY = process.argv.includes("--scan-only");
const SHOTS = arg("--shots") || OUT;

/* ---------------- scan with the camera (S2) ---------------- */
// docs/superpowers/specs/2026-12-22-easy-flow-design.md, part A. desktop.scanPages() opens the native scan flow
// (ScanActivity: the live camera, the check, the corners); the debug test hook (SealworksScan.testHook) hands it photos
// instead of the camera's: the first is taken by itself as the camera screen opens, then one for each press of the
// shutter. The flow is driven through uiautomator (its controls are Compose test tags as resource ids), what it did is
// read from logcat (SealworksScan), and what the page gets is what scanPages() resolves. The live finding itself (the
// outline, the ring, the shot by itself) is LiveTrackerTest's (JVM) and a real phone's: an emulator's camera sees no paper.
// a photo of a sheet of paper on a dark desk, drawn in the page when the Rust fixture isn't there: base64 JPEG
const drawPaperPhoto = async () => {
  const cv = document.createElement("canvas"); cv.width = 1600; cv.height = 1200;
  const g = cv.getContext("2d");
  g.fillStyle = "#4a3426"; g.fillRect(0, 0, cv.width, cv.height);
  for (let i = 0; i < 3000; i++) { g.fillStyle = `rgba(${30 + (i * 37) % 60},${20 + (i * 17) % 30},10,0.25)`; g.fillRect((i * 97) % 1600, (i * 53) % 1200, 3 + (i % 7), 2); }
  const q = [[420, 140], [1230, 210], [1180, 1110], [360, 1040]];
  g.fillStyle = "rgba(0,0,0,0.35)"; g.beginPath(); q.forEach(([x, y], i) => (i ? g.lineTo(x + 14, y + 16) : g.moveTo(x + 14, y + 16))); g.fill();
  g.fillStyle = "#f4f1ea"; g.beginPath(); q.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y))); g.closePath(); g.fill();
  g.save(); g.transform(1, 0.086, -0.066, 1, 0, 0); g.fillStyle = "#222"; g.font = "bold 40px sans-serif";
  g.fillText("계약서 CONTRACT", 520, 240);
  g.font = "26px sans-serif";
  for (let i = 0; i < 18; i++) g.fillText(`${i + 1}. 휴대폰 010-1234-56${String(10 + i)} 의 내용을 확인합니다`, 480, 320 + i * 40);
  g.restore();
  const u = cv.toDataURL("image/jpeg", 0.9);
  return u.slice(u.indexOf(",") + 1);
};
async function checkScan(c) { // -> the CDP connection (a new one after the process restart)
  fs.mkdirSync(SHOTS, { recursive: true });
  const scanShot = (name) => {
    if (DISPLAY === null) DISPLAY = (/Display (\d+)/.exec(sh("dumpsys SurfaceFlinger --display-id")) || [])[1] || "";
    const f = path.join(SHOTS, `${name}.png`);
    fs.writeFileSync(f, adbBuf("exec-out", "screencap", "-p", ...(DISPLAY ? ["-d", DISPLAY] : [])));
    console.log(`     screenshot ${f}`);
  };
  const perms = sh(`dumpsys package ${PKG} | grep -E "android.permission" || true`);
  check("scan: the camera is the only thing asked for (and no network)", /android\.permission\.CAMERA/.test(perms) && !/INTERNET/.test(perms), perms.split("\n").filter(Boolean).map((x) => x.trim()).join(", ") || "none");
  const has = await c.eval(async () => typeof (await window.claude.use("desktop")).scanPages === "function");
  if (!check("scan: desktop.scanPages is there (SealworksScan registered)", has)) return;

  // the photo: the Rust agent's fixture, else one drawn in the page
  const FIX = path.join(DESKTOP, "test", "fixtures", "scan", "paper-photo.jpg");
  const fromFixture = fs.existsSync(FIX);
  const jpeg = fromFixture ? fs.readFileSync(FIX) : Buffer.from(await c.eval(drawPaperPhoto), "base64");
  const local = path.join(OUT, "scan-photo.jpg");
  fs.writeFileSync(local, jpeg);
  const push = (name, file = local) => {
    adb("push", file, `/data/local/tmp/${name}`);
    sh(`cat /data/local/tmp/${name} | run-as ${PKG} sh -c 'mkdir -p files/test-docs && cat > files/test-docs/${name}'`);
    sh(`rm -f /data/local/tmp/${name}`);
  };
  push("scan-photo.jpg");
  console.log(`     photo: ${fromFixture ? FIX : "drawn in the page (no fixture yet)"}, ${jpeg.length} bytes`);

  const byId = (id) => uiNodes().find((n) => n.id === id);
  const waitId = async (id, ms = 20_000, gone = false) => {
    const end = Date.now() + ms;
    while (Date.now() < end) { const n = byId(id); if (gone ? !n : n) return n || true; await sleep(400); }
    return null;
  };
  const tapId = async (id) => { const n = await waitId(id); if (n && n !== true) sh(`input tap ${n.x} ${n.y}`); return n; };
  const log = () => sh("logcat -d -s SealworksScan:I").split("\n").filter((l) => / SealworksScan: /.test(l)).map((l) => l.replace(/^.*SealworksScan: /, ""));
  const waitLog = async (re, ms = 30_000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) { const l = log().filter((x) => re.test(x)); if (l.length) return l; await sleep(400); }
    return [];
  };
  // the pages' own work (finding, flattening) is done: nothing in the check spins
  const idle = () => waitId("scan-working", 60_000, true);
  const taken = (n) => waitLog(new RegExp(`^page ${n} taken`), 30_000);
  // starts the flow from the page without waiting (and the log afresh): window.__scan gets what scanPages() resolves (or its error)
  const start = (o) => (sh("logcat -c"), c.eval(async (opts) => {
    await window.__sealworksTest.Scan.testHook(opts);
    window.__scan = null;
    (await window.claude.use("desktop")).scanPages().then(
      async (v) => {
        // how much of each page is ink (dark pixels): a flattened sheet of text has some, a blank page none
        const ink = async (b64) => {
          const bmp = await createImageBitmap(new Blob([Uint8Array.from(atob(b64), (ch) => ch.charCodeAt(0))], { type: "image/jpeg" }));
          const cv = new OffscreenCanvas(bmp.width, bmp.height), g = cv.getContext("2d"); g.drawImage(bmp, 0, 0);
          const d = g.getImageData(0, 0, bmp.width, bmp.height).data; let n = 0;
          for (let i = 0; i < d.length; i += 4) if (d[i] * 0.3 + d[i + 1] * 0.59 + d[i + 2] * 0.11 < 100) n++;
          return n / (d.length / 4);
        };
        window.__scanJpegs = v.map((p) => p.jpeg);
        window.__scan = { pages: await Promise.all(v.map(async (p) => ({ w: p.w, h: p.h, len: p.jpeg.length, jpeg: p.jpeg.slice(0, 4), ink: await ink(p.jpeg) }))) };
      },
      (e) => { window.__scan = { error: `${e.code}: ${e.message}` }; });
    return true;
  }, o));
  const result = async () => { await c.waitFor(() => window.__scan !== null, 30_000); return c.eval(() => window.__scan); };
  // every file under cache/scan (each flow has a folder of its own there), as one line each
  const scanFiles = () => sh(`run-as ${PKG} sh -c 'find cache/scan -type f 2>/dev/null' || true`).trim();
  const appPid = () => sh(`pidof ${PKG} || true`).trim();
  // the app's process dies while it is in the background: am kill, as the system does; kill -9 if that didn't take
  const killApp = async () => {
    const pid = appPid();
    c.close();
    sh(`am kill ${PKG}`);
    for (let i = 0; i < 20 && appPid() === pid; i++) await sleep(250);
    if (appPid() === pid) sh(`run-as ${PKG} kill -9 ${pid}`);
    for (let i = 0; i < 40 && appPid() === pid; i++) await sleep(250);
    return !!pid && appPid() !== pid;
  };
  // back in the page after the app's process came back (a new WebView): the CDP connection and the page ready again
  const reattach = async () => {
    ({ c } = await attach());
    await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 60_000);
  };
  // the document open in the page ({ id, pages } or null), and whether a scanned page has landed since [was]: the
  // recreated page may reopen the document it had (the page is added to it), or the page makes a new one
  const openDoc = () => c.eval(() => (window.__pdfe.S.view === "editor" && window.__pdfe.S.rec ? { id: window.__pdfe.S.rec.id, pages: window.__pdfe.S.pages.length } : null));
  const landedSince = (was, n) => c.waitFor((w, k) => {
    const S = window.__pdfe.S;
    if (S.view !== "editor" || window.__pdfeScan.SCAN.busy || !S.rec) return false;
    return w && S.rec.id === w.id ? S.pages.length === w.pages + k : S.pages.length === k;
  }, 120_000, was, n);

  try {
    // ---- two pages: the first taken by itself, the second by the shutter; the check, its sheet, the corners, done ----
    sh("logcat -c");
    await start({ photos: ["scan-photo.jpg", "scan-photo.jpg"] });
    const first = await taken(1);
    check("scan: the camera screen opens and the first page is taken by itself (test hook)", first.length > 0 && !!(await waitId("scan-shutter", 5000)));
    const dpi = +(/(\d+)/.exec(sh("wm density").split("\n").pop())?.[1] || 420);
    const named = (what, ids) => {
      const cs = frameControls(), unnamed = cs.filter((x) => !x.name), missing = ids.filter((id) => !cs.some((x) => x.id === id));
      const small = cs.filter((x) => { const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(x.bounds); return b && ((+b[3] - +b[1]) * 160 / dpi < 47.5 || (+b[4] - +b[2]) * 160 / dpi < 47.5); });
      check(`scan: ${what}: every control is there, named for TalkBack, 48dp`, !missing.length && !unnamed.length && !small.length,
        `missing ${missing.join(",")}; unnamed ${JSON.stringify(unnamed.map((x) => x.id || x.cls))}; small ${JSON.stringify(small.map((x) => `${x.id || x.name} ${x.bounds}`))}`);
    };
    await sleep(800);
    named("camera", ["scan-close", "scan-pick", "scan-shutter", "scan-done", "scan-auto", "scan-manual"]);
    check("scan: the camera says one line", !!byId("scan-line")?.desc, byId("scan-line")?.desc);
    scanShot("scan-camera");
    sh("input keyevent KEYCODE_VOLUME_DOWN"); // a volume key is the shutter
    check("scan: a volume key takes the next page", (await taken(2)).length > 0);
    await sleep(800);
    check("scan: 완료 counts the pages", /2/.test(byId("scan-done")?.desc || ""), byId("scan-done")?.desc);
    const found = (await waitLog(/^found /))[0] || "";
    check("scan: the paper's corners are found behind the camera, without a doubt", /^found \d+x\d+ quad=\d/.test(found) && !/doubtful/.test(found), found);

    await tapId("scan-done");
    await waitId("scan-use", 10_000); await idle();
    named("check", ["scan-back", "scan-more", "scan-use", "scan-fix"]);
    check("scan: the check asks one question, on page 1 of 2", !!byId("scan-title")?.text && /1.*2|2.*1/.test(byId("scan-count")?.desc || byId("scan-count")?.text || ""), `${byId("scan-title")?.text} ${byId("scan-count")?.desc}`);
    scanShot("scan-check");
    // 색 바꾸기: every page
    sh("logcat -c");
    await tapId("scan-fix"); await waitId("scan-change-look", 5000); await sleep(500);
    scanShot("scan-fix-sheet");
    await tapId("scan-change-look"); await waitId("scan-look-bw", 5000); await sleep(400);
    scanShot("scan-look-sheet");
    await tapId("scan-look-bw");
    await waitFor(() => log().filter((l) => /^page \d+x\d+ look=BW/.test(l)).length >= 2, 60_000);
    check("scan: 흑백 is applied to every page", log().filter((l) => /^page \d+x\d+ look=BW/.test(l)).length === 2);
    // 모서리 맞추기 on page 1
    await tapId("scan-fix"); await tapId("scan-fix-corners");
    await waitId("scan-corner-0", 30_000); await sleep(500);
    // the corner handles take drags, not taps: each is named, 48dp, with TalkBack actions to move it
    const handles = [0, 1, 2, 3].map((i) => byId(`scan-corner-${i}`));
    check("scan: four named 48dp corner handles", handles.every((h) => h && h.desc && (h.r - h.l) * 160 / dpi >= 47.5 && (h.b - h.t) * 160 / dpi >= 47.5),
      handles.map((h) => h && `${h.desc} ${h.r - h.l}x${h.b - h.t}px`).join("; "));
    scanShot("scan-corners");
    // drag the top-left corner inwards (a slow swipe, as a finger)
    const c0 = byId("scan-corner-0");
    sh(`input swipe ${c0.x} ${c0.y} ${c0.x + 60} ${c0.y + 45} 900`);
    await sleep(500);
    const c0b = byId("scan-corner-0");
    check("scan: a corner drags with the finger", c0b && Math.abs(c0b.x - (c0.x + 60)) <= 12 && Math.abs(c0b.y - (c0.y + 45)) <= 12, `handle ${c0.x},${c0.y} -> ${c0b?.x},${c0b?.y}`);
    // dragged past the opposite corner, it stops where the outline would fold
    const c2 = byId("scan-corner-2");
    sh(`input swipe ${c0b.x} ${c0b.y} ${c2.x + 40} ${c2.y + 40} 900`);
    await sleep(800);
    const c0c = byId("scan-corner-0");
    check("scan: a corner can't be dragged past the opposite one (the outline stays convex)", c0c && c0c.x < c2.x && c0c.y < c2.y, `${c0c?.x},${c0c?.y} vs opposite ${c2.x},${c2.y}`);
    // a magnifier while dragging: a screenshot mid-drag
    sh(`(input swipe ${c0c.x} ${c0c.y} ${c0b.x} ${c0b.y} 2500) >/dev/null 2>&1 &`);
    await sleep(1300);
    scanShot("scan-dragging-loupe");
    await sleep(1800);
    // dark: the same screen in the system's dark theme
    const nightWas = sh("cmd uimode night").trim();
    sh("cmd uimode night yes");
    await sleep(2500);
    scanShot("scan-dark");
    sh(`cmd uimode night ${/yes/.test(nightWas) ? "yes" : /auto/.test(nightWas) ? "auto" : "no"}`);
    await sleep(1500);
    check("scan: the screen stays through a theme change (handled in place)", !!byId("scan-corner-0"));
    sh("logcat -c");
    await tapId("scan-set-corners");
    const p1 = (await waitLog(/^page \d+x\d+/, 60_000))[0] || "";
    check("scan: 이대로 맞추기 goes back to the check and flattens the page again", !!p1 && !!(await waitId("scan-use", 5000)), p1);
    // 돌리기 on page 2
    const pager = byId("scan-pages");
    sh(`input swipe ${pager.r - 60} ${pager.y} ${pager.l + 60} ${pager.y} 250`);
    await sleep(1200);
    sh("logcat -c");
    await tapId("scan-fix"); await tapId("scan-turn");
    const p2 = (await waitLog(/^page \d+x\d+ .*turns=1/, 60_000))[0] || "";
    check("scan: 돌리기 turns the page in view (the second, swiped to)", !!p2, p2);
    await idle();
    scanShot("scan-check-turned");
    await tapId("scan-use");
    const r = await result();
    const [w1, h1] = (/page (\d+)x(\d+)/.exec(p1) || []).slice(1).map(Number);
    check("scan: the page gets 2 flattened JPEGs from desktop.scanPages()", r?.pages?.length === 2 && r.pages.every((p) => p.jpeg === "/9j/" && p.w > 100 && p.h > 100 && p.len > 1000), JSON.stringify(r));
    // the photo is of an upright sheet: the turned second page comes out landscape
    for (const [i, b64] of (await c.eval(() => window.__scanJpegs || [])).entries()) fs.writeFileSync(path.join(SHOTS, `scan-result-${i}.jpg`), Buffer.from(b64, "base64"));
    check("scan: each flattened page has the sheet's ink on it, not a blank page", r?.pages?.length === 2 && r.pages.every((p) => p.ink > 0.004), JSON.stringify(r?.pages?.map((p) => p.ink)));
    check("scan: long side at most 2400, and the turned page comes out turned", r?.pages?.every((p) => Math.max(p.w, p.h) <= 2400) && r.pages[0].w === w1 && r.pages[0].h === h1 && r.pages[1].w > r.pages[1].h, `${p1} / ${p2}`);
    check("scan: no scan files are left once the page has the pages", (await waitFor(() => scanFiles() === "", 5000)), scanFiles());

    // ---- Back: from the check to the camera with the page kept; from the camera it asks first; 버리기 answers [] ----
    sh("logcat -c");
    await start({ photos: ["scan-photo.jpg"] });
    await taken(1); await sleep(800);
    await tapId("scan-done"); await waitId("scan-use", 10_000);
    sh("input keyevent KEYCODE_BACK");
    check("scan: Back from the check goes to the camera and keeps the page", !!(await waitId("scan-shutter", 5000)) && /1/.test(byId("scan-done")?.desc || ""));
    sh("input keyevent KEYCODE_BACK");
    const ask = await waitId("scan-discard", 5000);
    scanShot("scan-discard-ask");
    check("scan: Back from the camera with a page taken asks before throwing it away", !!ask);
    await tapId("scan-discard");
    const rc = await result();
    check("scan: 버리기 answers [] and leaves no files", Array.isArray(rc?.pages) && rc.pages.length === 0 && (await waitFor(() => scanFiles() === "", 5000)), JSON.stringify(rc) + " " + scanFiles());

    // ---- no camera: what to do instead, in one tap; Back answers [] at once ----
    await start({ noCamera: true });
    const instead = await waitId("scan-pick", 10_000);
    scanShot("scan-no-camera");
    check("scan: no camera -> the photo picker is offered", !!instead, byId("scan-title")?.text);
    sh("input keyevent KEYCODE_BACK");
    const rn = await result();
    check("scan: ... and Back with nothing taken is [] with no question", Array.isArray(rn?.pages) && rn.pages.length === 0, JSON.stringify(rn));

    // ---- the permission (never given yet: the app was just installed): asked as the camera opens; refused, the screen says why and offers both ways on ----
    await start({});
    const deny = async () => { for (let i = 0; i < 20; i++) { const n = uiNodes().find((x) => /permission_deny_button/.test(x.id)); if (n) { sh(`input tap ${n.x} ${n.y}`); return true; } await sleep(400); } return false; };
    const asked = await deny();
    const allow = await waitId("scan-allow", 8000);
    scanShot("scan-refused");
    check("scan: the system asks as the camera opens; refused, 카메라 허용하기 and 사진에서 고르기 stay", asked && !!allow && !!byId("scan-pick"), byId("scan-title")?.text);
    sh("input keyevent KEYCODE_BACK"); await result();
    // allowed: the emulator's own camera comes up
    sh(`pm grant ${PKG} android.permission.CAMERA`);
    sh("logcat -c");
    await start({});
    const up = await waitLog(/^camera up/, 20_000);
    await sleep(1500);
    scanShot("scan-live");
    check("scan: allowed, the live camera comes up", up.length > 0 && !!byId("scan-shutter"), up[0] || log().slice(-3).join(" / "));
    sh("input keyevent KEYCODE_BACK");
    if (await waitId("scan-discard", 2000)) await tapId("scan-discard");
    await result();

    // ---- landscape and a Flip's cover screen: every control on screen and reachable ----
    const fits = (what, need) => {
      // the display as it is now (turned: wm size stays the portrait one)
      const [sw, sh2] = (/cur=(\d+)x(\d+)/.exec(sh("dumpsys window displays")) || []).slice(1).map(Number);
      const cs = frameControls();
      const out = cs.filter((x) => { const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(x.bounds); return !b || +b[1] < 0 || +b[2] < 0 || +b[3] > sw || +b[4] > sh2; });
      const missing = need.filter((id) => !cs.some((x) => x.id === id));
      check(`scan: ${what}: the controls are all on screen`, !out.length && !missing.length, `missing ${missing.join(",")}; off ${out.map((x) => x.id).join(",")}`);
    };
    const CAMERA = ["scan-close", "scan-shutter", "scan-done"], CHECK = ["scan-back", "scan-more", "scan-use", "scan-fix"];
    sh("logcat -c");
    await start({ photos: ["scan-photo.jpg", "scan-photo.jpg"] });
    await taken(1); await tapId("scan-shutter"); await taken(2); await sleep(800);
    const everywhere = async (step, need) => {
      await withSetting("system", "accelerometer_rotation", 0, () => withSetting("system", "user_rotation", 1, async () => {
        await sleep(2000);
        fits(`${step}, landscape`, need); scanShot(`scan-${step}-landscape`);
      }, 1500));
      const sizeWas = /Override size: (\d+x\d+)/.exec(sh("wm size"))?.[1] || null;
      const densityWas = /Override density: (\d+)/.exec(sh("wm density"))?.[1] || null;
      try {
        // Galaxy Z Flip cover screens: a new one (720 × 748 at 306 dpi, about 376 × 391 dp), and one as small as they get
        for (const [name, size, density] of [["flip-cover", "720x748", 306], ["small-cover", "720x660", 400], ["flip-main", "1080x2640", 425], ["fold-main", "1812x2176", 420]]) {
          sh(`wm size ${size}`); sh(`wm density ${density}`);
          await sleep(2500);
          fits(`${step}, ${name}`, need); scanShot(`scan-${step}-${name}`);
        }
      } finally {
        sh(sizeWas ? `wm size ${sizeWas}` : "wm size reset");
        sh(densityWas ? `wm density ${densityWas}` : "wm density reset");
        await sleep(1500);
      }
      await withSetting("system", "font_scale", "2.0", async () => { await sleep(1500); fits(`${step}, font scale 2.0`, need); scanShot(`scan-${step}-font-2`); }, 1500);
    };
    await everywhere("camera", CAMERA);
    await tapId("scan-done"); await waitId("scan-use", 10_000); await idle();
    await everywhere("check", CHECK);
    // 이 쪽 지우기 asks, then 1 page is left
    await tapId("scan-fix"); await tapId("scan-delete"); await tapId("scan-delete-yes");
    await sleep(600);
    check("scan: a page can be deleted in the check", !byId("scan-count"));
    await tapId("scan-use");
    const rd = await result();
    check("scan: after deleting, the one page left is handed over", rd?.pages?.length === 1, JSON.stringify(rd));

    // ---- the page's own entry (the Library's 카메라로 스캔): the pages land in a new document, one A4 page each ----
    const home = await c.eval(async () => { window.__pdfe.showHome?.(); await new Promise((r) => setTimeout(r, 800)); return { view: window.__pdfe.S.view, btn: !!document.querySelector("#scan-entry-btn"), has: document.documentElement.classList.contains("has-scan") }; });
    check("scan: the Library offers scanning (html.has-scan, #scan-entry-btn)", home.btn && home.has, JSON.stringify(home));
    if (home.btn) {
      sh("logcat -c");
      await c.eval(async () => { await window.__sealworksTest.Scan.testHook({ photos: ["scan-photo.jpg", "scan-photo.jpg"] }); document.querySelector("#scan-entry-btn").click(); return true; });
      await waitLog(/^page 1 taken/, 30_000); await tapId("scan-shutter"); await taken(2); await sleep(800);
      await tapId("scan-done"); await tapId("scan-use");
      const landed = await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length === 2 && !window.__pdfeScan.SCAN.busy, 120_000);
      const doc = await c.eval(() => ({ view: window.__pdfe.S.view, pages: window.__pdfe.S.pages.length, name: window.__pdfe.S.rec?.name || window.__pdfe.S.doc?.name || null }));
      // the pages carry the photo and its OCR text: the find bar finds a word from the sheet
      const found = await c.eval(async () => {
        window.__pdfeFindBar.open();
        const q = document.getElementById("fbar-q"); q.value = "CONTRACT"; q.dispatchEvent(new Event("input", { bubbles: true }));
        for (let i = 0; i < 60 && !/\d+\/\d+/.test(document.getElementById("fbar-count")?.textContent || ""); i++) await new Promise((r) => setTimeout(r, 250));
        const count = document.getElementById("fbar-count")?.textContent.trim() || "";
        window.__pdfeFindBar.close();
        return count;
      });
      await sleep(1500);
      scanShot("scan-landed-in-document");
      check("scan: a word on the scanned sheet is found in the new document (OCR layer)", /^\d+\/\d+$/.test(found), found);
      check("scan: from the page's entry, 2 scanned pages land in a new document", landed, JSON.stringify(doc));
    }

    // ---- a photo whose EXIF says "turned a quarter" (orientation 6): ExifInterface (the screen) and the image crate
    // (Rust) both turn it upright, so its corners are the upright photo's ----
    // the photo's own EXIF (if any) out, an orientation-6 one in; its stored size from the frame header
    const segs = [];
    let rawW = 0, rawH = 0;
    for (let i = 2; i + 4 <= jpeg.length && jpeg[i] === 0xff;) {
      const m = jpeg[i + 1], len = jpeg.readUInt16BE(i + 2);
      if (m >= 0xc0 && m <= 0xc2) { rawH = jpeg.readUInt16BE(i + 5); rawW = jpeg.readUInt16BE(i + 7); }
      if (m === 0xda) { segs.push(jpeg.subarray(i)); break; }
      if (!(m === 0xe1 && jpeg.subarray(i + 4, i + 8).toString("latin1") === "Exif")) segs.push(jpeg.subarray(i, i + 2 + len));
      i += 2 + len;
    }
    const exif6 = Buffer.concat([jpeg.subarray(0, 2), Buffer.from([0xff, 0xe1, 0x00, 0x22, 0x45, 0x78, 0x69, 0x66, 0x00, 0x00,
      0x4d, 0x4d, 0x00, 0x2a, 0x00, 0x00, 0x00, 0x08, 0x00, 0x01, 0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00,
      0x00, 0x00, 0x00, 0x00]), ...segs]);
    const localExif = path.join(OUT, "scan-photo-exif6.jpg");
    fs.writeFileSync(localExif, exif6);
    push("scan-photo-exif6.jpg", localExif);
    sh("logcat -c");
    await start({ photos: ["scan-photo-exif6.jpg"] });
    const exifLog = (await waitLog(/^found |^page failed/, 30_000))[0] || "";
    await tapId("scan-done"); await waitId("scan-use", 10_000); await idle();
    scanShot("scan-exif-turned");
    check("scan: a photo turned by its EXIF opens upright (screen and Rust agree on its shape)", exifLog.startsWith(`found ${rawH}x${rawW} `), `${exifLog}; stored ${rawW}x${rawH}, upright ${rawH}x${rawW}`);
    sh("input keyevent KEYCODE_BACK"); await waitId("scan-shutter", 5000); sh("input keyevent KEYCODE_BACK"); await tapId("scan-discard");
    await result();

    // ---- the app's process dies in the background with the check open: the pages come back with what was set for them ----
    sh("logcat -c");
    const doc1 = await openDoc();
    await start({ photos: ["scan-photo.jpg", "scan-photo.jpg"] });
    await taken(1); await tapId("scan-shutter"); await taken(2); await sleep(800);
    await tapId("scan-done"); await waitId("scan-use", 10_000); await idle();
    await tapId("scan-fix"); await tapId("scan-turn"); await waitLog(/^page .*turns=1/, 60_000); await idle();
    sh("input keyevent KEYCODE_HOME"); await sleep(1500);
    const killed1 = await killApp();
    // back through the recent apps (the launcher's intent clears the scan screen off the task: checked below)
    sh("input keyevent KEYCODE_APP_SWITCH"); await sleep(1200); sh("input keyevent KEYCODE_APP_SWITCH");
    const kept = await waitId("scan-use", 30_000); await idle();
    const restored1 = (await waitLog(/^restored /, 10_000))[0] || "";
    scanShot("scan-restored-after-process-death");
    check("scan: after the process died, both pages are back in the check", killed1 && !!kept && /^restored 2 page/.test(restored1) && !!byId("scan-count"), `killed ${killed1}; ${restored1 || "not restored"}`);
    // the page that asked died with the old process; the pages arrive as pdfe:scanned
    await tapId("scan-use");
    await reattach();
    const landed1 = await landedSince(doc1, 2);
    await sleep(1000);
    scanShot("scan-landed-after-process-death");
    check("scan: ... and 이대로 쓰기 delivers them to the new page as pdfe:scanned (into the document it reopened, or a new one)", landed1,
      `before ${JSON.stringify(doc1)}, now ${JSON.stringify(await openDoc())}`);
    check("scan: ... and no scan files are left once the page has them", await waitFor(() => scanFiles() === "", 10_000), scanFiles());

    // ---- Home, then the app's icon: MainActivity is singleTask, so the scan screen is closed; the same scan opens again,
    // for the same call
    await start({ photos: ["scan-photo.jpg", "scan-photo.jpg"] });
    await taken(1); await tapId("scan-shutter"); await taken(2); await sleep(800);
    sh("input keyevent KEYCODE_HOME"); await sleep(1500);
    sh(`am start -W -a android.intent.action.MAIN -c android.intent.category.LAUNCHER -n ${ACT}`);
    const again = (await waitLog(/^restored /, 10_000))[0] || "";
    check("scan: after Home and the app's icon the scan is back with both pages", /^restored 2 page/.test(again) && !!(await waitId("scan-done", 10_000)), again || "not restored");
    await tapId("scan-done"); await waitId("scan-use", 10_000); await idle(); await tapId("scan-use");
    const ri = await result();
    check("scan: ... and they answer the call that asked", ri?.pages?.length === 2, JSON.stringify(ri));

    // ---- a big batch: 30 colour photos of 12 MP, handed to the page a page at a time; a scan started at once after
    // it is handed over keeps its photo (each flow has a folder of its own) ----
    const big = await c.eval(() => {
      // a sheet of busy colour (high-entropy, like a colour photo at worst) on a darker desk: 4000 × 3000
      const W = 4000, H = 3000, cv = document.createElement("canvas"); cv.width = W; cv.height = H;
      const g = cv.getContext("2d"), img = g.createImageData(W, H), d = img.data;
      let x = 12345;
      const rnd = () => ((x = (x * 1103515245 + 12345) & 0x7fffffff) >> 16) & 255;
      for (let y = 0; y < H; y++) for (let i = 0; i < W; i++) {
        const k = (y * W + i) * 4, paper = i > 500 && i < 3500 && y > 300 && y < 2700, base = paper ? 150 : 30;
        d[k] = base + (rnd() % 100); d[k + 1] = base + (rnd() % 100); d[k + 2] = base + (rnd() % 100); d[k + 3] = 255;
      }
      g.putImageData(img, 0, 0);
      const u = cv.toDataURL("image/jpeg", 0.95);
      return u.slice(u.indexOf(",") + 1);
    });
    const localBig = path.join(OUT, "scan-big.jpg");
    fs.writeFileSync(localBig, Buffer.from(big, "base64"));
    push("scan-big.jpg", localBig);
    console.log(`     big photo: ${fs.statSync(localBig).size} bytes`);
    sh("logcat -c");
    const N = +(process.env.SCAN_BIG_PAGES || 30); // ~80 MB of flattened colour pages: well over the old one-answer heap
    await c.eval(async (n) => {
      await window.__sealworksTest.Scan.testHook({ photos: Array(n).fill("scan-big.jpg") });
      window.__big = null;
      (await window.claude.use("desktop")).scanPages().then(
        (v) => { window.__big = { n: v.length, jpegs: v.every((p) => p.jpeg.startsWith("/9j/")), bytes: Math.round(v.reduce((s, p) => s + p.jpeg.length * 0.75, 0)) }; },
        (e) => { window.__big = { error: `${e.code}: ${e.message}` }; });
      return true;
    }, N);
    for (let i = 1; i <= N; i++) {
      await taken(i);
      if (i < N) await tapId("scan-shutter");
    }
    await sleep(800);
    await tapId("scan-done"); await waitId("scan-title", 10_000);
    // a sheet of noise may leave its corners in doubt: each such page is accepted as it is; the last tap waits for the work
    await waitFor(() => log().filter((l) => /^found /.test(l)).length >= N, 300_000);
    for (let i = 0; i <= N && !(await waitLog(/^done, \d+ pages/, 1500)).length; i++) await tapId("scan-use");
    await waitLog(/^done, \d+ pages/, 120_000);
    // the next scan, at once: the first flow's pages are still being handed over
    await waitLog(/^handing over /, 1500);
    sh("logcat -c");
    await start({ photos: ["scan-photo.jpg"] });
    const nextUp = (await taken(1)).length > 0;
    const nextLog = (await waitLog(/^found |^page failed/, 30_000))[0] || "";
    await tapId("scan-done"); await tapId("scan-use");
    const rNext = await result();
    await c.waitFor(() => window.__big !== null, 180_000);
    const bigR = await c.eval(() => window.__big);
    const oom = sh("logcat -d -b crash,main | grep -E 'OutOfMemoryError' || true").trim();
    check(`scan: ${N} big colour pages reach the page, without running out of memory`, bigR?.n === N && bigR.jpegs && !oom, `${JSON.stringify(bigR)}${oom ? ` ${oom.split("\n")[0]}` : ""}`);
    check("scan: a scan started right after Done keeps its photo (each flow has its own files)", nextUp && /^found /.test(nextLog) && rNext?.pages?.length === 1, `${nextLog}; ${JSON.stringify(rNext)}`);
    check("scan: ... and no scan files are left once both are handed over", await waitFor(() => scanFiles() === "", 10_000), scanFiles());

    // ---- the process dies mid-flow (a page and a photo on disk): the next launch sweeps the files ----
    sh("logcat -c");
    await start({ photos: ["scan-photo.jpg"] });
    await taken(1); await waitLog(/^page \d+x\d+/, 60_000);
    const before = scanFiles();
    c.close();
    sh(`run-as ${PKG} kill -9 ${sh(`pidof ${PKG}`).trim()}`);
    for (let i = 0; i < 40 && sh(`pidof ${PKG} || true`).trim(); i++) await sleep(250);
    sh(`am start -W -n ${ACT}`);
    ({ c } = await attach());
    await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 30_000);
    const swept = await waitFor(() => scanFiles() === "", 8000);
    check("scan: files of a flow cut short by the process dying are swept on the next launch", before.split(/\s+/).length >= 2 && swept, `before: ${before.replace(/\s+/g, " ")}; after: ${scanFiles() || "none"}`);
  } finally {
    // nothing of the flow stays up
    for (let i = 0; i < 3 && uiNodes().some((n) => n.id.startsWith("scan-")); i++) {
      sh("input keyevent KEYCODE_BACK"); await sleep(600);
      const d = byId("scan-discard"); if (d) { sh(`input tap ${d.x} ${d.y}`); await sleep(800); }
    }
    await c.eval(async () => { await window.__sealworksTest.Scan.testHook({}); return true; }).catch(() => {});
  }
  return c;
}
const waitFor = async (fn, ms) => { const end = Date.now() + ms; for (;;) { if (await fn()) return true; if (Date.now() > end) return false; await sleep(300); } };
// sign here mode (#kiosk, html.ks-on: a shop tablet passed to clients one by one) is the page's full screen: the frame
// draws none of its own over it — no top bar (back, title, 완료: the save sheet, a way out without the staff PIN), no
// mode bar or rail (가리기 changed the editor's mode under it), nothing floating (the zoom control sat on 다음), no
// selection bar, sheet or Library bar — on a phone and in a tablet-wide window; the system Back keeps the mode (the
// page's kioskBack), and ending it brings the bars back. The consent example, started as the page's start screen does
// (beginKiosk), with a staff PIN
async function checkKiosk(c) {
  const byId = (ns, id) => ns.find((n) => n.id === id);
  const FRAME = ["frame-topbar", "frame-modebar", "frame-moderail", "frame-floating", "frame-selbar", "frame-sheet", "frame-librarybar", "frame-toasts"];
  const drawn = (ns) => FRAME.filter((id) => byId(ns, id));
  const until = async (pred, ms = 8000) => { const end = Date.now() + ms; let ns = uiNodes(); while (!pred(ns) && Date.now() < end) { await sleep(300); ns = uiNodes(); } return ns; };
  const page = () => c.eval(() => { const K = window.__pdfeKiosk.KIOSK, h = document.documentElement, cs = getComputedStyle(h);
    return { on: K.on, step: K.step, ksOn: h.classList.contains("ks-on"), chrome: h.classList.contains("native-chrome"), view: window.__pdfe.S.view,
      mode: window.__pdfe.S.mode, save: !!document.getElementById("dlg-save")?.open, top: cs.getPropertyValue("--native-top").trim(), bottom: cs.getPropertyValue("--native-bottom").trim() }; });
  await c.eval(async () => { await window.__pdfe.loadExample("consent", "ko"); return true; });
  await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000);
  await c.eval(() => { window.__pdfe.setMode("sign"); window.__pdfe.closeSheet(); return true; });
  const before = drawn(await until((ns) => ["frame-topbar", "frame-modebar", "frame-floating"].every((id) => byId(ns, id))));
  check("kiosk: before sign here mode the frame draws its top bar, mode bar and floating controls",
    ["frame-topbar", "frame-modebar", "frame-floating"].every((id) => before.includes(id)), before.join(","));
  try {
    const began = await c.eval(async () => !!(await window.__pdfeKiosk.begin({ pin: "1357" })));
    await c.waitFor(() => !!document.querySelector("#ks-begin"), 15_000);
    await c.eval(() => { document.querySelector("#ks-begin").click(); return true; });
    await c.waitFor(() => window.__pdfeKiosk.KIOSK.step && window.__pdfeKiosk.KIOSK.step !== "welcome", 15_000);
    const ns = await until((n) => !drawn(n).length);
    const p1 = await page();
    shot("kiosk-01-phone");
    check("kiosk: phone, after begin: no top bar, mode bar, floating control, selection bar or sheet; the page's own chrome class is off",
      began && p1.on && p1.ksOn && !drawn(ns).length && !p1.chrome, JSON.stringify({ began, drawn: drawn(ns), ...p1 }));
    // the page pads its full screen by the system bars alone (the frame's 56dp top bar isn't there)
    const sys = await c.eval(() => { const d = document.createElement("div"); d.style.cssText = "position:fixed;top:0;height:var(--sat,0px)"; document.body.append(d); const h = d.getBoundingClientRect().height; d.remove(); return h; });
    check("kiosk: phone: the page's top inset is the status bar alone", sys > 0 && sys < 56, `--sat ${sys}px, --native-top ${p1.top}`);

    // the system Back: the page's kioskBack keeps the mode (only staff, with the PIN, leave it)
    sh("input keyevent KEYCODE_BACK");
    await sleep(1500);
    const p2 = await page();
    check("kiosk: the system Back keeps sign here mode, the app in front, the frame still away",
      p2.on && p2.ksOn && p2.view === "editor" && p2.mode === "sign" && !p2.save && onTop() && !drawn(uiNodes()).length, JSON.stringify({ ...p2, onTop: onTop() }));

    // a tablet-wide window (as the rail test: about 670dp on the Pixel 7, the page still in its phone layout): no rail either
    let wide = null;
    try {
      sh("wm size 1768x2208");
      await sleep(2500);
      const wn = await until((n) => !drawn(n).length, 4000);
      wide = { drawn: drawn(wn), ...(await page()) };
      shot("kiosk-02-tablet");
    } finally {
      sh("wm size reset");
      await sleep(2500);
    }
    check("kiosk: tablet-wide window: no rail, top bar, floating control or sheet", wide && wide.on && !wide.drawn.length && !wide.chrome, JSON.stringify(wide));
    const back = drawn(await until((n) => !drawn(n).length, 4000));
    check("kiosk: back at phone size, still nothing of the frame", !back.length, back.join(","));
  } finally {
    await c.eval(() => { window.__pdfeKiosk.exit(); return true; });
  }
  const after = await until((ns) => ["frame-topbar", "frame-modebar", "frame-floating"].every((id) => byId(ns, id)));
  const p3 = await page();
  shot("kiosk-03-ended");
  check("kiosk: ending sign here mode brings back the top bar, mode bar and floating controls",
    !p3.on && !p3.ksOn && p3.chrome && ["frame-topbar", "frame-modebar", "frame-floating"].every((id) => byId(after, id)), JSON.stringify({ drawn: drawn(after), ...p3 }));
  return c;
}

async function main() {
  if (process.argv.includes("--build")) {
    execFileSync("npm", ["run", "build:ocr"], { cwd: MOBILE, stdio: "inherit" });
    execFileSync("npm", ["run", "sync"], { cwd: MOBILE, stdio: "inherit" });
    execFileSync("./gradlew", ["assembleDebug", "--console=plain"], { cwd: path.join(MOBILE, "android"), stdio: "inherit", env: { ...process.env, JAVA_HOME: process.env.JAVA_HOME || "/Applications/Android Studio.app/Contents/jbr/Contents/Home" } });
  }
  if (!fs.existsSync(APK)) throw new Error(`build the debug APK first (${APK})`);

  if (startEmulator) {
    console.log(`starting ${AVD} headless on ${SERIAL} …`);
    emu = spawn(EMULATOR, ["-avd", AVD, "-no-window", "-no-audio", "-no-boot-anim", "-read-only", "-no-snapshot-save", "-port", String(PORT)], { stdio: "ignore", detached: true });
    emu.unref();
  }
  execFileSync(ADB, ["-s", SERIAL, "wait-for-device"], { timeout: 180_000 });
  let booted = false;
  for (let i = 0; i < 240 && !booted; i++) { try { booted = sh("getprop sys.boot_completed") === "1"; } catch {} if (!booted) await sleep(1000); }
  if (!check("emulator booted", booted, `${AVD} ${SERIAL} API ${sh("getprop ro.build.version.sdk")}`)) return;
  BASELINE = takeBaseline();
  // animations off on the emulator only: on a real phone they are the owner's settings
  if (startEmulator) sh("settings put global window_animation_scale 0; settings put global transition_animation_scale 0; settings put global animator_duration_scale 0");
  sh("input keyevent KEYCODE_WAKEUP; wm dismiss-keyguard || true");

  // the APK must be the debug build too (an APK with the store id would land on the store app's data)
  const tools = path.join(SDK, "build-tools"), aapt = fs.existsSync(tools) ? fs.readdirSync(tools).sort().reverse().map((v) => path.join(tools, v, "aapt")).find((p) => fs.existsSync(p)) : null;
  const apkPkg = aapt ? /package: name='([^']+)'/.exec(execFileSync(aapt, ["dump", "badging", APK], { encoding: "utf8" }))?.[1] : null;
  if (apkPkg !== PKG) throw new Error(`refusing to install ${APK}: its package is ${apkPkg || "unknown (no aapt)"}, not ${PKG} (rebuild with --build)`);
  try { adb("uninstall", PKG); } catch {}
  adb("install", "-r", "-t", APK);
  const perms = sh(`dumpsys package ${PKG} | grep -E "android.permission" || true`);
  check("installed; no INTERNET or storage permission requested", !/INTERNET|STORAGE|MEDIA_/.test(perms), perms.split("\n").filter(Boolean).map((s) => s.trim()).join(", ") || "none");
  sh(`am start -W -n ${ACT}`);
  let { c } = await attach();

  // reload with the network log on: every request must stay on https://localhost (or data:/blob:)
  const requests = [];
  c.on((m) => { if (m.method === "Network.requestWillBeSent") requests.push(m.params.request.url); });
  // console errors, by phase: a store or seal file that isn't there yet (forms.json, seal/chain.pem) is an answer,
  // not an error; a real failure is logged as text (logcat shows "[object Object]" for an object)
  const consoleErrors = [];
  let phase = "boot";
  const argText = (a) => (a.type === "string" ? a.value : a.description || (a.preview ? `{${a.preview.properties.map((p) => `${p.name}=${p.value}`).join(", ")}}` : a.type));
  const watchConsole = (cdp) => cdp.on((m) => {
    if (m.method !== "Runtime.consoleAPICalled" || m.params.type !== "error") return;
    const text = m.params.args.map(argText).join(" ");
    // Capacitor's SystemBars injects its --safe-area-inset-* variables on every window-insets pass, document or not;
    // a pass that lands while the page is still parsing (no <html> yet) logs this and changes nothing, and Capacitor
    // injects again when the page commits. With the native frame, Compose's first composition delays the first pass
    // into that window at cold start. The inset checks below cover the values that end up in the page.
    if (/^Error injecting safe area CSS: TypeError/.test(text)) return;
    consoleErrors.push({ phase, text: m.params.args.map(argText).join(" "), objects: m.params.args.some((a) => a.type === "object" && a.subtype !== "error") });
  });
  watchConsole(c);
  const errorsIn = (p) => consoleErrors.filter((e) => e.phase === p);
  await c.send("Network.enable");
  await c.send("Page.enable");
  await c.send("Page.reload", { ignoreCache: true });
  await sleep(500);
  const up = await c.waitFor(() => window.__pdfe && window.__pdfe.S.fs && window.__pdfe.Store.disk, 60_000);
  check("page boots: __pdfe present, disk storage enabled", up);
  await sleep(1500);
  // --kiosk-only: sign here mode's frame checks alone (checkKiosk), on a booted page
  if (process.argv.includes("--kiosk-only")) {
    const on = await c.eval(() => document.documentElement.classList.contains("native-shell"));
    if (check("native frame on (for --kiosk-only)", on)) c = await checkKiosk(c);
    c.close();
    return;
  }
  shot("01-home");
  check("boot: no console errors (no seal identity or forms.json yet is not an error)", !errorsIn("boot").length, errorsIn("boot"));
  phase = "run";

  const env = await c.eval(async () => {
    const d = await window.claude.use("desktop");
    const csp = document.querySelector('meta[http-equiv="Content-Security-Policy"]')?.content || "";
    let remote = "not tried";
    try { await fetch("https://example.com/"); remote = "fetched!"; } catch (e) { remote = "blocked"; }
    return { platform: d.platform, mobile: d.mobile, sandboxed: d.sandboxed, standalone: d.standalone, version: d.version, csp, remote, seal: !!d.seal, onBack: typeof d.onBack, links: d.links, ua: navigator.userAgent };
  });
  check(`desktop shim: android, mobile, sandboxed, standalone, version ${APP_VERSION}, seal, onBack`, env.platform === "android" && env.mobile && env.sandboxed && env.standalone && env.version === APP_VERSION && env.seal && env.onBack === "function", JSON.stringify({ ...env, csp: undefined, ua: undefined }));
  check("CSP meta present and remote fetch blocked", /default-src 'self'/.test(env.csp) && /connect-src 'self' data: blob:/.test(env.csp) && env.remote === "blocked", env.remote);
  const offsite = requests.filter((u) => !/^(https:\/\/localhost\/|data:|blob:)/.test(u));
  check("offline: every request stayed on https://localhost", requests.length > 5 && offsite.length === 0, `${requests.length} requests${offsite.length ? `; offsite: ${offsite.join(", ")}` : ""}`);
  console.log(`     WebView: ${/Chrome\/[\d.]+/.exec(env.ua)?.[0]}`);
  if (SCAN_ONLY) { c = await checkScan(c); c.close(); return; }

  // ---- desktop.ocrPage: PaddleOCR through SealworksOcrPlugin (libsw_ocr_jni.so, models copied out of the APK) ----
  phase = "ocr";
  const ocr = await c.eval(async () => {
    const d = await window.claude.use("desktop");
    if (typeof d.ocrPage !== "function") return { missing: true };
    const cv = document.createElement("canvas"); cv.width = 1200; cv.height = 200;
    const g = cv.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, cv.width, cv.height);
    g.fillStyle = "#000"; g.font = "40px sans-serif"; g.textBaseline = "middle"; g.fillText("휴대폰 010-1234-5678", 60, 100);
    const png = new Uint8Array(await (await new Promise((r) => cv.toBlob(r, "image/png"))).arrayBuffer());
    const t0 = performance.now();
    try {
      const v = await d.ocrPage(png, []);
      const ms = Math.round(performance.now() - t0), t1 = performance.now();
      await d.ocrPage(png, []);
      let bad = null; try { await d.ocrPage(new Uint8Array([1, 2, 3]), []); } catch (e) { bad = e.code; }
      return { text: v.text, engine: v.engine, boxes: v.boxes.length, chars: [...v.text].length, ms, again: Math.round(performance.now() - t1), bad };
    } catch (e) { return { error: `${e.code}: ${e.message}` }; }
  });
  check("desktop.ocrPage reads a drawn phone number (PaddleOCR on the device)", !ocr.missing && !ocr.error && ocr.engine === "paddle" && ocr.text.includes("010-1234-5678") && ocr.boxes === ocr.chars, ocr.error || (ocr.missing ? "no ocrPage" : `${ocr.ms} ms first (models copied, engine made), ${ocr.again} ms again: ${JSON.stringify(ocr.text)}`));
  check("desktop.ocrPage: a non-image is rejected as failed", ocr.bad === "failed", String(ocr.bad));
  check("a real bridge failure (the non-image) is still logged as an error, as text", errorsIn("ocr").some((e) => /SealworksOcr\.\w+.*\bfailed\b/.test(e.text)) && !errorsIn("ocr").some((e) => e.objects), errorsIn("ocr"));
  // a real scan through PaddleOCR on the device: a two-page PDF of pictures, searched with find's OCR path
  phase = "open";
  const scan = await c.eval(REAL_SCAN);
  check("a scanned PDF: both numbers found on both pages, covered (find's OCR path, PaddleOCR)", REAL_SCAN_OK(scan), JSON.stringify(scan));
  check("opening a document: no console errors (no forms.json yet is not an error)", !errorsIn("open").length, errorsIn("open"));
  phase = "run";
  console.log(`     scan: ${scan.firstMs} ms first page, ${scan.secondMs} ms next page (render included); cover min ${scan.coverMin.toFixed(3)}`);
  if (!startEmulator) check("a scanned page reads in at most 1.5 s on the phone, render included", scan.secondMs <= 1500, `${scan.secondMs} ms`);

  // a copied model file that went bad (same size, other bytes): after a restart the plugin copies the models again
  // once and reads, instead of answering "models" until the app's data is cleared
  c.close();
  sh(`am force-stop ${PKG}`);
  sh(`run-as ${PKG} sh -c "printf X | dd of=no_backup/ocr-models/rec.yml bs=1 seek=100 conv=notrunc 2>/dev/null"`);
  sh(`am start -W -n ${ACT}`);
  ({ c } = await attach());
  watchConsole(c);
  await c.waitFor(() => window.__pdfe && window.__pdfe.S.fs && window.__pdfe.Store.disk, 60_000);
  const healed = await c.eval(async () => {
    const d = await window.claude.use("desktop");
    const cv = document.createElement("canvas"); cv.width = 1200; cv.height = 200;
    const g = cv.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, cv.width, cv.height);
    g.fillStyle = "#000"; g.font = "40px sans-serif"; g.textBaseline = "middle"; g.fillText("휴대폰 010-1234-5678", 60, 100);
    const u = cv.toDataURL("image/png"), b = atob(u.slice(u.indexOf(",") + 1)), png = new Uint8Array(b.length);
    for (let i = 0; i < b.length; i++) png[i] = b.charCodeAt(i);
    try { return { text: (await d.ocrPage(png, [])).text }; } catch (e) { return { error: `${e.code}: ${e.message}` }; }
  });
  check("a model file that went bad is copied again and the read works", !healed.error && healed.text.includes("010-1234-5678"), JSON.stringify(healed));

  // ---- the fs API and its path rules ----
  phase = "fs";
  const fsr = await c.eval(async () => {
    const d = await window.claude.use("desktop");
    const err = async (p) => { try { await p; return "resolved"; } catch (e) { return String(e.message).split(":")[0]; } };
    const S = "~/Library/Application Support/PDF Editor";
    await d.fs.mkdir(S + "/t/x", { recursive: true });
    const big = new Uint8Array(7 * 1024 * 1024 + 5); for (let i = 0; i < big.length; i++) big[i] = (i * 31) & 255;
    await d.fs.writeFile(S + "/t/x/big.bin", big);
    const back = await d.fs.readFile(S + "/t/x/big.bin");
    let same = back.length === big.length; for (let i = 0; same && i < big.length; i += 4093) same = back[i] === big[i];
    await d.fs.writeFile(S + "/t/a.json", JSON.stringify({ k: "값" }), "utf8");
    const txt = await d.fs.readFile(S + "/t/a.json", "utf8");
    const b64 = await d.fs.readFile(S + "/t/a.json", "base64");
    await d.fs.rename(S + "/t/a.json", S + "/t/b.json");
    await d.fs.copyFile(S + "/t/b.json", S + "/t/c.json");
    const list = (await d.fs.readdir(S + "/t")).map((e) => `${e.name}${e.isDirectory ? "/" : ""}`).join(",");
    const st = await d.fs.stat(S + "/t/x/big.bin");
    const r = {
      big: same, txt, b64: atob(b64).length, list, size: st.size, mtime: st.mtimeMs > 0, isFile: st.isFile,
      missing: await err(d.fs.readFile(S + "/t/nope.json")), statMissing: await err(d.fs.stat(S + "/nope")),
      exists: [await d.fs.exists(S + "/t/b.json"), await d.fs.exists(S + "/t/zz"), await d.fs.exists("~/Documents")],
      outside: await err(d.fs.readFile("~/Documents/x.pdf")), outsideWrite: await err(d.fs.writeFile("~/Downloads/x.pdf", "x")),
      root: await err(d.fs.readdir("/")), sealDir: await err(d.fs.readdir(S + "/seal")), traversal: await err(d.fs.readFile(S + "/../x")),
      unknownDoc: await err(d.fs.stat("/android/zzzzzzzzzz/a.pdf")), noParent: await err(d.fs.writeFile(S + "/nodir/x.json", "{}")),
    };
    await d.fs.rm(S + "/t", { force: true });
    r.removed = !(await d.fs.exists(S + "/t"));
    return r;
  });
  check("fs: 7 MB write/read round trip (chunked), utf8/base64, rename, copy, readdir, stat", fsr.big && fsr.txt === '{"k":"값"}' && fsr.b64 > 0 && fsr.list === "b.json,c.json,x/" && fsr.size === 7 * 1024 * 1024 + 5 && fsr.isFile && fsr.mtime && fsr.removed, JSON.stringify({ list: fsr.list, size: fsr.size }));
  check("fs: ENOENT for missing store files; exists() false outside", fsr.missing === "ENOENT" && fsr.statMissing === "ENOENT" && fsr.noParent === "ENOENT" && fsr.exists.join() === "true,false,false");
  check("fs: EPERM outside the store, for the seal folder and unknown documents; EINVAL for ..", fsr.outside === "EPERM" && fsr.outsideWrite === "EPERM" && fsr.root === "EPERM" && fsr.sealDir === "EPERM" && fsr.unknownDoc === "EPERM" && fsr.traversal === "EINVAL", JSON.stringify(fsr));
  check("fs: refused calls are logged as text naming the call and the code, not [object Object]", errorsIn("fs").some((e) => /^SealworksFiles\.\w+.*EPERM: /.test(e.text)) && !errorsIn("fs").some((e) => e.objects), errorsIn("fs").slice(0, 4));
  phase = "run";

  // ---- licenses: About › Third-party licenses opens the texts bundled in the APK ----
  const lic = await c.eval(async () => {
    window.__pdfe.openAbout();
    const link = () => document.querySelectorAll("#about-body .about-links a")[4]; // privacy, support, repo, license, notices
    for (let i = 0; i < 50 && link()?.getAttribute("href") !== "#"; i++) await new Promise((r) => setTimeout(r, 100));
    if (link()?.getAttribute("href") !== "#") return { inApp: false };
    link().click();
    const pre = document.querySelector("#lic-text");
    for (let i = 0; i < 50 && !/Third-party notices/.test(pre.textContent); i++) await new Promise((r) => setTimeout(r, 100));
    const ids = [...document.querySelectorAll("#lic-select option")].map((o) => o.value);
    const sel = document.querySelector("#lic-select"); sel.value = "apache-cordova-android"; sel.dispatchEvent(new Event("change"));
    for (let i = 0; i < 50 && !/Apache Cordova/.test(pre.textContent); i++) await new Promise((r) => setTimeout(r, 100));
    const cordova = /The Apache Software Foundation/.test(pre.textContent) && /Apache License\s+Version 2\.0/.test(pre.textContent);
    document.querySelectorAll("dialog[open]").forEach((d) => d.close());
    return { inApp: true, ids, cordova };
  });
  check("licenses: bundled in the APK, open in-app (Sealworks + Android components, Cordova NOTICE)", lic.inApp && lic.cordova && ["sealworks-license", "third-party-notices", "capacitor-android", "androidx", "noble-curves"].every((id) => lic.ids.includes(id)) && !lic.ids.includes("electron"), `${lic.ids?.length} documents`);

  // ---- test hook (debug build): panels answer themselves ----
  const hook = await c.eval(async () => (await window.__sealworksTest.Files.testHook({ enable: true })));
  check("debug test hook on", !!hook?.dir, hook?.dir);

  // ---- example document, place a signature, save ----
  await c.eval(() => window.__pdfe.loadSample());
  check("example document loads", await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0 && window.__pdfe.S.overlays.length >= 2, 30_000));
  const placed = await c.eval(() => {
    const { S, placeAsset } = window.__pdfe;
    const before = S.overlays.length;
    const a = [...S.assets.values()].find((x) => x.sample && /sig|서명/i.test(`${x.kind} ${x.name}`)) || [...S.assets.values()].find((x) => x.sample) || [...S.assets.values()][0];
    placeAsset(a.id, 0);
    return { before, after: S.overlays.length, asset: `${a.kind}:${a.name}`, input: S.doc.bytes.length, pages: S.pages.length };
  });
  check("placed a signature", placed.after === placed.before + 1, `${placed.asset}, ${placed.before} -> ${placed.after}`);
  await sleep(800);
  shot("02-editor-signed");

  // ---- 완료 opens the save dialog itself (re-pointed: it opened a menu, which this check measured); a menu (an item's
  // touch-and-hold menu, near the navigation bar) stays clear of the status bar and the navigation bar (the WebView is
  // edge to edge); the ⋮ menu is gone from the editor ----
  await c.eval(() => { document.querySelector("#btn-done").click(); return true; });
  await sleep(500);
  const done = await c.eval(() => { const d = document.getElementById("dlg-save"), r = { save: d.open, menu: !!document.querySelector(".menu") }; d.close(); return r; });
  check("완료 opens the save dialog, no menu", done && done.save && !done.menu, JSON.stringify(done));
  await c.eval(() => { const { S, openItemMenu } = window.__pdfe; openItemMenu(S.overlays.at(-1), { x: innerWidth / 2, y: innerHeight - 4 }); return true; });
  await sleep(400);
  const menu = await c.eval(() => {
    const inset = (k) => { const d = document.createElement("div"); d.style.cssText = `position:fixed;${k}:0;width:1px;height:env(safe-area-inset-${k},0px)`; document.body.append(d); const h = d.getBoundingClientRect().height; d.remove(); return h; };
    const m = document.querySelector(".menu") || document.querySelector("dialog#dlg-save[open]"); if (!m) return null;
    const firstEl = m.matches(".menu") ? m.querySelector('[role^="menuitem"]') : m.querySelector("h1, h2, h3, button, input, [tabindex]") || m;
    const r = m.getBoundingClientRect(), first = firstEl.getBoundingClientRect();
    return { kind: m.matches(".menu") ? "menu" : "dialog", top: r.top, bottom: r.bottom, firstTop: first.top, H: innerHeight, sat: inset("top"), sab: inset("bottom"), scrolls: m.scrollHeight > m.clientHeight };
  });
  shot("02b-item-menu");
  await c.eval(() => { document.querySelector(".menu")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); return true; });
  check("a menu near the bottom: inside the safe area (below the status bar, above the navigation bar)", menu && menu.top >= menu.sat - 0.5 && menu.firstTop >= menu.sat && menu.bottom <= menu.H - menu.sab + 0.5, JSON.stringify(menu));
  // the native frame (debug builds, NATIVE_FRAME): Compose draws the mode bar; without it the page's own bar is checked
  const frameOn = await c.eval(() => document.documentElement.classList.contains("native-shell"));
  check(`native frame ${EXPECT_FRAME ? "on (debug build)" : "off (--no-frame: built with -PsealworksFrame=false)"}`, frameOn === EXPECT_FRAME, `frame ${frameOn ? "on" : "off"}`);
  if (frameOn) await checkFrame(c, () => phase, (p) => { phase = p; }, errorsIn);
  if (frameOn) c = await checkLargeFonts(c);
  if (frameOn) c = await checkTurns(c);
  // a phone at a fractional device pixel ratio has a fractional viewport (Flip4: 1005.71 px), which innerHeight truncates
  const modes = frameOn ? null : await c.eval(() => { const b = document.getElementById("mode-bar"), r = b.getBoundingClientRect(); return { shown: getComputedStyle(b).display !== "none", ids: [...b.querySelectorAll("[data-mode-btn]")].map((x) => x.dataset.modeBtn), h: Math.round(r.height), bottom: r.bottom, H: visualViewport ? visualViewport.height : innerHeight, more: !!document.querySelector("#btn-more")?.offsetParent }; });
  if (!frameOn) check("editor: the mode bar replaces the ⋮ menu (four modes, reachable, no ⋮)", modes.shown && modes.ids.join() === "sign,cover,pages,check" && modes.h >= 44 && modes.bottom <= modes.H + 0.5 && !modes.more, JSON.stringify(modes));
  const saved = await c.eval(async () => {
    window.__pdfeLastExport = null;
    await window.__pdfe.performSave("android_signed.pdf", "~/Downloads", false);
    const d = await window.claude.use("desktop");
    const docs = (await window.__sealworksTest.Files.testHook({ enable: true })).docs;
    const doc = docs.find((x) => x.name === "android_signed.pdf");
    const p = doc ? `/android/${doc.id}/${doc.name}` : null;
    const bytes = p ? await d.fs.readFile(p) : null;
    const st = p ? await d.fs.stat(p) : null;
    return { path: p, uri: doc?.uri, size: bytes?.length || 0, last: window.__pdfeLastExport?.length || 0, stat: st, prefsSave: window.__pdfe.S.prefs.lastDir.save, export: window.__pdfe.S.rec?.export?.path || null };
  });
  check("save: ~/Downloads is EPERM -> the save panel (test hook) -> written through the ContentResolver", saved.path && saved.size > placed.input && saved.size === saved.last && saved.stat?.size === saved.size, JSON.stringify(saved));
  const pulled = adbBuf("exec-out", "run-as", PKG, "cat", "files/test-docs/android_signed.pdf");
  fs.writeFileSync(path.join(OUT, "android_signed.pdf"), pulled);
  const pdoc = await PDFDocument.load(pulled);
  check("saved PDF on the device parses (pdf-lib on the host), page count matches", pulled.length === saved.size && pdoc.getPageCount() === placed.pages, `${pulled.length} bytes, ${pdoc.getPageCount()} pages`);

  // ---- seal ----
  const sealr = await c.eval(async (signedPath) => {
    const d = await window.claude.use("desktop");
    const err = async (p) => { try { await p; return "resolved"; } catch (e) { return String(e.message); } };
    const r = {};
    await d.seal.removeIdentity();
    r.before = await d.seal.identity();
    let t = Date.now();
    r.created = await d.seal.createIdentity({ name: "홍길동", org: "Android Test", email: "android@example.com" });
    r.createMs = Date.now() - t;
    r.again = await err(d.seal.createIdentity({ name: "someone else" }));
    const pdf = await d.fs.readFile(signedPath);
    t = Date.now();
    const out = await d.seal.sign(pdf, { reason: "android", location: "Seoul", lang: "ko" });
    r.signMs = Date.now() - t;
    r.isBytes = out instanceof Uint8Array && out.length > pdf.length;
    const dest = await d.dialog.save({ start: signedPath.replace(/\/[^/]+$/, ""), name: "android_sealed" });
    r.dest = dest;
    await d.fs.writeFile(dest, out);
    t = Date.now();
    r.v = await d.seal.verify(await d.fs.readFile(dest));
    r.verifyMs = Date.now() - t;
    const bad = new Uint8Array(out); bad[64] ^= 1;
    r.tampered = (await d.seal.verify(bad)).status;
    r.unsigned = (await d.seal.verify(pdf)).status;
    r.garbage = (await d.seal.verify(new Uint8Array([37, 80, 68, 70, 1, 2, 3]))).status;
    await d.setLanguage("ko");
    r.ko = await err(d.seal.sign(new Uint8Array([1, 2, 3])));
    await d.setLanguage("en");
    r.en = await err(d.seal.sign(new Uint8Array([1, 2, 3])));
    r.badLang = await err(d.setLanguage("fr"));
    const bk = await d.seal.exportIdentity({ password: "백업-pw-123", defaultName: "sealer.p12" });
    r.backup = bk;
    const p12 = await d.fs.readFile(bk.path);
    r.p12 = p12.length;
    await d.seal.removeIdentity();
    r.removed = await d.seal.identity();
    r.wrongPw = await err(d.seal.importIdentity(p12, { password: "nope" }));
    r.imported = await d.seal.importIdentity(p12, { password: "백업-pw-123" });
    r.mineAfterImport = (await d.seal.verify(out)).signatures[0]?.mine;
    return r;
  }, saved.path);
  const s0 = sealr.v?.signatures?.[0] || {};
  check("seal: identity created (Keystore-protected key: protected os)", sealr.before === null && sealr.created?.name === "홍길동" && sealr.created?.protected === "os" && /^EEXIST: /.test(sealr.again), `${sealr.created?.fingerprint} in ${sealr.createMs} ms`);
  check("seal: sign + verify on device -> intact, mine, DocMDP P=1", sealr.isBytes && sealr.v?.status === "intact" && s0.mine && s0.certify && s0.docMdp === 1 && s0.name === "홍길동", `sign ${sealr.signMs} ms, verify ${sealr.verifyMs} ms`);
  check("seal: tampered -> invalid, unsigned -> none, garbage -> none", sealr.tampered === "invalid" && sealr.unsigned === "none" && sealr.garbage === "none");
  check("seal: errors follow setLanguage (ko/en), unknown language EINVAL", sealr.ko === "EINVAL: 읽을 수 있는 PDF가 아닙니다" && sealr.en === "EINVAL: not a readable PDF" && /^EINVAL/.test(sealr.badLang), `${sealr.ko} | ${sealr.en}`);
  check("seal: .p12 backup through the save panel, wrong password EPASSWORD, import -> same fingerprint", sealr.backup?.path?.endsWith("/sealer.p12") && sealr.p12 > 1000 && sealr.removed === null && /^EPASSWORD/.test(sealr.wrongPw) && sealr.imported?.fingerprint === sealr.created?.fingerprint && sealr.mineAfterImport === true, JSON.stringify(sealr.backup));
  const sealedHost = adbBuf("exec-out", "run-as", PKG, "cat", "files/test-docs/android_sealed.pdf");
  fs.writeFileSync(path.join(OUT, "android_sealed.pdf"), sealedHost);
  if (deskSig) {
    const dv = await deskSig.verifyPdf(sealedHost);
    check("sealed on the device -> desktop (Node crypto) verifies intact", dv.status === "intact" && dv.signatures[0]?.certify && dv.signatures[0]?.name === "홍길동", dv.status);
  }
  const keyFiles = sh(`run-as ${PKG} ls no_backup no_backup/seal`).split(/\s+/).join(" ");
  const keyHead = adbBuf("exec-out", "run-as", PKG, "cat", "no_backup/seal/key.bin").subarray(0, 8).toString("latin1");
  check("seal: key files in no_backup/ (never backed up), key.bin written by the Keystore code", /key\.bin/.test(keyFiles) && !/key\.secret/.test(keyFiles) && keyHead === "PDFEK1O\n", keyFiles);
  const guard = await c.eval(async () => {
    const get = async (u) => { const r = await fetch(u); return `${r.status} ${(await r.text()).split(":")[0]}`; };
    const err = async (p) => { try { await p; return "resolved"; } catch (e) { return String(e.message).split(":")[0]; } };
    const P = window.__sealworksTest.SealFiles;
    return {
      exportNoTicket: await get("/_sealworks/export?fp=00"),
      signGarbage: await get("/_sealworks/sign?alg=sha256&d=AAAAAAAAAAAAAAAAAAAAAAAA&fp=00"),
      post: (await fetch("/_sealworks/sign", { method: "POST", body: "x" }).then((r) => r.status, () => "blocked")),
      writeKey: await err(P.writeFile({ path: "seal/key.bin", data: "AAAA" })),
    };
  });
  check("seal: the page can't take the key: export needs the save panel's ticket (403), only CMS attributes are signed (400), no key file writes", guard.exportNoTicket === "403 EPERM" && guard.signGarbage === "400 EINVAL" && guard.writeKey === "EPERM", JSON.stringify(guard));

  // ---- the page's own flow: save dialog with "Seal and save", then Verify seal ----
  const flow = await c.eval(async () => {
    const d = await window.claude.use("desktop");
    const { SEAL } = window.__pdfe;
    await window.__pdfe.openSaveDialog();
    await new Promise((r) => setTimeout(r, 300));
    const set = (sel, v) => { const el = document.querySelector(sel); if (!el) return false; el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); return true; };
    set("#save-name", "e2e_sealed");
    const box = document.querySelector("#save-seal");
    if (box && !box.checked) box.click();
    await new Promise((r) => setTimeout(r, 300));
    set("#save-seal-name", "E2E Sealer");
    document.querySelector("#save-ok")?.click();
    for (let i = 0; i < 100; i++) {
      const docs = (await window.__sealworksTest.Files.testHook({ enable: true })).docs;
      const doc = docs.find((x) => x.name === "e2e_sealed.pdf");
      if (doc) {
        const p = `/android/${doc.id}/${doc.name}`;
        const st = await d.fs.stat(p).catch(() => null);
        if (st?.size > 0) {
          await new Promise((r) => setTimeout(r, 500));
          const bytes = await d.fs.readFile(p);
          await window.__pdfe.openVerify?.();
          await window.__pdfe.verifyBytes(bytes, "e2e_sealed.pdf");
          const ui = document.querySelector("#v-result .v-status");
          return { path: p, status: (await d.seal.verify(bytes)).status, ui: ui ? { cls: ui.className, text: ui.innerText.split("\n")[0] } : null, id: SEAL.id?.name };
        }
      }
      await new Promise((r) => setTimeout(r, 200));
    }
    return { error: "the sealed file never appeared", dialogs: [...document.querySelectorAll("dialog[open]")].map((x) => x.id) };
  });
  check("page flow: Seal and save -> sealed file through the save panel; Verify seal shows intact", flow.status === "intact" && /\bok\b/.test(flow.ui?.cls || ""), JSON.stringify(flow));
  await sleep(600);
  shot("03-verify-intact");

  // ---- back button (shim fallback: close the top dialog, then leave the editor, then background) ----
  const openDialogs = () => c.eval(() => [...document.querySelectorAll("dialog[open]")].map((x) => x.id));
  const before = await openDialogs();
  sh("input keyevent KEYCODE_BACK");
  await sleep(700);
  const afterBack = await openDialogs();
  check("back: closes the open dialog", before.length > 0 && afterBack.length === before.length - 1, `${before.join(",")} -> ${afterBack.join(",") || "none"}`);
  for (let i = 0; i < 4 && (await openDialogs()).length; i++) { sh("input keyevent KEYCODE_BACK"); await sleep(500); }
  // an undo toast for this document (a page removed) must not follow it to the library
  const undoToast = await c.eval(async () => {
    const { S, deletePage } = window.__pdfe;
    if (S.pages.length < 2) return null;
    await deletePage(S.pages.length - 1);
    return [...document.querySelectorAll(".toast")].filter((x) => x.querySelector("button")).pop()?.querySelector("span")?.textContent || null;
  });
  sh("input keyevent KEYCODE_BACK");
  check("back: leaves the editor for the library", await c.waitFor(() => window.__pdfe.S.view === "home", 5000));
  await sleep(400);
  shot("03b-library-after-back");
  const toastsLeft = await c.eval(() => [...document.querySelectorAll(".toast span")].map((s) => s.textContent));
  check("back: the document's undo toast is gone from the library", !!undoToast && !toastsLeft.includes(undoToast), { undoToast, toastsLeft });
  const viaHook = await c.eval(async () => {
    const d = await window.claude.use("desktop");
    window.__backSeen = 0;
    const off = d.onBack(() => { window.__backSeen++; return true; });
    window.__offBack = off;
    return true;
  });
  sh("input keyevent KEYCODE_BACK");
  await sleep(600);
  check("back: desktop.onBack callback gets it first (and keeps the app open)", viaHook && (await c.eval(() => window.__backSeen)) === 1 && sh("dumpsys activity activities | grep -E 'topResumedActivity|mResumedActivity' | head -1").includes(PKG));
  await c.eval(() => { window.__offBack(); return true; });
  sh("input keyevent KEYCODE_BACK");
  await sleep(1200);
  const top = sh("dumpsys activity activities | grep -E 'topResumedActivity|mResumedActivity' | head -1");
  check("back at the library root: the app goes to the background", !top.includes(PKG), top.trim());
  sh(`am start -W -n ${ACT}`);
  await sleep(800);

  // ---- PDFs sent to the app while it runs (VIEW and SEND through content:// URIs) ----
  const fixture = path.join(DESKTOP, "test", "fixtures", "pyhanko-certified-plus-approval.pdf");
  const pushDoc = (name) => {
    adb("push", fixture, `/data/local/tmp/${name}`);
    sh(`cat /data/local/tmp/${name} | run-as ${PKG} sh -c 'mkdir -p files/test-docs && cat > files/test-docs/${name}'`);
    return `content://${PKG}.fileprovider/test/${name}`;
  };
  await c.eval(() => { window.__opened = []; return true; });
  const viewUri = pushDoc("view-test.pdf");
  sh(`am start -W -a android.intent.action.VIEW -d ${viewUri} -t application/pdf -n ${ACT}`);
  const viewOk = await c.waitFor(() => window.__pdfe.S.view === "editor" && /^\/android\/[a-z0-9]+\/view-test\.pdf$/.test(window.__pdfe.S.rec?.source?.path || "") && window.__pdfe.S.pages.length > 0, 20_000);
  check("VIEW intent while running -> onOpenFile -> opened in the editor", viewOk, await c.eval(() => window.__pdfe.S.rec?.source?.path || window.__pdfe.S.view));
  await sleep(800);
  shot("04-opened-by-view-intent");
  const sendUri = pushDoc("send-test.pdf");
  sh(`am start -W -a android.intent.action.SEND -t application/pdf --eu android.intent.extra.STREAM ${sendUri} -n ${ACT}`);
  check("SEND intent -> opened", await c.waitFor(() => /\/send-test\.pdf$/.test(window.__pdfe.S.rec?.source?.path || "") && window.__pdfe.S.pages.length > 0, 20_000));

  // ---- the default PDF app (desktop.defaultApp, kind "android"): the check, the sample through the system, the proof ----
  // Never taps 항상/Always (or anything in a chooser): a chooser, another viewer or a settings page is left with the
  // back key, so the device's default PDF app is what it was before the run.
  phase = "default-app";
  const SAMPLE_PAGE = "~/Library/Application Support/PDF Editor/_default-app-check.pdf";
  const SAMPLE_URI = `content://${PKG}.fileprovider/store/_default-app-check.pdf`;
  const topActivity = () => sh("dumpsys activity activities | grep -E 'topResumedActivity|mResumedActivity' | head -1").trim();
  const backToApp = async () => {
    for (let i = 0; i < 4 && !topActivity().includes(`${PKG}/`); i++) { sh("input keyevent KEYCODE_BACK"); await sleep(900); }
    if (!topActivity().includes(`${PKG}/`)) { sh(`am start -W -n ${ACT}`); await sleep(800); }
    return topActivity().includes(`${PKG}/`);
  };
  const sysResolved = sh(`cmd package resolve-activity --brief -a android.intent.action.VIEW -t application/pdf -d ${SAMPLE_URI}`).split("\n").pop().trim();
  const sysPkg = sysResolved.split("/")[0];
  const daInfo = await c.eval(async () => {
    const x = (await window.claude.use("desktop")).defaultApp;
    if (!x) return { missing: true };
    const r = await Promise.race([Promise.resolve().then(() => x.check()), new Promise((res) => setTimeout(() => res("timeout"), 3000))]).catch((e) => `rejected ${e.message}`);
    return { kind: x.kind, fns: ["check", "openSettings", "trySample", "onProof"].filter((k) => typeof x[k] === "function").join(), r };
  });
  const daR = daInfo.r || {};
  const daExpected = sysPkg === PKG ? daR.state === "yes" && !daR.other
    : sysPkg === "android" || /ResolverActivity$/.test(sysResolved) ? daR.state === "no" && !daR.other
    : daR.state === "no" && daR.other?.pkg === sysPkg && !!daR.other?.name;
  check("defaultApp: kind android, check() answers yes|no|unknown", daInfo.kind === "android" && daInfo.fns === "check,openSettings,trySample,onProof" && ["yes", "no", "unknown"].includes(daR.state), JSON.stringify(daInfo));
  check("defaultApp: check() agrees with the system's own resolution of a content:// PDF", daExpected, `system: ${sysResolved}; check: ${JSON.stringify(daR)}`);
  // the sample coming back to Sealworks (what the system does after the person picks Sealworks in the chooser)
  const proofBefore = await c.eval(async (p) => {
    const d = await window.claude.use("desktop"), { S } = window.__pdfe;
    window.__proofs = 0;
    d.defaultApp.onProof(() => { window.__proofs++; });
    await d.fs.writeFile(p, new TextEncoder().encode("%PDF-1.4\n% sealworks default app sample\n%%EOF\n"));
    return { docs: S.docs.length, src: S.rec?.source?.path || null, pages: S.pages.length, sample: await d.fs.exists(p) };
  }, SAMPLE_PAGE);
  sh(`am start -W -a android.intent.action.VIEW -t application/pdf -d ${SAMPLE_URI} -n ${ACT}`);
  const proofFired = await c.waitFor(() => window.__proofs > 0, 10_000);
  await sleep(1500); // an adopted document would arrive (openFile) within this
  const proofAfter = await c.eval(async (p) => {
    const d = await window.claude.use("desktop"), { S } = window.__pdfe;
    for (let i = 0; i < 20 && (await d.fs.exists(p)); i++) await new Promise((r) => setTimeout(r, 150));
    return { proofs: window.__proofs, docs: S.docs.length, src: S.rec?.source?.path || null, view: S.view, pages: S.pages.length, sample: await d.fs.exists(p), guide: !!document.querySelector("#dlg-default-app")?.open };
  }, SAMPLE_PAGE);
  shot("04b-default-app-proof");
  check("defaultApp: the sample coming back (VIEW on its store URI) -> onProof fires, the library count doesn't change, the editor's document stays",
    proofBefore.sample && proofFired && proofAfter.proofs === 1 && proofAfter.docs === proofBefore.docs && proofAfter.src === proofBefore.src && proofAfter.view === "editor" && proofAfter.pages === proofBefore.pages,
    JSON.stringify({ proofBefore, proofAfter }));
  check("defaultApp: on the proof the page deletes the sample and shows the guide", !proofAfter.sample && proofAfter.guide, JSON.stringify(proofAfter));
  await c.eval(() => { document.querySelectorAll("dialog[open]").forEach((x) => x.close()); return true; });
  // names outside the store are refused before anything opens
  const vsBad = await c.eval(async () => {
    const T = window.__sealworksTest, d = await window.claude.use("desktop");
    const err = async (p) => { try { await p; return "resolved"; } catch (e) { return String(e.code || e.message).split(":")[0]; } };
    return {
      dots: await err(T.Sys.viewStoreFile({ store: "../x.pdf" })), slash: await err(T.Sys.viewStoreFile({ store: "seal/key.bin" })),
      empty: await err(T.Sys.viewStoreFile({ store: "" })), missing: await err(T.Sys.viewStoreFile({ store: "no-such-sample.pdf" })),
      outside: await err(d.defaultApp.trySample("~/Documents/x.pdf")), noPkg: await err(T.Sys.openAppDetails({})),
    };
  });
  check("defaultApp: viewStoreFile only opens a file inside the store (.., slashes, empty: EINVAL; missing: ENOENT); openAppDetails needs a package", vsBad.dots === "EINVAL" && vsBad.slash === "EINVAL" && vsBad.empty === "EINVAL" && vsBad.missing === "ENOENT" && vsBad.outside === "EPERM" && vsBad.noPkg === "EINVAL", JSON.stringify(vsBad));
  // the sample through the system: a chooser (no default), another viewer (another default) or Sealworks itself
  await c.eval(async (p) => {
    const d = await window.claude.use("desktop");
    window.__proofs = 0; window.__wake = [];
    if (!window.__wakeOn) {
      window.__wakeOn = true;
      window.addEventListener("focus", () => window.__wake?.push("focus"));
      document.addEventListener("visibilitychange", () => window.__wake?.push(document.visibilityState));
    }
    await d.fs.writeFile(p, new TextEncoder().encode("%PDF-1.4\n% sealworks default app sample\n%%EOF\n"));
    window.__trySample = d.defaultApp.trySample(p).then(() => "resolved", (e) => `ERR ${e.message}`);
    return true;
  }, SAMPLE_PAGE);
  let shown = "";
  for (let i = 0; i < 20; i++) { await sleep(400); shown = topActivity(); if (!shown.includes(`${PKG}/`) || (await c.eval(() => window.__proofs))) break; }
  shot("04c-default-app-chooser");
  const tried = await c.eval(() => window.__trySample);
  const selfProof = await c.eval(() => window.__proofs);
  const wasOther = !shown.includes(`${PKG}/`);
  const back = await backToApp(); // the back key only: never 항상/Always
  await sleep(800);
  const wake = await c.eval(() => window.__wake.slice());
  check("defaultApp: viewStoreFile opens a resolver or a viewer (dumpsys activity top), then back", tried === "resolved" && (wasOther || selfProof > 0) && back, `${tried}; top while open: ${shown}; proof: ${selfProof}; back: ${back}`);
  check("defaultApp: coming back to the app tells the page (focus or visibilitychange), so it checks again", !wasOther || wake.includes("focus") || wake.includes("visible"), JSON.stringify(wake));
  await c.eval(async (p) => { const d = await window.claude.use("desktop"); await d.fs.rm(p, { force: true }); document.querySelectorAll("dialog[open]").forEach((x) => x.close()); window.__wake = []; return true; }, SAMPLE_PAGE);
  // another app's info page (here the app's own: harmless to look at, and installed everywhere this runs)
  const settingsCall = await c.eval(async (pkg) => { const d = await window.claude.use("desktop"); try { await d.defaultApp.openSettings(pkg); return "resolved"; } catch (e) { return `ERR ${e.message}`; } }, PKG);
  let settingsTop = "";
  for (let i = 0; i < 15; i++) { await sleep(400); settingsTop = topActivity(); if (!settingsTop.includes(`${PKG}/`)) break; }
  shot("04d-default-app-app-info");
  const backFromSettings = await backToApp();
  await sleep(800);
  const wake2 = await c.eval(() => window.__wake.slice());
  check("defaultApp: openSettings(pkg) opens that app's info page (ACTION_APPLICATION_DETAILS_SETTINGS), then back", settingsCall === "resolved" && /settings/i.test(settingsTop) && !settingsTop.includes(`${PKG}/`) && backFromSettings, `${settingsCall}; top: ${settingsTop}`);
  check("defaultApp: back from the settings page -> focus or visibilitychange in the page", wake2.includes("focus") || wake2.includes("visible"), JSON.stringify(wake2));
  // the refused names above are logged by the bridge as text (expected); nothing else may be
  const daErrors = errorsIn("default-app").filter((e) => !/^SealworksSystem\.(viewStoreFile|openAppDetails) failed: E(INVAL|NOENT): /.test(e.text));
  check("defaultApp: no other console errors", !daErrors.length, daErrors);
  phase = "run";

  // ---- cold start with a VIEW intent; documents and the identity survive a restart ----
  c.close();
  sh(`am force-stop ${PKG}`);
  const coldUri = pushDoc("cold-start.pdf");
  sh(`am start -W -a android.intent.action.VIEW -d ${coldUri} -t application/pdf -n ${ACT}`);
  ({ c } = await attach());
  const cold = await c.waitFor(() => window.__pdfe && window.__pdfe.S.view === "editor" && /\/cold-start\.pdf$/.test(window.__pdfe.S.rec?.source?.path || "") && window.__pdfe.S.pages.length > 0, 40_000);
  check("VIEW intent at cold start -> queued until the page listens -> opened", cold, await c.eval(() => window.__pdfe?.S.rec?.source?.path || window.__pdfe?.S.view).catch((e) => e.message));
  const persist = await c.eval(async (p) => {
    const d = await window.claude.use("desktop");
    const st = await d.fs.stat(p).catch((e) => e.message);
    const id = await d.seal.identity();
    const docs = window.__pdfe.S.docs.map((x) => x.source?.path).filter(Boolean);
    await window.__sealworksTest.Files.testHook({ enable: true }); // the test hook is per process
    return { st: st?.size || st, id: id?.name, protected: id?.protected, docs };
  }, saved.path);
  check("after restart: saved document still reachable by its page path, identity kept", persist.st === saved.size && persist.id === "홍길동" && persist.protected === "os", JSON.stringify(persist));
  await sleep(1000);
  shot("05-cold-start-open");

  // ---- open in another app (test hook records the content:// URI it would hand over) ----
  const ow = await c.eval(async (p) => {
    const d = await window.claude.use("desktop");
    await d.shell.openPath(p);
    const h = await window.__sealworksTest.Files.testHook({ enable: true });
    const err = async (q) => { try { await q; return "resolved"; } catch (e) { return String(e.message).split(":")[0]; } };
    return { last: h.lastOpened, reveal: await err(d.shell.showItemInFolder(p)), trash: await err(d.shell.trashItem(p)), ext: await err(d.openExternal("http://example.com")) };
  }, saved.path);
  check("shell: openPath -> ACTION_VIEW with the document URI; showItemInFolder resolves; trashItem EPERM; http links EINVAL", /^content:\/\//.test(ow.last || "") && ow.reveal === "resolved" && ow.trash === "EPERM" && ow.ext === "EINVAL", JSON.stringify(ow));

  // ---- the share sheet (test hook records the URI): a document, a store file under a name of its own, what can't go out ----
  const sf = await c.eval(async (p) => {
    const d = await window.claude.use("desktop"), dir = "~/Library/Application Support/PDF Editor", err = async (q) => { try { await q; return "resolved"; } catch (e) { return String(e.message).split(":")[0]; } };
    const last = async () => (await window.__sealworksTest.Files.testHook({ enable: true })).lastShared || "";
    const doc = await err(d.shareFile(p)), docUri = await last();
    await d.fs.writeFile(`${dir}/_share-test.pdf`, await d.fs.readFile(p));
    const store = await err(d.shareFile(`${dir}/_share-test.pdf`, { name: "월세 계약서.pdf" })), storeUri = decodeURIComponent(await last());
    await d.fs.rm(`${dir}/_share-test.pdf`, { force: true });
    return { doc, docUri, store, storeUri, gone: await err(d.shareFile(`${dir}/_share-test.pdf`)), other: await err(d.shareFile(`${dir}/prefs.json`)) };
  }, saved.path);
  check("shareFile: a document and a store file (under its given name) go out; a missing file is ENOENT, one that isn't a PDF never goes", sf.doc === "resolved" && /^content:/.test(sf.docUri) && sf.store === "resolved" && sf.storeUri.includes("월세 계약서.pdf") && sf.gone === "ENOENT" && ["EPERM", "ENOENT"].includes(sf.other), JSON.stringify(sf));

  // ---- the real system panels (no test hook): save panel creates a document, open panel picks it ----
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: false }); return true; });
  const realName = `real_saf_${Date.now() % 100000}.pdf`;
  SAVED.add(realName);
  await c.eval((n) => { window.__realSave = window.claude.use("desktop").then((d) => d.dialog.save({ name: n })).then((p) => (window.__realSaved = p), (e) => (window.__realSaved = "ERR " + e.message)); return true; }, realName);
  await sleep(2500);
  shot("06-system-save-panel");
  let saveBtn = await tapWhere((n) => n.pkg.includes("documentsui") && /^(save|저장)$/i.test(n.text), 15_000);
  if (!saveBtn && /documentsui/.test(sh("dumpsys activity activities | grep -E 'topResumedActivity' | head -1"))) {
    // uiautomator can't dump while the panel animates: tap where DocumentsUI puts SAVE (bottom right)
    const [w, h] = (/(\d+)x(\d+)/.exec(sh("wm size")) || [0, 1080, 2400]).slice(1).map(Number);
    sh(`input tap ${Math.round(w * 0.86)} ${Math.round(h * 0.948)}`);
    saveBtn = { fallback: true };
  }
  let realPath = null;
  if (saveBtn) {
    await c.waitFor(() => window.__realSaved !== undefined, 15_000);
    realPath = await c.eval(() => window.__realSaved);
  }
  const realWrite = realPath && !String(realPath).startsWith("ERR") ? await c.eval(async (p) => {
    const d = await window.claude.use("desktop");
    const bytes = new Uint8Array(await (await fetch("data:application/pdf;base64," + btoa("%PDF-1.4\n% sealworks real SAF test\n%%EOF\n"))).arrayBuffer());
    await d.fs.writeFile(p, bytes);
    const back = await d.fs.readFile(p);
    const st = await d.fs.stat(p);
    return { size: back.length, stat: st.size, mtime: st.mtimeMs > 0 };
  }, realPath) : null;
  check("real save panel (DocumentsUI): document created, written and read back through its content:// URI", !!realWrite && realWrite.size === realWrite.stat && realWrite.size > 20 && realWrite.mtime, `${realPath} ${JSON.stringify(realWrite)}`);
  if (realWrite) {
    await c.eval(() => { window.__realOpened = undefined; window.claude.use("desktop").then((d) => d.dialog.open({ kind: "pdf" })).then((p) => (window.__realOpened = p), (e) => (window.__realOpened = "ERR " + e.message)); return true; });
    await sleep(2500);
    shot("07-system-open-panel");
    const picked = await tapWhere((n) => n.pkg.includes("documentsui") && n.text === realName, 20_000);
    if (picked) await c.waitFor(() => window.__realOpened !== undefined, 15_000);
    const opened = await c.eval(() => window.__realOpened);
    check("real open panel: picking the same file gives the same page path (persisted grant reused)", Array.isArray(opened) && opened[0] === realPath, JSON.stringify(opened));
    const grants = sh(`dumpsys activity permissions | grep -A3 "${PKG}" | head -20 || true`);
    console.log(`     persisted grants: ${grants.split("\n").filter((l) => /content:\/\//.test(l)).length || "(dumpsys format unknown)"}`);
  }
  // 3c: a second panel asked for while one is open is answered as cancelled. Capacitor keeps one pending panel call per
  // plugin, so a second launch left the first unanswered for good, and a save waiting on it kept 완료 dimmed (the save
  // that hung in the spike). Ended once with Save in the one panel, once with Back
  const tapPanelSave = async () => {
    let b = await tapWhere((n) => n.pkg.includes("documentsui") && /^(save|저장)$/i.test(n.text), 15_000);
    if (!b && /documentsui/.test(sh("dumpsys activity activities | grep -E 'topResumedActivity' | head -1"))) {
      const [w, h] = (/(\d+)x(\d+)/.exec(sh("wm size")) || [0, 1080, 2400]).slice(1).map(Number);
      sh(`input tap ${Math.round(w * 0.86)} ${Math.round(h * 0.948)}`);
      b = { fallback: true };
    }
    return !!b;
  };
  const panelUp = () => /documentsui/.test(sh("dumpsys activity activities | grep -E 'topResumedActivity' | head -1"));
  const twoPanels = async (finish) => {
    const nm = `two_${finish}_${Date.now() % 100000}.pdf`;
    await c.eval((n) => { window.__p1 = undefined; window.__p2 = undefined; const d = window.claude.use("desktop");
      d.then((x) => x.dialog.save({ name: n })).then((p) => (window.__p1 = p), (e) => (window.__p1 = "ERR " + e.message));
      d.then((x) => x.dialog.save({ name: "second_" + n })).then((p) => (window.__p2 = p), (e) => (window.__p2 = "ERR " + e.message)); return true; }, nm);
    const secondSettled = await c.waitFor(() => window.__p2 !== undefined, 2500);
    const second = secondSettled ? await c.eval(() => window.__p2) : "unsettled";
    await sleep(1500);
    const tapped = finish === "save" ? await tapPanelSave() : (sh("input keyevent KEYCODE_BACK"), true);
    const firstSettled = await c.waitFor(() => window.__p1 !== undefined, 15_000);
    const first = firstSettled ? await c.eval(() => window.__p1) : "unsettled";
    await sleep(1500);
    // a second panel the app launched shows now: put it away, so the run goes on
    const extra = panelUp();
    if (extra) { sh("input keyevent KEYCODE_BACK"); await sleep(1500); }
    sh(`rm -f /sdcard/Download/${nm} /sdcard/Download/second_${nm}`); // the empty file Save made: nobody writes it here
    return { finish, second, tapped, first, extra };
  };
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: false }); return true; });
  const ts = await twoPanels("save"), tb = await twoPanels("back");
  check("files: a second panel while one is open answers as cancelled", ts.second === null && typeof ts.first === "string" && !ts.first.startsWith("ERR") && !ts.extra
    && tb.second === null && tb.first === null && !tb.extra, JSON.stringify({ save: ts, back: tb }));

  // 3c: the activity or the process went away in the background and came back. A PDF sent to the app opens once: the
  // recreated activity holds the intent it was created with, which was handled before. A save panel answered meanwhile
  // leaves no empty file (nobody is left to write it), and a PDF picked meanwhile opens
  const sentOnce = async (name, away) => {
    try { c.close(); } catch {}
    sh(`am force-stop ${PKG}`);
    const uri = pushDoc(name);
    sh(`am start -W -a android.intent.action.VIEW -d ${uri} -t application/pdf -n ${ACT}`);
    ({ c } = await attach());
    const re = new RegExp(`/${name.replace(".", "\\.")}$`);
    const opened = await c.waitFor((r) => window.__pdfe?.S.view === "editor" && new RegExp(r).test(window.__pdfe.S.rec?.source?.path || "") && window.__pdfe.S.pages.length > 0, 40_000, re.source);
    await sleep(2500); // the page keeps the document (autosave) before it goes to the background
    // then the Library: a sent PDF handled again after the recreate would open it in the editor
    const before = await c.eval(() => ({ n: window.__pdfe.S.docs.length, id: window.__pdfe.S.rec?.id }));
    await c.eval(() => { window.__pdfe.showHome(); return true; });
    await c.waitFor(() => window.__pdfe.S.view === "home", 8000);
    await sleep(1000);
    try { c.close(); } catch {}
    await away();
    c = await relaunch();
    // without the frame the intent is handled again: wait for it (under load, reading the PDF takes a while)
    if (!frameOn) await c.waitFor((id) => window.__pdfe.S.view === "editor" && window.__pdfe.S.rec?.id === id, 20_000, before.id);
    await sleep(4000);
    const after = await c.eval(() => ({ n: window.__pdfe.S.docs.length, view: window.__pdfe.S.view, id: window.__pdfe.S.rec?.id || null }));
    // with the frame, the Library (the frame brings back what was open, the intent isn't handled again); without it
    // (release builds), today's app: the intent is handled again, which is how the page gets the document back, the
    // same Library record in the editor
    const back = frameOn ? after.view === "home" : after.view === "editor" && after.id === before.id;
    return { opened, before, after, ok: opened && after.n === before.n && back };
  };
  const dkOn = await dontKeepActivities(true);
  const dropped = await sentOnce(`recreate_${Date.now() % 100000}.pdf`, async () => { sh("input keyevent KEYCODE_HOME"); await sleep(2000); });
  try { c.close(); } catch {}
  const dkOff = await dontKeepActivities(false);
  c = await relaunch();
  check("files: a sent PDF opens once, after the activity was dropped", dkOn && dkOff && dropped.ok, JSON.stringify({ dkOn, dkOff, ...dropped }));
  const died = await sentOnce(`killed_${Date.now() % 100000}.pdf`, killInBackground);
  check("files: a sent PDF opens once, after the process died", died.ok, JSON.stringify(died));
  // the save panel: started, the process killed under it, then Save
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: false }); return true; });
  const lateName = `late_${Date.now() % 100000}.pdf`;
  await c.eval((n) => { window.claude.use("desktop").then((d) => d.dialog.save({ name: n })); return true; }, lateName);
  await sleep(2500);
  try { c.close(); } catch {}
  for (let i = 0; i < 20 && !savedState(); i++) await sleep(250);
  const pidBefore = sh(`pidof ${PKG}`).trim();
  if (pidBefore) sh(`run-as ${PKG} kill -9 ${pidBefore}`);
  for (let i = 0; i < 40 && sh(`pidof ${PKG} || true`).trim(); i++) await sleep(250);
  const lateTapped = await tapPanelSave();
  await sleep(1500);
  c = await relaunch().catch(async () => { sh(`am start -W -n ${ACT}`); return relaunch(); });
  await sleep(2500);
  const leftOver = sh(`find /sdcard/ -name ${lateName} 2>/dev/null || true`).trim();
  check("files: a save panel answered after the process died leaves no empty file", lateTapped && !leftOver, JSON.stringify({ lateTapped, pidBefore: !!pidBefore, leftOver }));
  if (leftOver) sh(`rm -f ${leftOver.split("\n").join(" ")}`);
  // the same, with the user picking a file they already had and confirming DocumentsUI's "Overwrite …?": the panel
  // answers with that file, which must stay as it was (only an empty document the panel just made goes)
  const keepName = `keep_${Date.now() % 100000}.pdf`, keepPath = `/sdcard/Download/${keepName}`;
  SAVED.add(keepName);
  sh(`printf '%%PDF-1.4 the user keeps this' > ${keepPath}`);
  const keepSize = sh(`stat -c %s ${keepPath}`).trim();
  await c.eval((n) => { window.claude.use("desktop").then((d) => d.dialog.save({ name: n })); return true; }, keepName);
  await sleep(2500);
  try { c.close(); } catch {}
  for (let i = 0; i < 20 && !savedState(); i++) await sleep(250);
  const kPid = sh(`pidof ${PKG}`).trim();
  if (kPid) sh(`run-as ${PKG} kill -9 ${kPid}`);
  for (let i = 0; i < 40 && sh(`pidof ${PKG} || true`).trim(); i++) await sleep(250);
  // tapped in the list (a typed name that exists gets a new "(1)" document; only a tapped file asks to overwrite)
  const kPicked = await tapWhere((n) => n.pkg.includes("documentsui") && n.id === "android:id/title" && n.text === keepName, 15_000);
  await sleep(800);
  const kSaved = !!kPicked && await tapPanelSave();
  const kOver = await tapWhere((n) => n.pkg.includes("documentsui") && n.id === "android:id/button1" && /^(ok|확인|덮어쓰기)$/i.test(n.text), 8000);
  await sleep(1500);
  c = await relaunch().catch(async () => { sh(`am start -W -n ${ACT}`); return relaunch(); });
  await sleep(2500);
  const keptSize = sh(`stat -c %s ${keepPath} 2>/dev/null || echo gone`).trim();
  check("files: a save panel answered after the process died leaves a file the user chose to overwrite", kSaved && !!kOver && keptSize === keepSize,
    JSON.stringify({ kPicked: !!kPicked, kSaved, kOver: !!kOver, keepSize, keptSize }));
  sh(`rm -f ${keepPath}`);
  // the open panel: started from the Library, the process killed under it, then the file picked (the real-panel file,
  // given a whole PDF first: the saved one's bytes)
  const pickOk = realPath && !String(realPath).startsWith("ERR") && saved.path ? await c.eval(async (from, to) => {
    const d = await window.claude.use("desktop");
    await d.fs.writeFile(to, await d.fs.readFile(from));
    await window.__sealworksTest.Files.testHook({ enable: false });
    if (window.__pdfe.S.view !== "home") window.__pdfe.showHome();
    return true;
  }, saved.path, realPath).catch((e) => e.message) : "no real file";
  let picked = null;
  if (pickOk === true) {
    await c.waitFor(() => window.__pdfe.S.view === "home", 8000);
    await c.eval(() => { window.claude.use("desktop").then((d) => d.dialog.open({ kind: "pdf" })); return true; });
    await sleep(2500);
    try { c.close(); } catch {}
    for (let i = 0; i < 20 && !savedState(); i++) await sleep(250);
    const pid = sh(`pidof ${PKG}`).trim();
    if (pid) sh(`run-as ${PKG} kill -9 ${pid}`);
    for (let i = 0; i < 40 && sh(`pidof ${PKG} || true`).trim(); i++) await sleep(250);
    const tapped = await tapWhere((n) => n.pkg.includes("documentsui") && n.text === realName, 20_000);
    await sleep(1500);
    if (!/sealworks/.test(sh("dumpsys activity activities | grep -E 'topResumedActivity' | head -1"))) sh(`am start -W -n ${ACT}`);
    c = await relaunch();
    const ok = await c.waitFor((n) => window.__pdfe.S.view === "editor" && (window.__pdfe.S.rec?.source?.path || "").endsWith("/" + n) && window.__pdfe.S.pages.length > 0, 20_000, realName);
    picked = { tapped: !!tapped, ok, view: await c.eval(() => [window.__pdfe.S.view, window.__pdfe.S.rec?.source?.path || null]) };
  }
  check("files: a PDF picked after the process died opens", picked?.ok === true, JSON.stringify(picked || pickOk));
  // 3c: the open document comes back after Android dropped the app (the native frame keeps its id and mode in the
  // saved state, and opens it again from the Library). A document the Library keeps (a sent one; the example isn't
  // kept), in 가리기, with a signature placed; the process dies with 저장 open, the activity goes with nothing open
  if (frameOn) {
    const comesBack = async (name, withSave, away) => {
      try { c.close(); } catch {}
      sh(`am force-stop ${PKG}`);
      const uri = pushDoc(name);
      sh(`am start -W -a android.intent.action.VIEW -d ${uri} -t application/pdf -n ${ACT}`);
      ({ c } = await attach());
      const opened = await c.waitFor((n) => window.__pdfe?.S.view === "editor" && (window.__pdfe.S.rec?.source?.path || "").endsWith("/" + n) && window.__pdfe.S.pages.length > 0, 40_000, name);
      await c.eval(() => { const { S, placeAsset, setMode } = window.__pdfe; setMode("cover"); const a = [...S.assets.values()].find((x) => x.sample) || [...S.assets.values()][0]; if (a) placeAsset(a.id, 0); window.__pdfe.select(null); return true; });
      await sleep(2500);
      const before = await c.eval(() => ({ id: window.__pdfe.S.rec?.id, mode: window.__pdfe.S.mode, n: window.__pdfe.S.overlays.length }));
      if (withSave) { await c.eval(() => { window.__pdfe.openSaveDialog(); return true; }); await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 5000); await sleep(1200); }
      const saveUp = withSave ? await c.eval(() => !!document.querySelector("dialog#dlg-save[open]")) : null;
      try { c.close(); } catch {}
      await away();
      c = await relaunch();
      const t0 = Date.now();
      const back = await c.waitFor((b) => window.__pdfe.S.view === "editor" && window.__pdfe.S.rec?.id === b.id && window.__pdfe.S.mode === b.mode && window.__pdfe.S.pages.length > 0, 8000, before);
      const ms = Date.now() - t0;
      await sleep(1500);
      const after = await c.eval(() => ({ view: window.__pdfe.S.view, id: window.__pdfe.S.rec?.id || null, mode: window.__pdfe.S.mode, n: window.__pdfe.S.overlays.length, dialog: [...document.querySelectorAll("dialog[open]")].map((d) => d.id) }));
      const coverLabel = await c.eval(() => window.__pdfe.t("mode.cover"));
      const ns = uiNodes(), byId = (id) => ns.find((n) => n.id === id);
      const bar = byId("frame-modebar") || byId("frame-moderail");
      const item = bar && ns.find((n) => n.text === coverLabel && n.y >= bar.t && n.y <= bar.b && n.x >= bar.l && n.x <= bar.r);
      const nativeCover = !!item && ns.some((n) => n.selected && n.l <= item.x && item.x <= n.r && n.t <= item.y && item.y <= n.b);
      const nativeSheet = !!byId("frame-dialog");
      return { opened, saveUp, before, back, ms, after, nativeCover, nativeSheet,
        ok: opened && back && after.n === before.n && after.dialog.length === 0 && nativeCover && !nativeSheet };
    };
    const rDied = await comesBack(`restore_${Date.now() % 100000}.pdf`, true, killInBackground);
    check("frame: after the process died, the open document comes back in its mode", rDied.ok && rDied.saveUp === true, JSON.stringify(rDied));
    const dk = await dontKeepActivities(true);
    const rDropped = await comesBack(`dropped_${Date.now() % 100000}.pdf`, false, async () => { sh("input keyevent KEYCODE_HOME"); await sleep(2000); });
    try { c.close(); } catch {}
    const dkOff = await dontKeepActivities(false);
    c = await relaunch();
    check("frame: after the activity was dropped, the open document comes back", dk && dkOff && rDropped.ok, JSON.stringify({ dk, dkOff, ...rDropped }));
    // a PDF sent to the app after the process died with a document open: the sent one opens, and the frame doesn't
    // also bring the old one back (the two would race: whichever opened last would win)
    {
      try { c.close(); } catch {}
      sh(`am force-stop ${PKG}`);
      const first = `kept_${Date.now() % 100000}.pdf`, sent = `sentlate_${Date.now() % 100000}.pdf`;
      sh(`am start -W -a android.intent.action.VIEW -d ${pushDoc(first)} -t application/pdf -n ${ACT}`);
      ({ c } = await attach());
      const opened = await c.waitFor((n) => window.__pdfe?.S.view === "editor" && (window.__pdfe.S.rec?.source?.path || "").endsWith("/" + n) && window.__pdfe.S.pages.length > 0, 40_000, first);
      await c.eval(() => { window.__pdfe.setMode("cover"); return true; });
      await sleep(2500);
      try { c.close(); } catch {}
      await killInBackground();
      sh("logcat -c");
      sh(`am start -W -a android.intent.action.VIEW -d ${pushDoc(sent)} -t application/pdf -n ${ACT}`);
      ({ c } = await attach());
      const sentOpen = await c.waitFor((n) => window.__pdfe?.S.view === "editor" && (window.__pdfe.S.rec?.source?.path || "").endsWith("/" + n) && window.__pdfe.S.pages.length > 0, 40_000, sent);
      await sleep(4000); // a restore, if one ran, has landed by now
      const now = await c.eval(() => ({ view: window.__pdfe.S.view, path: window.__pdfe.S.rec?.source?.path || null }));
      const restored = sh("logcat -d -s SealworksFrame:I").split("\n").filter((l) => / restore /.test(l));
      check("frame: a PDF sent after the process died opens, and the old document isn't brought back over it",
        opened && sentOpen && now.view === "editor" && (now.path || "").endsWith("/" + sent) && restored.length === 0, JSON.stringify({ opened, sentOpen, now, restored }));
    }
  }
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: true }); return true; });
  if (frameOn) c = await checkSaves(c);
  if (frameOn) c = await checkPageSorter(c);
  if (frameOn) c = await checkKiosk(c);
  shot("08-final");
  c.close();
}

// the end of every run, finished or not: Download cleaned, the emulator stopped if the run started it, the tally
let finished = false;
const finish = (code) => {
    if (finished) return; finished = true;
    try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
    // the files the run saved through the system's panels are its own: none stays behind
    try {
      // an emulator's earlier runs left theirs too (before 4); on a phone only this run's own names are touched
      const old = SERIAL.startsWith("emulator-") ? sh("ls /sdcard/Download/ 2>/dev/null || true").split(/\s+/).filter((n) => /^(real_saf|keep)_\d+\.pdf$/.test(n)) : [];
      for (const n of new Set([...SAVED, ...old])) sh(`rm -f '/sdcard/Download/${n}'`);
      const left = sh("ls /sdcard/Download/ 2>/dev/null || true").split(/\s+/).filter((n) => SAVED.has(n) || (SERIAL.startsWith("emulator-") && /^(real_saf|keep)_\d+\.pdf$/.test(n)));
      check("files: the run leaves nothing in Download", left.length === 0, JSON.stringify(left));
    } catch (e) { check("files: the run leaves nothing in Download", false, e.message); }
    if (startEmulator && !process.argv.includes("--keep-emulator")) {
      try { execFileSync(ADB, ["-s", SERIAL, "emu", "kill"], { stdio: "ignore" }); console.log("emulator stopped"); } catch {}
    }
    const failed = results.filter((r) => !r.ok);
    console.log(`\n${results.length - failed.length}/${results.length} Android checks passed`);
    process.exit(code ?? (failed.length ? 1 : 0));
};
const onSignal = (sig) => {
  console.error(`\n${sig}: putting the device's settings back`);
  if (BASELINE) putBack(BASELINE);
  check(`stopped by ${sig}`, false);
  finish(130);
};
process.once("SIGINT", onSignal);
process.once("SIGTERM", onSignal);
main()
  .catch((e) => { console.error(e); check("test run", false, e.message); try { shot("failure"); } catch {} })
  .finally(() => finish());
