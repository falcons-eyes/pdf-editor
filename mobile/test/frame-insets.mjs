// The native frame's insets on a real phone. The frame owns the system bars: the window is edge to edge, the page
// runs from the top of the screen under the native top bar, and the frame tells the page what its bars cover
// (--native-top/--native-bottom → --sat/--sab). A phone with an up-to-date WebView (140+) also passes the window
// insets to the page itself, which the test AVD's older WebView doesn't, so the page could pad twice there and nowhere
// else. Run this on such a phone after changing the frame, the activity's hosting or anything about insets:
//
//   node test/frame-insets.mjs --serial <serial> [--install]
//
// From 2b it also checks the native sheet: the cover mode's sheet rests on the mode bar (or the screen's bottom beside
// a rail), with the floating undo above it, before and after turning. From 3c, turning keeps an expanded sheet expanded
// and 저장 open with what was typed in it, with nothing reloaded.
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
  const web = bounds(/<node [^>]*class="android\.webkit\.WebView"[^>]*>/), top = bounds(/<node [^>]*resource-id="frame-topbar"[^>]*>/);
  const bar = bounds(/<node [^>]*resource-id="frame-(?:modebar|librarybar)"[^>]*>/);
  const rail = bounds(/<node [^>]*resource-id="frame-moderail"[^>]*>/), sheet = bounds(/<node [^>]*resource-id="frame-sheet"[^>]*>/);
  // the native undo (the WebView may list the page's own, hidden, with an empty box)
  const undo = undoLabel ? [...xml.matchAll(/<node [^>]*>/g)].map((m) => m[0]).filter((t) => t.includes(`content-desc="${undoLabel}"`))
    .map((t) => /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(t).slice(1).map(Number)).find((b) => b[2] > b[0]) ?? null : null;
  return { webT: web?.[1] ?? null, webB: web?.[3] ?? null, topB: top?.[3] ?? null, barT: bar?.[1] ?? null, barB: bar?.[3] ?? null,
    rail: !!rail, sheetT: sheet?.[1] ?? null, sheetB: sheet?.[3] ?? null, undoB: undo?.[3] ?? null };
};
// where the page's content starts (CSS px from the WebView's top), scrolled to the top: the first page in the editor,
// the Library's first block. The example opens scrolled to where it asks for a signature
const contentTop = async () => {
  await ev(`(() => { for (const s of document.querySelectorAll(".stage, .home-main")) s.scrollTop = 0; return 1; })()`);
  await sleep(1200);
  return ev(`(() => { const e = __pdfe.S.view === "editor" ? document.querySelector(".pages .page") : document.querySelector(".home-main")?.firstElementChild; return e ? e.getBoundingClientRect().top : null; })()`);
};
// the system bars now (they move when the screen turns)
const sysBars = () => {
  const w = sh("dumpsys window");
  const barPx = (type, i) => Math.max(0, ...[...w.matchAll(new RegExp(`type=${type} frame=\\[(\\d+),(\\d+)\\]\\[(\\d+),(\\d+)\\]`, "g"))].filter((m) => i === 2 || (+m[2] === 0 && +m[3] - +m[1] > +m[4] - +m[2])).map((m) => +m[i])); // top insets: frames along the top edge
  return { statusPx: Math.max(barPx("statusBars", 4), barPx("displayCutout", 4)), navTop: barPx("navigationBars", 2) };
};
let undoLabel = null;
const screenH = +(/Physical size: \d+x(\d+)/.exec(sh("wm size"))?.[1] || 0);
const { statusPx } = sysBars();
const rotation0 = { auto: sh("settings get system accelerometer_rotation").trim(), user: sh("settings get system user_rotation").trim() };
const setRotation = (auto, user) => { for (const [k, v] of [["accelerometer_rotation", auto], ["user_rotation", user]]) if (/^\d+$/.test(v)) sh(`settings put system ${k} ${v}`); else sh(`settings delete system ${k}`); };

