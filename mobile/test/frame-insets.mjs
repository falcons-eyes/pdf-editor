// The native frame's insets on a real phone, the path the emulator test can't take. Capacitor's SystemBars passes the
// window insets through to the page only with WebView 140+ (and viewport-fit=cover); the test AVD's WebView is older,
// so there Capacitor pads the window and the page gets 0, and a WebView that stopped getting insets (ComposeView
// consuming them, say) would go unnoticed. Run this on a phone with an up-to-date WebView after changing the frame,
// the activity's hosting or anything about insets:
//
//   node test/frame-insets.mjs --serial <serial> [--install]
//
// It never uninstalls or clears anything: it drives the .dev debug build already on the phone (--install puts
// app/build/outputs/apk/debug/app-debug.apk over it with `adb install -r`, which keeps the app's data). The phone must
// be awake and unlocked. It opens the example document (not kept in the Library) and goes back to the Library. It
// turns the screen to landscape and back while the native bar shows (Compose reads the insets then, and a ComposeView
// that consumes them stops passing new ones to the WebView), restoring the phone's own rotation settings after.
import { execFileSync } from "node:child_process";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SDK = process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT || path.join(os.homedir(), "Library", "Android", "sdk");
const ADB = path.join(SDK, "platform-tools", "adb");
const PKG = "com.falconoon.sealworks.dev";
const APK = path.join(MOBILE, "android", "app", "build", "outputs", "apk", "debug", "app-debug.apk");
const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const SERIAL = arg("--serial");
if (!SERIAL) { console.error("usage: node test/frame-insets.mjs --serial <serial> [--install]"); process.exit(2); }
const CDP_PORT = 9334;
const adb = (...a) => execFileSync(ADB, ["-s", SERIAL, ...a], { encoding: "utf8", maxBuffer: 64 << 20 });
const sh = (c) => adb("shell", c);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

let pass = 0, fail = 0;
// the WebView rounds insets up to whole CSS pixels (79 device px at 2.625 → 31px), so a page inset is right within one CSS pixel
const near = (devicePx, want, dpr) => Math.abs(devicePx - want) <= Math.max(2, dpr);
const check = (name, ok, detail = "") => { ok ? pass++ : fail++; console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`); };

const webview = /\(com\.[\w.]+webview[\w.]*, (\d+)\./.exec(sh("dumpsys webviewupdate"))?.[1];
const major = +(webview || 0);
check("the phone's WebView passes insets through to the page (140+; Capacitor pads the window below that)", major >= 140, `WebView ${major || "unknown"}`);

if (process.argv.includes("--install")) adb("install", "-r", "-t", APK);
sh(`am force-stop ${PKG}`);
sh(`am start -W -n ${PKG}/com.falconoon.sealworks.MainActivity`);
let pid = "";
for (let i = 0; i < 20 && !pid; i++) { pid = sh(`pidof ${PKG} || true`).trim(); if (!pid) await sleep(250); }
adb("forward", `tcp:${CDP_PORT}`, `localabstract:webview_devtools_remote_${pid}`);
let target;
for (let i = 0; i < 40 && !target; i++) {
  try { target = (await (await fetch(`http://localhost:${CDP_PORT}/json`)).json()).find((t) => t.type === "page"); } catch {}
  if (!target) await sleep(250);
}
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let id = 0; const pending = new Map();
ws.addEventListener("message", (m) => { const j = JSON.parse(m.data); pending.get(j.id)?.(j); });
const ev = (expr) => new Promise((r) => { const i = ++id; pending.set(i, (j) => r(j.result?.result?.value)); ws.send(JSON.stringify({ id: i, method: "Runtime.evaluate", params: { expression: expr, awaitPromise: true, returnByValue: true } })); });
const waitFor = async (expr, ms) => { const end = Date.now() + ms; while (Date.now() < end) { if (await ev(expr)) return true; await sleep(200); } return false; };

const page = () => ev(`(() => { const px = (k) => { const d = document.createElement("div"); d.style.cssText = "position:fixed;top:0;width:1px;height:var(" + k + ")"; document.body.append(d); const h = d.getBoundingClientRect().height; d.remove(); return h; };
  return { view: __pdfe.S.view, sat: px("--sat"), sab: px("--sab"), dpr: devicePixelRatio }; })()`);
