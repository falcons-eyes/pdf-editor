// Touch on a real phone: the debug build (com.falconoon.sealworks.dev, beside any store install) driven by the
// phone's own input pipeline (`adb shell input motionevent`), not synthetic page events. Checks placing a stamp,
// a tap to select, dragging it into the next page and, held at the screen's bottom edge, to a far page, the
// item's actions and "Move to page…", and the size of what a finger has to hit. Screenshots go to test/out/device/.
//
//   node test/device-touch.mjs --serial <adb serial> [--install]
// The page is reached over CDP (debug builds only). Nothing on the phone outside the debug app is changed.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const { PDFDocument, StandardFonts, rgb } = require("pdf-lib");
const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const OUT = path.join(MOBILE, "test", "out", "device");
const SDK = process.env.ANDROID_HOME || path.join(os.homedir(), "Library", "Android", "sdk");
const ADB = path.join(SDK, "platform-tools", "adb");
const PKG = "com.falconoon.sealworks.dev";
const ACT = `${PKG}/com.falconoon.sealworks.MainActivity`;
const APK = path.join(MOBILE, "android", "app", "build", "outputs", "apk", "debug", "app-debug.apk");
const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const SERIAL = arg("--serial");
if (!SERIAL) { console.error("--serial <adb serial> is required (a real phone)"); process.exit(2); }
const CDP_PORT = 9334;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const adb = (...a) => execFileSync(ADB, ["-s", SERIAL, ...a], { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] }).trim();
const sh = (cmd) => adb("shell", cmd);
fs.mkdirSync(OUT, { recursive: true });
// a foldable has two displays: capture the first one SurfaceFlinger lists (the main screen), not whichever comes first
let DISPLAY = null;
const shot = (name) => {
  if (DISPLAY === null) DISPLAY = (/Display (\d+)/.exec(sh("dumpsys SurfaceFlinger --display-id")) || [])[1] || "";
  fs.writeFileSync(path.join(OUT, `${name}.png`), execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap", "-p", ...(DISPLAY ? ["-d", DISPLAY] : [])], { maxBuffer: 64 << 20 }));
};
// the screen's own controls (the native frame's, in debug builds), from a uiautomator dump: [name] is a node's text or
// content-desc, as TalkBack reads it; [id] the frame's test tag
// the screen dump goes to the shell's own folder, not the phone's shared storage (removed at the end; before 4 it was
// /sdcard/sw-touch-ui.xml, which the end removes too)
const DUMP = "/data/local/tmp/sw-touch-ui.xml", OLD_DUMP = "/sdcard/sw-touch-ui.xml";
const uiNodes = () => {
  sh(`uiautomator dump ${DUMP} >/dev/null 2>&1 || true`);
  const xml = adb("exec-out", "cat", DUMP);
  return [...xml.matchAll(/<node [^>]*>/g)].map((m) => {
    const a = (k) => ((new RegExp(` ${k}="([^"]*)"`).exec(m[0]) || [])[1] || "")
      .replace(/&#(x?)([0-9a-f]+);/gi, (_, x, n) => String.fromCodePoint(parseInt(n, x ? 16 : 10)))
      .replace(/&(lt|gt|quot|apos|amp);/g, (_, e) => ({ lt: "<", gt: ">", quot: '"', apos: "'", amp: "&" })[e]);
    const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(a("bounds")) || [0, 0, 0, 0, 0];
    return { name: a("text") || a("content-desc"), id: a("resource-id"), clickable: a("clickable") === "true" || a("checkable") === "true" || a("selected") === "true",
      l: +b[1], t: +b[2], r: +b[3], b: +b[4], x: (+b[1] + +b[3]) >> 1, y: (+b[2] + +b[4]) >> 1 };
  });
};
// the nodes inside the frame's box [id]
const within = (ns, id) => { const box = ns.find((n) => n.id === id); return box ? ns.filter((n) => n !== box && n.x >= box.l && n.x <= box.r && n.y >= box.t && n.y <= box.b) : []; };
const results = [];
const check = (name, ok, detail = "") => { results.push(!!ok); console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail !== "" ? ` — ${typeof detail === "string" ? detail : JSON.stringify(detail)}` : ""}`); return !!ok; };

class Cdp {
  static async connect(port) {
    let target = null;
    for (let i = 0; i < 60 && !target; i++) {
      try { target = (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).find((t) => t.type === "page" && /^https:\/\/localhost\//.test(t.url)); } catch {}
      if (!target) await sleep(500);
    }
    if (!target) throw new Error("no WebView page over CDP");
    const c = new Cdp(); c.ws = new WebSocket(target.webSocketDebuggerUrl); c.next = 1; c.pending = new Map();
    c.ws.onmessage = (ev) => { const m = JSON.parse(ev.data); if (m.id && c.pending.has(m.id)) { const p = c.pending.get(m.id); c.pending.delete(m.id); m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result); } };
    await new Promise((res, rej) => { c.ws.onopen = res; c.ws.onerror = () => rej(new Error("CDP socket error")); });
    return c;
  }
  send(method, params = {}) { const id = this.next++; this.ws.send(JSON.stringify({ id, method, params })); return new Promise((resolve, reject) => { this.pending.set(id, { resolve, reject }); setTimeout(() => { if (this.pending.delete(id)) reject(new Error(`CDP timeout: ${method}`)); }, 60_000); }); }
  async eval(fn, ...args) {
    const r = await this.send("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true });
    if (r.exceptionDetails) throw new Error(`page: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
    return r.result.value;
  }
  async waitFor(fn, ms = 20_000, ...args) { const end = Date.now() + ms; for (;;) { try { if (await this.eval(fn, ...args)) return true; } catch {} if (Date.now() > end) return false; await sleep(200); } }
  close() { try { this.ws.close(); } catch {} }
}