try {
  await waitFor("!!window.__pdfe?.S?.fs", 15_000); await ev("(__pdfe.setEasy?.(false), 1)"); // the bars show on the Library and the editor, not over the phone's steps
  check("the page is up with the native frame", await waitFor("!!window.__pdfe && document.documentElement.classList.contains('native-chrome')", 15_000));
  await ev("(__pdfe.showHome(), 1)");
  await waitFor("__pdfe.S.view === 'home'", 5000);
  await sleep(800);
  // the page under the native bars: edge to edge, its content below the top bar, the bottom bar painting behind the
  // navigation bar, and the page's bottom inset ending at the bar (the bar pads itself for the navigation bar)
  const under = async (where) => {
    const top = await contentTop(), p = await page(), n = nodes();
    check(`${where}: the WebView runs from the screen's top; the content starts below the top bar`,
      n.webT === 0 && n.topB != null && top != null && n.webT + top * p.dpr >= n.topB - 1, JSON.stringify({ webTop: n.webT, content: top != null && top * p.dpr, topBar: n.topB }));
    check(`${where}: the bottom bar reaches the screen's bottom; the page clears it`,
      n.barB != null && n.barB >= screenH - 1 && n.webB != null && n.webB - p.sab * p.dpr <= n.barT + 1, JSON.stringify({ bar: [n.barT, n.barB], screenH, webBottom: n.webB, sab: p.sab }));
    return { p, n };
  };
  await under("Library");

  await ev("__pdfe.loadSample().then(() => 1)");
  await waitFor("__pdfe.S.view === 'editor' && __pdfe.S.pages.length > 0", 30_000);
  await sleep(1500);
  undoLabel = await ev("__pdfe.t('ed.undo')");
  const { n } = await under("editor");
  check("editor: the top bar is the status bar + 56dp", n.topB != null && Math.abs(n.topB - (statusPx + 56 * (await page()).dpr)) <= 3, JSON.stringify({ topBar: n.topB, statusPx }));

  // the native sheet (2b): the cover mode's sheet rests on the mode bar (on the screen's bottom beside a rail), and the
  // floating undo, when it shows, sits above it
  const sheetCheck = async (where) => {
    await ev(`(() => { document.querySelector('#mode-bar [data-mode-btn="cover"]').click(); if (!__pdfe.SHEET.side) __pdfe.openSheet(); return 1; })()`);
    await contentTop(); // scrolled to the top: the bars show
    await sleep(800);
    const m = nodes(), floor = m.rail ? m.webB : m.barT; // beside a rail the sheet ends where the page does: the screen's bottom
    check(`${where}: the native sheet rests on the ${m.rail ? "screen's bottom (a rail)" : "mode bar"}; the floating undo (when shown) is above it`,
      m.sheetT != null && floor != null && Math.abs(m.sheetB - floor) <= 3 && (m.undoB == null || m.undoB <= m.sheetT),
      JSON.stringify({ sheet: [m.sheetT, m.sheetB], floor, rail: m.rail, undoBottom: m.undoB }));
    await ev("(__pdfe.closeSheet(), 1)");
    await sleep(600);
  };
  await sheetCheck("editor");

  // the insets change while the native bars show: landscape, then portrait again. The top bar follows the new status
  // bar and the content still clears it
  for (const [label, user] of [["landscape", "1"], ["portrait again", "0"]]) {
    setRotation("0", user);
    await sleep(2500);
    const top = await contentTop(), p = await page(), m = nodes(), b = sysBars();
    check(`editor, turned to ${label}: the top bar follows the status bar and the content clears it`,
      m.topB != null && Math.abs(m.topB - (b.statusPx + 56 * p.dpr)) <= 3 && top != null && (m.webT ?? 0) + top * p.dpr >= m.topB - 1,
      JSON.stringify({ topBar: m.topB, statusPx: b.statusPx, content: top != null && top * p.dpr, webTop: m.webT }));
    await sheetCheck(`editor, turned to ${label}`);
  }

  // 3c: turning keeps what is open (the activity stays through a turn, so the page is never reloaded: window.__keep).
  // An expanded sheet comes back expanded, and 저장 stays open with what was typed in it
  const xmlNow = () => { sh("uiautomator dump /sdcard/sw-ui.xml >/dev/null 2>&1 || true"); return adb("exec-out", "cat", "/sdcard/sw-ui.xml"); };
  const boxOf = (xml, id) => { const m = new RegExp(`<node [^>]*resource-id="${id}"[^>]*>`).exec(xml); return m ? /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(m[0]).slice(1).map(Number) : null; };
  const editWith = (xml, text) => [...xml.matchAll(/<node [^>]*class="android\.widget\.EditText"[^>]*>/g)].map((m) => m[0])
    .filter((t) => t.includes(`text="${text}"`)).map((t) => /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(t).slice(1).map(Number))[0] ?? null;
  const turnRound = async (probe) => {
    await ev("(window.__keep = 1, 1)");
    const out = [];
    for (const user of ["1", "0"]) { setRotation("0", user); await sleep(2500); out.push({ user, keep: await ev("window.__keep ?? null"), ...(await probe()) }); }
    return out;
  };
  setRotation("0", "0");
  await sleep(2000);
  // a mode's panel taller than its rest, opened all the way with the handle
  let expandedTop = null, restTop = null, sheetMode = null;
  for (const m of ["sign", "cover", "pages", "check"]) {
    await ev(`(() => { __pdfe.select(null); document.querySelector('#mode-bar [data-mode-btn="${m}"]').click(); if (!__pdfe.SHEET.side) __pdfe.openSheet(); return 1; })()`);
    await sleep(1500);
    const x0 = xmlNow(), h = boxOf(x0, "frame-sheet-handle"), s0 = boxOf(x0, "frame-sheet");
    if (!h || !s0) continue;
    sh(`input tap ${(h[0] + h[2]) >> 1} ${(h[1] + h[3]) >> 1}`);
    await sleep(1500);
    const s1 = boxOf(xmlNow(), "frame-sheet");
    if (s1 && s1[1] < s0[1] - 40) { sheetMode = m; restTop = s0[1]; expandedTop = s1[1]; break; }
    await ev("(__pdfe.closeSheet(), 1)");
    await sleep(800);
  }
  const sheetRound = await turnRound(async () => { const b = boxOf(xmlNow(), "frame-sheet"); return { open: await ev("document.getElementById('ed-side').classList.contains('open')"), sheet: b && [b[1], b[3]] }; });
  check("phone: turning keeps an expanded sheet expanded", !!sheetMode && sheetRound.every((x) => x.keep === 1 && x.open && x.sheet)
    && Math.abs(sheetRound[1].sheet[0] - expandedTop) <= 4, JSON.stringify({ sheetMode, restTop, expandedTop, sheetRound }));
  await ev("(__pdfe.closeSheet(), __pdfe.setMode('sign'), 1)");
  await sleep(1000);
  // 저장 open with a name typed (the script's own input text, after the field takes focus)
  await ev("(__pdfe.openSaveDialog({ check: true }), 1)");
  await waitFor("!!document.querySelector('dialog#dlg-save[open]')", 4000);
  await sleep(1800);
  const name0 = await ev("document.getElementById('save-name').value");
  const nb = editWith(xmlNow(), name0);
  if (nb) sh(`input tap ${(nb[0] + nb[2]) >> 1} ${(nb[1] + nb[3]) >> 1}`);
  await sleep(1200);
  let typed = false;
  for (let a = 0; a < 4 && !typed; a++) { sh("input keycombination 113 29"); await sleep(200); sh("input text turn"); await sleep(800); typed = await ev("document.getElementById('save-name').value === 'turn'"); }
  const saveRound = await turnRound(async () => ({ open: await ev("!!document.querySelector('dialog#dlg-save[open]')"),
    page: await ev("document.getElementById('save-name').value"), native: !!editWith(xmlNow(), "turn") }));
  check("phone: turning keeps 저장 open with what was typed", typed && saveRound.every((x) => x.keep === 1 && x.open && x.page === "turn" && x.native),
    JSON.stringify({ name0: !!name0, typed, saveRound }));
  for (let i = 0; i < 3 && await ev("!!document.querySelector('dialog#dlg-save[open]')"); i++) { sh("input keyevent KEYCODE_BACK"); await sleep(900); }
  await ev("(document.querySelector('dialog#dlg-save[open]')?.close(), 1)");
} finally {
  try { setRotation(rotation0.auto, rotation0.user); } catch {}
  await ev("(__pdfe.showHome(), 1)").catch(() => {});
  try { adb("forward", "--remove", `tcp:${CDP_PORT}`); } catch {}
  ws.close();
}
console.log(`\n${pass}/${pass + fail} frame inset checks passed`);
process.exit(fail ? 1 : 0);