const nodes = () => {
  sh("uiautomator dump /sdcard/sw-ui.xml >/dev/null 2>&1 || true");
  const xml = adb("exec-out", "cat", "/sdcard/sw-ui.xml");
  const bounds = (re) => { const m = re.exec(xml); return m ? /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(m[0]).slice(1).map(Number) : null; };
  const [webT, webB, barT, barB] = [bounds(/<node [^>]*class="android\.webkit\.WebView"[^>]*>/), bounds(/<node [^>]*resource-id="frame-modebar"[^>]*>/)].flatMap((b) => (b ? [b[1], b[3]] : [null, null]));
  return { webT, webB, barT, barB };
};
// the system bars now (they move when the screen turns)
const sysBars = () => {
  const w = sh("dumpsys window");
  const barPx = (type, i) => Math.max(0, ...[...w.matchAll(new RegExp(`type=${type} frame=\\[(\\d+),(\\d+)\\]\\[(\\d+),(\\d+)\\]`, "g"))].filter((m) => i === 2 || (+m[2] === 0 && +m[3] - +m[1] > +m[4] - +m[2])).map((m) => +m[i])); // top insets: frames along the top edge
  return { statusPx: Math.max(barPx("statusBars", 4), barPx("displayCutout", 4)), navTop: barPx("navigationBars", 2) };
};
const screenH = +(/Physical size: \d+x(\d+)/.exec(sh("wm size"))?.[1] || 0);
const { statusPx, navTop } = sysBars(), navPx = screenH - navTop;
const rotation0 = { auto: sh("settings get system accelerometer_rotation").trim(), user: sh("settings get system user_rotation").trim() };
const setRotation = (auto, user) => { for (const [k, v] of [["accelerometer_rotation", auto], ["user_rotation", user]]) if (/^\d+$/.test(v)) sh(`settings put system ${k} ${v}`); else sh(`settings delete system ${k}`); };

try {
  check("the page is up with the native frame", await waitFor("!!window.__pdfe && document.documentElement.classList.contains('native-shell')", 15_000));
  await ev("(__pdfe.showHome(), 1)");
  await waitFor("__pdfe.S.view === 'home'", 5000);
  await sleep(800);
  let p = await page(), n = nodes();
  check("Library: the page clears the status bar (WebView top + --sat = its height)", n.webT != null && statusPx > 0 && near(n.webT + p.sat * p.dpr, statusPx, p.dpr), JSON.stringify({ webTop: n.webT, sat: p.sat, dpr: p.dpr, statusPx }));
  check("Library: no native bar; the page clears the navigation bar (screen bottom - WebView bottom + --sab = its height)",
    n.barT == null && n.webB != null && navPx > 0 && near(screenH - n.webB + p.sab * p.dpr, navPx, p.dpr), JSON.stringify({ bar: n.barT, webBottom: n.webB, sab: p.sab, screenH, navPx }));

  await ev("__pdfe.loadSample().then(() => 1)");
  await waitFor("__pdfe.S.view === 'editor' && __pdfe.S.pages.length > 0", 30_000);
  await sleep(1500);
  p = await page(); n = nodes();
  check("editor: the page still clears the status bar", n.webT != null && near(n.webT + p.sat * p.dpr, statusPx, p.dpr), JSON.stringify({ webTop: n.webT, sat: p.sat, statusPx }));
  check("editor: --sab 0 over the native bar; the WebView ends at the bar's top; the bar reaches the navigation bar",
    p.sab === 0 && n.barT != null && Math.abs(n.webB - n.barT) <= 1 && n.barB >= navTop - 1, JSON.stringify({ sab: p.sab, webBottom: n.webB, bar: [n.barT, n.barB], navTop }));

  // the insets change while the native bar shows: landscape, then portrait again
  for (const [label, user] of [["landscape", "1"], ["portrait again", "0"]]) {
    setRotation("0", user);
    await sleep(2500);
    p = await page(); n = nodes();
    const b = sysBars();
    check(`editor, turned to ${label}: the page clears the status bar`, n.webT != null && b.statusPx > 0 && near(n.webT + p.sat * p.dpr, b.statusPx, p.dpr), JSON.stringify({ webTop: n.webT, sat: p.sat, statusPx: b.statusPx }));
  }
} finally {
  try { setRotation(rotation0.auto, rotation0.user); } catch {}
  await ev("(__pdfe.showHome(), 1)").catch(() => {});
  try { adb("forward", "--remove", `tcp:${CDP_PORT}`); } catch {}
  ws.close();
}
console.log(`\n${pass}/${pass + fail} frame inset checks passed`);
process.exit(fail ? 1 : 0);