// the phone's own touch input, in screen pixels
const touch = {
  down: (x, y) => sh(`input motionevent DOWN ${Math.round(x)} ${Math.round(y)}`),
  move: (x, y) => sh(`input motionevent MOVE ${Math.round(x)} ${Math.round(y)}`),
  up: (x, y) => sh(`input motionevent UP ${Math.round(x)} ${Math.round(y)}`),
  tap: (x, y) => sh(`input tap ${Math.round(x)} ${Math.round(y)}`),
};

async function main() {
  const model = sh("getprop ro.product.model"), sdk = sh("getprop ro.build.version.sdk");
  check("phone", true, `${model}, API ${sdk}, ${sh("wm size").split(":").pop().trim()}`);
  if (process.argv.includes("--install")) adb("install", "-r", "-t", APK);
  check("debug app installed beside the store app", sh("pm list packages").includes(`package:${PKG}`));
  sh("input keyevent KEYCODE_WAKEUP");
  sh(`am force-stop ${PKG}`);
  sh(`am start -W -n ${ACT}`);
  let pid = ""; for (let i = 0; i < 40 && !pid; i++) { try { pid = sh(`pidof ${PKG}`); } catch {} if (!pid) await sleep(250); }
  try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
  adb("forward", `tcp:${CDP_PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  const c = await Cdp.connect(CDP_PORT);
  await c.waitFor(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length);
  await c.eval(() => window.__pdfe.setLang("ko"));
  await c.eval(() => { window.__pdfe.setEasy?.(false); return true; }); // the editor and the Library, not the phone's steps
  // debug builds draw the native frame (the page's own bars, menus and dialogs are mirrored under it) unless built
  // with -PsealworksFrame=false
  const frameOn = await c.eval(() => document.documentElement.classList.contains("native-shell"));
  check(`native frame ${frameOn ? "on" : "off"}`, true);

  // a six-page document, opened in the editor
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  for (let k = 1; k <= 6; k++) doc.addPage([595.28, 841.89]).drawText(`PAGE ${k}`, { x: 72, y: 760, size: 28, font, color: rgb(0.1, 0.1, 0.1) });
  const b64 = Buffer.from(await doc.save()).toString("base64");
  await c.eval(async (b) => { const bytes = Uint8Array.from(atob(b), (ch) => ch.charCodeAt(0)); await window.__pdfe.openPdfBytes(bytes, "six-pages.pdf"); return true; }, b64);
  check("six-page document open", await c.waitFor(() => window.__pdfe.S.pages.length === 6 && window.__pdfe.S.view === "editor"));
  await c.eval(() => { window.__pdfe.setZoom(0.5); document.getElementById("stage").scrollTop = 0; return true; });
  await sleep(600);

  // calibrate: where a screen pixel lands in the page (status bar, density)
  await c.eval(() => { window.__tapAt = null; document.addEventListener("pointerdown", (e) => { window.__tapAt = { x: e.clientX, y: e.clientY }; }, { capture: true, once: true }); return true; });
  const [W, H] = sh("wm size").match(/(\d+)x(\d+)/).slice(1).map(Number);
  touch.tap(W / 2, H / 2); await sleep(400);
  const at = await c.eval(() => window.__tapAt), dpr = await c.eval(() => devicePixelRatio);
  const off = { x: W / 2 - at.x * dpr, y: H / 2 - at.y * dpr };
  const px = (p) => ({ x: p.x * dpr + off.x, y: p.y * dpr + off.y });
  check("calibrated screen ↔ page", at && Math.abs(off.x) < 4, { dpr, off });

  await c.eval(() => { const { S, placeAsset } = window.__pdfe; placeAsset(S.samples[0], 0); return true; });
  await sleep(500);
  shot("01-placed");
  const ov = () => c.eval(() => { const o = window.__pdfe.S.overlays[0], r = document.querySelector(`.ov[data-id="${o.id}"]`).getBoundingClientRect(); return { page: o.page, x: o.x, y: o.y, cx: r.left + r.width / 2, cy: r.top + r.height / 2, w: r.width, h: r.height, sel: window.__pdfe.S.sel === o.id }; });
  let o = await ov();
  check("stamp placed on page 1", o.page === 0, o);

  // what a finger has to hit: the selected item's handles and the mode bar
  touch.tap(px({ x: o.cx, y: o.cy }).x, px({ x: o.cx, y: o.cy }).y); await sleep(500);
  o = await ov();
  check("a tap selects it", o.sel);
  shot("02-selected");
  const targets = await c.eval(() => {
    const hit = (e) => { const r = e.getBoundingClientRect(), b = getComputedStyle(e, "::before"); const inset = b.content !== "none" ? -parseFloat(b.left || "0") : 0; return { w: Math.round(r.width + 2 * Math.max(0, inset)), h: Math.round(r.height + 2 * Math.max(0, inset)) }; };
    const handles = [...document.querySelectorAll(".ov.sel .h")].filter((e) => e.offsetParent).map((e) => ({ k: e.dataset.h, ...hit(e) }));
    const bar = [...document.querySelectorAll("#mode-bar button, #fab-undo, #fab-redo, #btn-done")].filter((e) => e.offsetParent).map((e) => ({ id: e.id || e.className, w: Math.round(e.getBoundingClientRect().width), h: Math.round(e.getBoundingClientRect().height) }));
    return { handles, bar };
  });
  const body = await c.eval(() => { const n = document.querySelector(".ov.sel"), r = n.getBoundingClientRect(); const at = (fx) => { const e = document.elementFromPoint(r.left + r.width * fx, r.top + r.height / 2); return e?.dataset?.h || (e?.closest(".ov") ? "body" : "other"); }; return [at(0.15), at(0.5), at(0.85)]; });
  check("a small stamp is body all along its middle (handles sit past the corners)", body.every((b) => b === "body"), body);
  check("handles are at least 44 CSS px to a finger", targets.handles.length >= 4 && targets.handles.every((h) => h.w >= 44 && h.h >= 44), targets.handles);
  if (frameOn) {
    // the native mode bar's tabs, the floating undo and redo and the top bar's 완료, by the names TalkBack reads
    const L = await c.eval(() => { const t = window.__pdfe.t; return { modes: ["sign", "cover", "pages", "check"].map((m) => t("mode." + m)), undo: t("ed.undo"), redo: t("ed.redo"), done: document.getElementById("btn-done").textContent.trim() }; });
    const ns = uiNodes(), big = (n) => ns.filter((m) => m.clickable && m.l <= n.l && m.r >= n.r && m.t <= n.t && m.b >= n.b).sort((p, q) => (p.b - p.t) - (q.b - q.t))[0] || n;
    const named = (box, names) => within(ns, box).filter((n) => names.includes(n.name)).map((n) => { const k = big(n); return { name: n.name, w: Math.round((k.r - k.l) / dpr), h: Math.round((k.b - k.t) / dpr) }; });
    const bar = [...named("frame-modebar", L.modes), ...named("frame-floating", [L.undo, L.redo]), ...named("frame-topbar", [L.done])];
    check("mode bar, undo/redo and 완료 buttons are at least 44 CSS px tall", bar.length >= 7 && bar.every((b) => b.h >= 44), bar);
  } else check("mode bar, undo/redo and 완료 buttons are at least 44 CSS px tall", targets.bar.length > 0 && targets.bar.every((b) => b.h >= 44), targets.bar);

  // drag into page 2 with a real finger
  const p2 = await c.eval(() => { const r = window.__pdfe.S.pages[1].el.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + 100 }; });
  const from = px({ x: o.cx, y: o.cy }), to = px(p2);
  touch.down(from.x, from.y);
  for (let k = 1; k <= 14; k++) { touch.move(from.x + ((to.x - from.x) * k) / 14, from.y + ((to.y - from.y) * k) / 14); await sleep(16); }
  touch.up(to.x, to.y); await sleep(500);
  o = await ov();
  check("finger drag into the next page", o.page === 1, o);
  check("…and the stamp is under the finger there", Math.abs(o.cx - p2.x) < 10 && Math.abs(o.cy - p2.y) < 10, { o, p2 });

  // drag to a far page: hold at the bottom edge of the document view
  await c.eval(() => { document.querySelector(".ov.sel")?.scrollIntoView({ block: "center" }); return true; }); await sleep(400);
  o = await ov();
  const sb = await c.eval(() => { const r = document.getElementById("stage").getBoundingClientRect(); return { top: r.top, bottom: r.bottom }; });
  const s0 = await c.eval(() => document.getElementById("stage").scrollTop);
  const a = px({ x: o.cx, y: o.cy }), edge = px({ x: o.cx, y: sb.bottom - 10 });
  // with the frame: the quick actions the page posts to it (core.js leaves out a bar the page moved away)
  if (frameOn) await c.eval(() => { if (!window.__selPosts) { const f = window.__nativePost; window.__selPosts = []; window.__nativePost = (n, v) => { if (n === "state") { try { window.__selPosts.push(JSON.parse(v).selBar.length); } catch {} } return f(n, v); }; } return true; });
  touch.down(a.x, a.y);
  for (let k = 1; k <= 14; k++) { touch.move(a.x, a.y + ((edge.y - a.y) * k) / 14); await sleep(16); }
  const during = await c.eval(() => ({ bar: getComputedStyle(document.getElementById("sel-bar")).opacity, pill: document.getElementById("page-pill").textContent }));
  // with the frame, the native selection bar is what steps aside
  if (frameOn) { await sleep(300); const p = await c.eval(() => window.__selPosts); during.native = p.length && p[p.length - 1] === 0 ? "gone" : `posted ${JSON.stringify(p)}`; }
  check("while dragging: quick actions step aside, the page number shows", during.bar === "0" && (!frameOn || during.native === "gone") && /^\d \/ 6$/.test(during.pill), during);
  let reached = false;
  for (let k = 0; k < 80 && !reached; k++) { touch.move(edge.x, edge.y + (k % 2)); await sleep(80); reached = await c.eval(() => window.__pdfe.S.overlays[0].page >= 4); }
  shot("03-dragging-at-edge");
  const back = px({ x: o.cx, y: sb.bottom - 120 });
  touch.move(back.x, back.y); await sleep(100);
  touch.up(back.x, back.y); await sleep(500);
  const s1 = await c.eval(() => document.getElementById("stage").scrollTop);
  o = await ov();
  check("held at the bottom edge, the view scrolls", s1 - s0 > 600, { s0, s1 });
  check("the stamp reached page 5 or later", reached && o.page >= 3, o);
  check("one undo puts it back", await c.eval(async () => { window.__pdfe.undo(); await new Promise((r) => setTimeout(r, 200)); return window.__pdfe.S.overlays[0].page === 1; }));
  await c.eval(() => { window.__pdfe.redo(); return true; });

  // touch and hold: the item's actions, then Move to page
  await c.eval(() => { document.querySelector(".ov.sel")?.scrollIntoView({ block: "center" }); return true; }); await sleep(400);
  o = await ov();
  const h = px({ x: o.cx, y: o.cy });
  touch.down(h.x, h.y); await sleep(800); touch.up(h.x, h.y); await sleep(500);
  const moveLabel = await c.eval(() => window.__pdfe.t("insp.move"));
  let menu, mv;
  if (frameOn) {
    // the page's menu is a native one: its rows, and the row for Move to page, from the screen
    let rows = [];
    for (let k = 0; k < 6 && !rows.length; k++) { rows = within(uiNodes(), "frame-menu").filter((n) => n.name); if (!rows.length) await sleep(400); }
    const ns = uiNodes(), big = (n) => ns.filter((m) => m.clickable && m.l <= n.l && m.r >= n.r && m.t <= n.t && m.b >= n.b).sort((p, q) => (p.b - p.t) - (q.b - q.t))[0] || n;
    menu = rows.map((n) => { const k = big(n); return { t: n.name, h: Math.round((k.b - k.t) / dpr), x: n.x, y: n.y }; });
    const row = menu.find((m) => m.t === moveLabel);
    mv = row ? { x: row.x, y: row.y } : null;
  } else {
    menu = await c.eval(() => [...document.querySelectorAll("[role=menuitem]")].filter((e) => e.offsetParent).map((e) => ({ t: e.textContent.trim(), h: Math.round(e.getBoundingClientRect().height) })));
    const at = await c.eval((l) => { const e = [...document.querySelectorAll("[role=menuitem]")].find((x) => x.offsetParent && x.textContent.trim() === l); if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; }, moveLabel);
    mv = at && px(at);
  }
  shot("04-item-menu");
  check("touch and hold opens the item's actions, with Move to page", menu.some((m) => m.t === moveLabel), menu.map((m) => m.t));
  check("menu rows are at least 44 CSS px tall", menu.length > 0 && menu.every((m) => m.h >= 44), menu.map((m) => m.h));
  if (mv) touch.tap(mv.x, mv.y);
  await sleep(900);
  shot("05-move-dialog");
  if (frameOn) check("Move to page is a native sheet", uiNodes().some((n) => n.id === "frame-dialog"));
  check("Move to page dialog open", await c.eval(() => document.getElementById("dlg-move").open));
  await c.eval(() => { const i = document.getElementById("move-page"); i.value = "1"; document.getElementById("move-ok").click(); return true; });
  await sleep(700);
  o = await ov();
  check("moved to page 1, kept on screen", o.page === 0 && o.cy > sb.top && o.cy < sb.bottom, o);
  shot("06-moved");
  c.close();
}

main()
  .catch((e) => { console.error(e); check("run", false, e.message); try { shot("failure"); } catch {} })
  .finally(() => {
    try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
    try {
      sh(`rm -f ${DUMP} ${OLD_DUMP}`);
      const left = sh(`ls ${OLD_DUMP} ${DUMP} 2>/dev/null || true`).trim();
      check("the run leaves no screen dump on the phone", !left, left || "none");
    } catch (e) { check("the run leaves no screen dump on the phone", false, e.message); }
    const failed = results.filter((r) => !r).length;
    console.log(`\n${results.length - failed}/${results.length} device touch checks passed; screenshots in test/out/device/`);
    process.exit(failed ? 1 : 0);
  });
