// The native frame's screenshot set (phase 4): the debug app (com.falconoon.sealworks.dev, frame on) cleared, then the
// spike's nine scenes in light and dark, at the phone's size and at the Flip4 cover screen's (260×512dp), each captured
// once the frame shows it. The status bar is cropped off and the picture halved (sips), as the spike's were. Only the
// app's own example document is ever opened.
//
//   node test/frame-shots.mjs --serial emulator-5584 [--out dir]      (default dir: screenshots/frame)
// An emulator only: it clears the debug app's data and sets the night mode and the window size, both put back after.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SDK = process.env.ANDROID_HOME || path.join(os.homedir(), "Library", "Android", "sdk");
const ADB = path.join(SDK, "platform-tools", "adb");
const PKG = "com.falconoon.sealworks.dev";
const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const SERIAL = arg("--serial");
if (!SERIAL || !SERIAL.startsWith("emulator-")) { console.error("--serial emulator-<port> is required (it clears the debug app's data)"); process.exit(2); }
const OUT = path.resolve(arg("--out") || path.join(MOBILE, "screenshots", "frame"));
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "frame-shots-"));
const CDP_PORT = 9335;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const adb = (...a) => execFileSync(ADB, ["-s", SERIAL, ...a], { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], maxBuffer: 64 << 20 }).trim();
const sh = (cmd) => adb("shell", cmd);
fs.mkdirSync(OUT, { recursive: true });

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
    await new Promise((r, j) => { c.ws.onopen = r; c.ws.onerror = j; });
    return c;
  }
  send(method, params = {}) { const id = this.next++; this.ws.send(JSON.stringify({ id, method, params })); return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject })); }
  async eval(fn, ...args) {
    const r = await this.send("Runtime.evaluate", { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error("page: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text));
    return r.result.value;
  }
  async waitFor(fn, ms = 20_000, ...args) { const end = Date.now() + ms; for (;;) { try { if (await this.eval(fn, ...args)) return true; } catch {} if (Date.now() > end) return false; await sleep(200); } }
  close() { try { this.ws.close(); } catch {} }
}

// the screen dump goes to the shell's own folder, not the shared storage
const DUMP = "/data/local/tmp/sw-shots-ui.xml";
// the screen's own controls: [name] is a node's text or content-desc (as TalkBack reads it), [id] the frame's test tag
const uiNodes = () => {
  sh(`uiautomator dump ${DUMP} >/dev/null 2>&1 || true`);
  const xml = adb("exec-out", "cat", DUMP);
  return [...xml.matchAll(/<node [^>]*>/g)].map((m) => {
    const a = (k) => ((new RegExp(` ${k}="([^"]*)"`).exec(m[0]) || [])[1] || "")
      .replace(/&#(x?)([0-9a-f]+);/gi, (_, x, n) => String.fromCodePoint(parseInt(n, x ? 16 : 10)))
      .replace(/&(lt|gt|quot|apos|amp);/g, (_, e) => ({ lt: "<", gt: ">", quot: '"', apos: "'", amp: "&" })[e]);
    const b = /\[(\d+),(\d+)\]\[(\d+),(\d+)\]/.exec(a("bounds")) || [0, 0, 0, 0, 0];
    return { name: a("text") || a("content-desc"), id: a("resource-id"), l: +b[1], t: +b[2], r: +b[3], b: +b[4], x: (+b[1] + +b[3]) >> 1, y: (+b[2] + +b[4]) >> 1 };
  });
};
// waits up to 8s for [pred] on the screen's nodes; returns the node
const waitNode = async (pred, what) => {
  for (let k = 0; k < 16; k++) { const n = uiNodes().find(pred); if (n) return n; await sleep(500); }
  throw new Error(`never showed: ${what}`);
};
const tap = (n) => sh(`input tap ${n.x} ${n.y}`);

// a PNG of rows [from, h) of a raw RGBA_8888 screencap (a 16-byte header: width, height, format, colour space)
const pngBelow = (raw, from) => {
  const w = raw.readUInt32LE(0), h = raw.readUInt32LE(4), fmt = raw.readUInt32LE(8);
  if (fmt !== 1) throw new Error(`screencap format ${fmt}, not RGBA_8888`);
  const rows = h - from, body = Buffer.alloc(rows * (w * 4 + 1));
  for (let y = 0; y < rows; y++) raw.copy(body, y * (w * 4 + 1) + 1, 16 + (from + y) * w * 4, 16 + (from + y + 1) * w * 4);
  const chunk = (type, data) => { const len = Buffer.alloc(4), t = Buffer.from(type), crc = Buffer.alloc(4);
    len.writeUInt32BE(data.length); crc.writeUInt32BE(zlib.crc32(Buffer.concat([t, data]))); return Buffer.concat([len, t, data, crc]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(rows, 4); ihdr[8] = 8; ihdr[9] = 6;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(body)), chunk("IEND", Buffer.alloc(0))]);
};
// the status bar's height at the current window size
const statusBar = () => +(/type=statusBars frame=\[0,0\]\[\d+,(\d+)\]/.exec(sh("dumpsys window"))?.[1] || 0);
let written = 0;
const shot = async (name, settle = 1200) => {
  await sleep(settle); // springs settle
  const raw = path.join(TMP, `${name}.png`), out = path.join(OUT, `${name}.png`);
  const cap = execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap"], { maxBuffer: 64 << 20 });
  fs.writeFileSync(raw, pngBelow(cap, statusBar()));
  execFileSync("sips", ["--resampleWidth", String(Math.round(cap.readUInt32LE(0) / 2)), raw, "--out", out], { stdio: "ignore" });
  written++;
  console.log(`  ${name}`);
};

async function attach() {
  let pid = ""; for (let i = 0; i < 60 && !pid; i++) { try { pid = sh(`pidof ${PKG}`); } catch {} if (!pid) await sleep(250); }
  try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
  adb("forward", `tcp:${CDP_PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  return Cdp.connect(CDP_PORT);
}

// one pass: a cleared app, then the nine scenes; [pre] names them ("" or "cover-screen-"), [theme] light or dark
async function pass(pre, theme) {
  const s = (scene) => `${pre}${scene}-${theme}`;
  sh(`am force-stop ${PKG}`);
  sh(`pm clear ${PKG}`);
  sh(`am start -W -n ${PKG}/com.falconoon.sealworks.MainActivity`);
  const c = await attach();
  try {
    await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 30_000);
    await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: true }); return true; });
    // Korean, as the spike's set: a fresh install picks its language from the system a moment after it starts, so
    // it is set again whenever the page shows another language
    const isKo = () => window.__pdfe.t("mode.cover") === "가리기";
    const ko = async () => { await c.eval((f) => { if (!(0, eval)(f)()) window.__pdfe.setLang("ko"); return true; }, String(isKo));
      if (!(await c.waitFor(isKo, 5000))) throw new Error("the page didn't take Korean"); await sleep(600); };
    await sleep(2000);
    await ko();
    // the Library of a fresh install (an example doesn't stay in it)
    await c.waitFor(() => window.__pdfe.S.view === "home", 10_000);
    await waitNode((n) => n.id === "frame-librarybar", "the Library bar");
    await ko();
    await shot(s("home"));
    // the example document in 서명·도장
    await c.eval(async () => { await window.__pdfe.loadSample(); return true; });
    await c.waitFor(() => window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 20_000);
    await ko();
    await c.eval(() => { const P = window.__pdfe; P.setMode("sign"); document.querySelector(".stage").scrollTop = 0; return true; });
    await waitNode((n) => n.id === "frame-modebar" || n.id === "frame-moderail", "the mode bar");
    await shot(s("editor-sign"));
    // 완료's menu, then 파일로 저장's sheet, then the snackbar after saving
    const done = await c.eval(() => document.getElementById("btn-done").textContent.trim());
    tap(await waitNode((n) => n.name === done, "완료"));
    const menu = await waitNode((n) => n.id === "frame-menu", "완료's menu");
    await shot(s("done-menu"));
    const first = uiNodes().filter((n) => n.name && n.y > menu.t && n.y < menu.b).sort((a, b) => a.y - b.y)[0];
    tap(first);
    await waitNode((n) => n.id === "frame-dialog", "the save sheet");
    await c.waitFor(() => !!document.querySelector("dialog#dlg-save[open]"), 5000);
    await c.eval(() => { const i = document.getElementById("save-name"); i.value = "용역계약서"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; });
    await shot(s("save-sheet"));
    await c.eval(() => { document.getElementById("save-ok").click(); return true; });
    // the page's toast (the frame shows it as a snackbar while it lasts, a few seconds): watched over CDP, which is
    // quicker than a screen dump
    if (!(await c.waitFor(() => !!document.querySelector("#toasts .toast"), 15_000))) throw new Error("never showed: the snackbar (no toast)");
    await shot(s("saved-snackbar"), 700);
    await sleep(5000);
    // the inspector: the newest item selected, then what 조정 does (the page's openSheet("editor", "insp"))
    await c.eval(async () => { const P = window.__pdfe; const a = [...P.S.assets.values()].find((x) => x.sample) || [...P.S.assets.values()][0];
      await P.placeAsset(a.id, 0); await new Promise((r) => setTimeout(r, 300)); P.select(P.S.overlays[P.S.overlays.length - 1].id); P.openSheet("editor", "insp"); return true; });
    await waitNode((n) => n.id === "frame-sheet", "the inspector");
    await shot(s("inspector"));
    await c.eval(() => { window.__pdfe.closeSheet(); window.__pdfe.select(null); return true; });
    await sleep(800);
    // the signature pad with one wave drawn by a finger
    await c.eval(() => { document.querySelector("#ed-side [data-add=draw]").click(); return true; });
    const pad = await waitNode((n) => n.id === "frame-pad", "the signature pad");
    const w = pad.r - pad.l, h = pad.b - pad.t, x0 = pad.l + w * 0.12, y0 = pad.t + h * 0.55;
    sh(`input motionevent DOWN ${Math.round(x0)} ${Math.round(y0)}`);
    for (let k = 1; k <= 40; k++) sh(`input motionevent MOVE ${Math.round(x0 + w * 0.76 * k / 40)} ${Math.round(y0 - Math.sin(k / 40 * Math.PI * 3) * h * 0.22)}`);
    sh(`input motionevent UP ${Math.round(x0 + w * 0.76)} ${Math.round(y0)}`);
    await shot(s("signature-pad"));
    await c.eval(() => { document.getElementById("dlg-draw").close(); return true; });
    await sleep(800);
    // 쪽 정리, with the stamp's dot on its page
    await c.eval(() => { window.__pdfe.openPagesDlg(); return true; });
    const sorter = await waitNode((n) => n.id === "frame-dialog", "쪽 정리");
    await sleep(1200);
    // the cover screen shows the sheet's header only: its list moved up by slow drags (no fling, so each moves it by
    // the drag's length) on the card's margin until the first card's buttons are above the sheet's footer
    if (pre) {
      const del = await c.eval(() => window.__pdfe.t("pages.del", { n: 1 }));
      const x = sorter.l + Math.round((sorter.r - sorter.l) * 0.08), h = sorter.b - sorter.t, y0 = Math.round(sorter.t + h * 0.6);
      for (let k = 0; k < 8; k++) {
        const d = uiNodes().find((n) => n.name === del);
        if (d && d.b < sorter.t + h * 0.62) break;
        sh(`input swipe ${x} ${y0} ${x} ${y0 - Math.round(h * 0.15)} 1200`);
        await sleep(400);
      }
    }
    await shot(s("page-sorter"));
    await c.eval(() => { document.getElementById("dlg-pages").close(); return true; });
    await sleep(800);
    // 가리기 from the native mode bar
    await ko();
    const cover = await c.eval(() => window.__pdfe.t("mode.cover"));
    tap(await waitNode((n) => n.name === cover, "가리기"));
    await c.waitFor(() => window.__pdfe.S.mode === "cover", 5000);
    await shot(s("cover-mode"));
  } finally { c.close(); }
}

// the night mode and the window size as they were, the port forward and the dump gone: once, from main's finally or
// from Ctrl-C / a kill (Node skips finally blocks then)
let restore = () => {};
const onSignal = (sig) => { console.error(`\n${sig}: putting the emulator back`); restore(); process.exit(130); };
process.once("SIGINT", onSignal);
process.once("SIGTERM", onSignal);

async function main() {
  const night = sh("cmd uimode night"), size0 = /Override size: (\d+x\d+)/.exec(sh("wm size"))?.[1];
  let restored = false;
  restore = () => {
    if (restored) return; restored = true;
    for (const cmd of [size0 ? `wm size ${size0}` : "wm size reset", `cmd uimode night ${/yes/.test(night) ? "yes" : /auto/.test(night) ? "auto" : "no"}`, `rm -f ${DUMP}`])
      try { sh(cmd); } catch {}
    try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
    fs.rmSync(TMP, { recursive: true, force: true });
  };
  try {
    for (const [pre, size] of [["", null], ["cover-screen-", "683x1344"]]) {
      sh(size ? `wm size ${size}` : "wm size reset");
      for (const theme of ["light", "dark"]) {
        sh(`cmd uimode night ${theme === "dark" ? "yes" : "no"}`);
        console.log(`${pre || "phone-"}${theme}`);
        await pass(pre, theme);
      }
    }
  } finally { restore(); }
  console.log(`${written} screenshots in ${path.relative(process.cwd(), OUT) || OUT}`);
  if (written !== 36) process.exit(1);
}

main().catch((e) => { console.error(e); process.exit(1); });
