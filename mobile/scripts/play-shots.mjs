// Google Play screenshots of the real Android app (2.0, the native frame): the debug build (com.falconoon.sealworks.dev)
// on an emulator, cleared, then each scene opened from the app's own example documents (no real files) and captured
// full size with the status bar cropped off. docs/tools/play-shots.cjs --native frames them with captions.
//
//   node scripts/play-shots.mjs --serial emulator-5584 [--lang ko|en] [--only phone-1-ganin,...]
// Writes docs/tools/out/play-<lang>/<scene>.png. An emulator only: it clears the debug app's data and sets the night
// mode and the window size, both put back after.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(MOBILE, "..");
const SDK = process.env.ANDROID_HOME || path.join(os.homedir(), "Library", "Android", "sdk");
const ADB = path.join(SDK, "platform-tools", "adb");
const PKG = "com.falconoon.sealworks.dev";
const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const SERIAL = arg("--serial");
if (!SERIAL || !SERIAL.startsWith("emulator-")) { console.error("--serial emulator-<port> is required (it clears the debug app's data)"); process.exit(2); }
const LANGS = arg("--lang") ? [arg("--lang")] : ["ko", "en"];
const ONLY = arg("--only") ? new Set(arg("--only").split(",")) : null;
const CDP_PORT = 9336;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const adb = (...a) => execFileSync(ADB, ["-s", SERIAL, ...a], { encoding: "utf8", stdio: ["pipe", "pipe", "pipe"], maxBuffer: 64 << 20 }).trim();
const sh = (cmd) => adb("shell", cmd);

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

const DUMP = "/data/local/tmp/sw-play-ui.xml";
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
const statusBar = () => +(/type=statusBars frame=\[0,0\]\[\d+,(\d+)\]/.exec(sh("dumpsys window"))?.[1] || 0);
let OUT = "";
const shot = async (name, settle = 1400) => {
  await sleep(settle);
  const cap = execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap"], { maxBuffer: 64 << 20 });
  fs.writeFileSync(path.join(OUT, `${name}.png`), pngBelow(cap, statusBar()));
  console.log(`  ${path.relative(ROOT, path.join(OUT, name + ".png"))}`);
};

async function attach() {
  let pid = ""; for (let i = 0; i < 60 && !pid; i++) { try { pid = sh(`pidof ${PKG}`); } catch {} if (!pid) await sleep(250); }
  try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
  adb("forward", `tcp:${CDP_PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  return Cdp.connect(CDP_PORT);
}

// a cleared app on the Library, in [lang]
async function fresh(lang) {
  sh(`am force-stop ${PKG}`);
  sh(`pm clear ${PKG}`);
  sh(`am start -W -n ${PKG}/com.falconoon.sealworks.MainActivity`);
  const c = await attach();
  await c.waitFor(() => !!window.__pdfe?.S && !!window.__sealworksTest, 30_000);
  await c.eval(async () => { await window.__sealworksTest.Files.testHook({ enable: true }); return true; });
  await sleep(2000);
  await setLang(c, lang);
  await c.waitFor(() => window.__pdfe.S.view === "home", 10_000);
  return c;
}
// the page picks its language from the system a moment after it starts: set again until it holds
async function setLang(c, lang) {
  const want = lang === "ko" ? "가리기" : "Cover";
  for (let i = 0; i < 3; i++) {
    await c.eval((l) => { window.__pdfe.setLang(l); return true; }, lang);
    if (await c.waitFor((w) => window.__pdfe.t("mode.cover") === w, 4000, want)) { await sleep(500); return; }
  }
  throw new Error(`the page didn't take ${lang}`);
}
// an example document in the editor, in [mode], no sheet open, nothing selected
async function example(c, id, lang, mode = "sign") {
  await c.eval(async (id, l) => { await window.__pdfe.loadExample(id, l); return true; }, id, lang);
  if (!(await c.waitFor((id) => window.__pdfe.S.doc?.exampleId === id && window.__pdfe.S.view === "editor" && window.__pdfe.S.pages.length > 0, 30_000, id))) throw new Error(`example ${id} didn't open`);
  await sleep(2000);
  await setLang(c, lang);
  await c.eval((m) => { const P = window.__pdfe; P.setMode(m); P.closeSheet?.(false); P.select(null); document.querySelectorAll("#toasts .toast").forEach((t) => t.remove()); return true; }, mode);
  await sleep(900);
}
// zoom to [z] (or to the page width when null) and put page i's point (fx, fy) (fractions of the page) in the middle
const look = (c, i, fx, fy, z = null) => c.eval((i, fx, fy, z) => {
  const P = window.__pdfe, S = P.S, st = document.querySelector(".stage") || document.querySelector("#stage");
  if (z) P.setZoom(z);
  return new Promise((r) => setTimeout(() => {
    const p = S.pages[i].el;
    st.scrollTop = p.offsetTop + p.offsetHeight * fy - st.clientHeight / 2;
    st.scrollLeft = p.offsetLeft + p.offsetWidth * fx - st.clientWidth / 2;
    document.querySelectorAll("#toasts .toast").forEach((t) => t.remove());
    r({ zoom: S.zoom, stage: [st.clientWidth, st.clientHeight] });
  }, 700));
}, i, fx, fy, z);
const clearToasts = (c) => c.eval(() => { document.querySelectorAll("#toasts .toast").forEach((t) => t.remove()); return true; });

// ---------- scenes ----------
// No sign here mode scene: on Android 2.0 the frame keeps its bars over it (see the session notes, 2026-12-15).
// no example banner over the page; the frame's top bar back after the scroll (it hides while the page moves down)
const tidy = async (c) => {
  await c.eval(() => {
    // the "you're looking at an example" bar only (the copy-for-one-use bar has the same class)
    const ex = window.__pdfe.t("sample.bar@a").replace(/\*\*/g, "").slice(0, 12);
    document.querySelectorAll(".sample-bar").forEach((e) => { if (e.textContent.includes(ex)) e.style.display = "none"; });
    window.__pdfe.select(null); document.querySelectorAll("#toasts .toast").forEach((t) => t.remove()); return true;
  });
  await sleep(400);
  // the frame tucks its top bar away while the page scrolls down and brings it back on a move up (6 px or more)
  await c.eval(() => { const st = document.querySelector(".stage"); if (st.scrollTop > 30) st.scrollTop -= 24; return true; });
};
// where an item is: its page and centre as fractions of the page
const itemAt = (c, test) => c.eval((src) => { const S = window.__pdfe.S, f = (0, eval)(src);
  const o = S.overlays.find((o) => f(o, S.assets.get(o.assetId))); if (!o) return null; const p = S.pages[o.page];
  return { i: o.page, fx: (o.x + o.w / 2) / p.w, fy: (o.y + o.h / 2) / p.h }; }, String(test));
const SCENES = {
  // the lease, page 2: the signatures and stamps, and the 간인 on the page's left edge (en: initials)
  "1-ganin": async (c, lang, kind) => {
    await example(c, "lease", lang);
    await look(c, 1, 0.5, 0.6, kind === "phone" ? null : 1.15);
    await c.eval(() => { document.querySelector(".stage").scrollLeft = 0; return true; });
    await tidy(c);
  },
  // the quote with the company stamp
  "2-jikin": async (c, lang, kind) => {
    await example(c, "quote", lang);
    const at = await itemAt(c, (o, a) => a && ["seal", "image"].includes(a.kind)) || await itemAt(c, () => true);
    await look(c, at.i, 0.5, at.fy + 0.12, kind === "phone" ? null : 1.15);
    await tidy(c);
  },
  // the ID copy in 가리기: the copy-for-one-use bar, the cover box over the number, the pattern
  "3-cover": async (c, lang, kind) => {
    await example(c, "idcopy", lang, "cover");
    await look(c, 0, 0.5, 0.36, kind === "phone" ? null : 1.1);
    await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
    await tidy(c);
  },
  // the receipts: four photos on one page
  "4-receipts": async (c, lang, kind) => {
    await example(c, "receipts", lang, "pages");
    await look(c, 1, 0.5, 0.5, kind === "phone" ? null : 1.0);
    await tidy(c);
  },
  // Verify seal on the sealed agreement: "Seal intact"
  "5-verify": async (c, lang) => {
    await example(c, "agreement", lang);
    const r = await c.eval(async (ko) => {
      const d = await window.claude.use("desktop"), name = ko ? "용역계약서_봉인" : "Agreement_sealed";
      await window.__pdfe.openSaveDialog(); await new Promise((r) => setTimeout(r, 400));
      const set = (sel, v) => { const el = document.querySelector(sel); if (!el) return; el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); };
      set("#save-name", name);
      const box = document.querySelector("#save-seal"); if (box && !box.checked) box.click();
      await new Promise((r) => setTimeout(r, 400));
      set("#save-seal-name", ko ? "김하늘" : "Jordan Lee"); set("#save-seal-org", ko ? "주식회사 새솔디자인" : "Saesol Design");
      document.querySelector("#save-ok")?.click();
      for (let i = 0; i < 150; i++) {
        const doc = (await window.__sealworksTest.Files.testHook({ enable: true })).docs.find((x) => x.name === name + ".pdf");
        if (doc) { const p = `/android/${doc.id}/${doc.name}`, st = await d.fs.stat(p).catch(() => null);
          if (st?.size > 0) { await new Promise((r) => setTimeout(r, 600)); const bytes = await d.fs.readFile(p);
            document.querySelectorAll("#toasts .toast").forEach((t) => t.remove());
            await window.__pdfe.openVerify(); await window.__pdfe.verifyBytes(bytes, name + ".pdf");
            return document.querySelector("#v-result .v-status")?.className || "no status"; } }
        await new Promise((r) => setTimeout(r, 200));
      }
      return "never saved";
    }, lang === "ko");
    if (!/\bok\b/.test(r)) throw new Error("verify: " + r);
    await sleep(800);
  },
};

const TABLET = ["1-ganin", "3-cover", "4-receipts"];

async function main() {
  const night = sh("cmd uimode night"), size0 = /Override size: (\d+x\d+)/.exec(sh("wm size"))?.[1], dens0 = /Override density: (\d+)/.exec(sh("wm density"))?.[1];
  const restore = () => {
    for (const cmd of [size0 ? `wm size ${size0}` : "wm size reset", dens0 ? `wm density ${dens0}` : "wm density reset", `cmd uimode night ${/yes/.test(night) ? "yes" : "no"}`, `rm -f ${DUMP}`])
      try { sh(cmd); } catch {}
    try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
  };
  process.once("SIGINT", () => { restore(); process.exit(130); });
  try {
    sh("cmd uimode night no");
    for (const lang of LANGS) {
      OUT = path.join(ROOT, "docs", "tools", "out", `play-${lang}`); fs.mkdirSync(OUT, { recursive: true });
      for (const [kind, size, dens] of [["phone", null, null], ["tablet", "1600x2560", "320"]]) {
        const names = Object.keys(SCENES).filter((s) => kind === "phone" || TABLET.includes(s)).map((s) => `${kind}-${s}`).filter((n) => !ONLY || ONLY.has(n));
        if (!names.length) continue;
        sh(size ? `wm size ${size}` : "wm size reset"); sh(dens ? `wm density ${dens}` : "wm density reset");
        await sleep(1500);
        for (const name of names) {
          const c = await fresh(lang);
          try { await SCENES[name.slice(kind.length + 1)](c, lang, kind); await clearToasts(c); await shot(name); } finally { c.close(); }
        }
      }
    }
  } finally { restore(); }
}
main().catch((e) => { console.error(e); process.exit(1); });
