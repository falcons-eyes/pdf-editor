// Google Play screenshots of the real Android app (2.1): the debug build (com.falconoon.sealworks.dev) on an emulator,
// cleared, then each scene opened from the app's own examples or from documents made up here (no real files) and
// captured full size without the system's bars. docs/tools/play-shots.cjs frames them with captions.
//
//   node scripts/play-shots.mjs --serial emulator-5584 [--lang ko|en] [--only phone-1-scan,...]
//   node scripts/play-shots.mjs --serial <phone> --pkg com.falconoon.sealworks.<suffix> [--display <id>] …
// Writes docs/tools/out/play-<lang>/<scene>.png. It clears the app's data. On an emulator it also sets the night mode
// and the window size, both put back after. On a phone it changes no setting (light mode must be on), takes only the
// phone scenes, and wants a debug build with an id of its own, so nobody's .dev or store app is cleared.
// The made-up documents are printed with Chromium (playwright-core; PW_CHROMIUM names the browser).
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";

const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(MOBILE, "..");
const SDK = process.env.ANDROID_HOME || path.join(os.homedir(), "Library", "Android", "sdk");
const ADB = path.join(SDK, "platform-tools", "adb");
const arg = (k) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : null; };
const SERIAL = arg("--serial");
const STORE = "com.falconoon.sealworks", PKG = arg("--pkg") || `${STORE}.dev`, EMULATOR = !!SERIAL?.startsWith("emulator-");
if (!SERIAL || !PKG.startsWith(STORE + ".") || (!EMULATOR && PKG === `${STORE}.dev`)) {
  console.error("--serial emulator-<port>, or --serial <phone> with --pkg of a debug build of its own (it clears that app's data)"); process.exit(2);
}
const DISPLAY = arg("--display") ? ["-d", arg("--display")] : [];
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

// a PNG of rows [from, to) of a raw RGBA_8888 screencap (a 16-byte header: width, height, format, colour space). On a
// phone the last EDGE columns repeat the one before them: Samsung draws its edge panel's handle there, over every app.
const EDGE = EMULATOR ? 0 : 18;
const pngBetween = (raw, from, to) => {
  const w = raw.readUInt32LE(0), h = raw.readUInt32LE(4), fmt = raw.readUInt32LE(8);
  if (fmt !== 1) throw new Error(`screencap format ${fmt}, not RGBA_8888`);
  const rows = (to || h) - from, body = Buffer.alloc(rows * (w * 4 + 1));
  for (let y = 0; y < rows; y++) {
    const at = y * (w * 4 + 1) + 1, src = 16 + (from + y) * w * 4;
    raw.copy(body, at, src, src + w * 4);
    for (let x = w - EDGE; x < w; x++) raw.copy(body, at + x * 4, src + (w - EDGE - 1) * 4, src + (w - EDGE) * 4);
  }
  const chunk = (type, data) => { const len = Buffer.alloc(4), t = Buffer.from(type), crc = Buffer.alloc(4);
    len.writeUInt32BE(data.length); crc.writeUInt32BE(zlib.crc32(Buffer.concat([t, data]))); return Buffer.concat([len, t, data, crc]); };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(rows, 4); ihdr[8] = 8; ihdr[9] = 6;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(body)), chunk("IEND", Buffer.alloc(0))]);
};
const statusBar = () => +(/type=statusBars frame=\[0,0\]\[\d+,(\d+)\]/.exec(sh("dumpsys window"))?.[1] || 0);
// a phone with the three buttons: their bar is left out too, and so is a tablet's taskbar
const navBar = (kind) => (EMULATOR && kind !== "tablet" ? 0 : +(/type=navigationBars frame=\[0,(\d+)\]\[\d+,\d+\]/.exec(sh("dumpsys window"))?.[1] || 0));
let OUT = "";
const shot = async (name, settle = 1400) => {
  await sleep(settle);
  const cap = execFileSync(ADB, ["-s", SERIAL, "exec-out", "screencap", ...DISPLAY], { maxBuffer: 64 << 20 });
  fs.writeFileSync(path.join(OUT, `${name}.png`), pngBetween(cap, statusBar(), navBar(name.split("-")[0])));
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
  await easy(c, false); // the editor's scenes; the steps' scenes turn them on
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

// ---------- the made-up documents ----------
const DOC_CSS = `@page{size:A4;margin:0}*{box-sizing:border-box}body{margin:0;font:16px/1.8 Helvetica,AppleGothic,"Noto Sans KR",sans-serif;color:#1b1d24;background:#fff}
.p{width:794px;height:1122px;padding:76px 78px;break-after:page;background:#fff}.p:last-child{break-after:auto}
h1{font-size:32px;text-align:center;margin:0 0 34px}h2{font-size:18px;margin:22px 0 4px}p{margin:0 0 6px}
table{width:100%;border-collapse:collapse;margin:0 0 20px}td{border:1px solid #555;padding:10px 13px}td:first-child{width:29%;background:#f0f2f6}.s{margin-top:40px;font-size:18px;line-height:2.8}`;
const rows = (r) => `<table>${r.map(([a, b]) => `<tr><td>${a}</td><td>${b}</td></tr>`).join("")}</table>`;
const terms = (l) => l.map(([h, b]) => `<h2>${h}</h2><p>${b}</p>`).join("");
const DOCS = {
  ko: {
    deal: ["용역계약서", `<div class=p><h1>용역 계약서</h1><p>의뢰인 한빛상사와 작업자 홍길동은 아래와 같이 계약합니다.</p>${terms([["제1조 (작업 내용)", "작업자는 의뢰인의 제품 안내서 디자인을 맡아 완성한다."], ["제2조 (기간)", "2027년 1월 4일부터 2027년 2월 26일까지로 한다."], ["제3조 (대금)", "작업 대금은 3,000,000원으로 한다."], ["제4조 (수정)", "수정은 두 번까지 대금에 포함한다."], ["제5조 (권리)", "완성본을 쓸 권리는 의뢰인에게 있다."]])}<p style="margin-top:30px">2026년 12월 22일</p><div class=s>작업자 서명: ____________________</div></div>`],
    form: ["입주 신청서", `<div class=p><h1>입주 신청서</h1>${rows([["신청인", "홍길동"], ["주민등록번호", "900101-1234567"], ["함께 살 사람", "김하늘"], ["주민등록번호", "920202-2345678"], ["연락처", "010-0000-0000"], ["희망 호실", "새솔빌라 201호"], ["입주 희망일", "2027년 1월 15일"]])}${terms([["신청 내용", "위 호실에 입주하기를 신청하며, 적은 내용이 사실과 다르지 않음을 확인합니다."], ["제출 서류", "신분증 사본 1부, 재직증명서 1부"]])}</div>`],
  },
  en: {
    deal: ["Service agreement", `<div class=p><h1>Service agreement</h1><p>This agreement is between Brightline Goods (the client) and Jordan Lee (the designer).</p>${terms([["1. The work", "The designer creates and delivers a product guide for the client."], ["2. Dates", "From January 4 to February 26, 2027."], ["3. Payment", "The fee is $3,000, paid within 14 days of delivery."], ["4. Changes", "Two rounds of changes are included."], ["5. Rights", "The client may use the finished work."]])}<p style="margin-top:30px">December 22, 2026</p><div class=s>Signature: ______________________________</div></div>`],
    form: ["Payment form", `<div class=p><h1>Payment authorization</h1>${rows([["Name", "Jordan Lee"], ["Card number", "4242 4242 4242 4242"], ["Second card", "5555 5555 5555 4444"], ["Phone", "555-0100"], ["Amount", "$480.00"], ["Date", "January 15, 2027"]])}${terms([["Authorization", "I authorize Northwind Studio to charge the card above once, for the amount shown."], ["What it is for", "Deposit for the room at 48 Maple Street, held until the move-in date."]])}</div>`],
  },
};
let made = null; // { ko: { deal, form: base64 PDF, photo: a JPEG of the agreement lying on a desk } , en }
async function makeDocs() {
  const { chromium } = createRequire(path.join(MOBILE, "package.json"))("playwright-core");
  const browser = await chromium.launch(process.env.PW_CHROMIUM ? { executablePath: process.env.PW_CHROMIUM } : {});
  made = {};
  try {
    for (const lang of LANGS) {
      const page = await browser.newPage({ viewport: { width: 794, height: 1122 }, deviceScaleFactor: 2 }), m = (made[lang] = {});
      for (const k of ["deal", "form"]) {
        await page.setContent(`<!doctype html><meta charset=utf-8><style>${DOC_CSS}</style>${DOCS[lang][k][1]}`);
        m[k] = (await page.pdf({ preferCSSPageSize: true, printBackground: true })).toString("base64");
        if (k === "deal") m.sheet = "data:image/png;base64," + (await page.screenshot()).toString("base64");
      }
      await page.close();
      // a page of its own: a screenshot right after a change of size can come out as repeated tiles
      const desk = await browser.newPage({ viewport: { width: 1200, height: 1600 }, deviceScaleFactor: 2 });
      await desk.setContent(`<!doctype html><style>body{margin:0;width:1200px;height:1600px;overflow:hidden;perspective:2600px;background:radial-gradient(90% 70% at 25% 10%,rgba(255,240,215,.35),transparent 60%),repeating-linear-gradient(91deg,rgba(60,34,16,.12) 0 3px,transparent 3px 14px,rgba(60,34,16,.07) 14px 17px,transparent 17px 34px),linear-gradient(94deg,#8d6a49,#7d5b3c 45%,#896645)}
img{position:absolute;left:170px;top:190px;width:860px;transform:rotateX(16deg) rotateZ(-4deg);box-shadow:0 14px 30px rgba(20,10,0,.5)}</style><img src="${m.sheet}">`);
      await desk.evaluate(() => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))));
      m.photo = await desk.screenshot({ type: "jpeg", quality: 92 });
      await desk.close();
    }
  } finally { await browser.close(); }
}
// a made-up document opened as if it came from another app: the steps ask what to do with it
async function openMade(c, lang, k) {
  await c.eval(async (b, n) => { await window.__pdfe.openPdfBytes(Uint8Array.from(atob(b), (x) => x.charCodeAt(0)), n); return true; }, made[lang][k], DOCS[lang][k][0] + ".pdf");
  if (!(await c.waitFor(() => window.__pdfe.FLOW.step === "next" && window.__pdfe.FLOW.d.looked && !window.__pdfe.FLOW.busy, 20_000))) throw new Error(`${k}: the steps never asked`);
}
const step = async (c, s) => { if (!(await c.waitFor((x) => { const F = window.__pdfe.FLOW; return F.step === x && !F.busy && !F.acting; }, 20_000, s))) throw new Error(`never at ${s}, at ${await c.eval(() => window.__pdfe.FLOW.step)}`); };
const next = (c) => c.eval(() => { document.querySelector("#fl-cta").click(); return true; });
const easy = (c, on) => c.eval((v) => { window.__pdfe.setEasy(v); return true; }, on);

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
  // the scan's check screen: a photo of the agreement on a desk, found and flattened by the app itself
  "1-scan": async (c, lang) => {
    const tmp = path.join(os.tmpdir(), "sealworks-play-photo.jpg"), far = "/data/local/tmp/sw-play-photo.jpg";
    fs.writeFileSync(tmp, made[lang].photo); adb("push", tmp, far); fs.rmSync(tmp);
    sh(`cat ${far} | run-as ${PKG} sh -c 'mkdir -p files/test-docs; cat > files/test-docs/photo.jpg'; rm ${far}`);
    await c.eval(async () => { window.__pdfe.showHome(); await window.__sealworksTest.Scan.testHook({ photos: ["photo.jpg"] });
      window.claude.use("desktop").then((d) => d.scanPages()).catch(() => {}); return true; });
    await sleep(3500); tap(await waitNode((n) => n.id === "scan-done", "완료 on the camera screen"));
    await waitNode((n) => n.id === "scan-use", "the check screen"); await sleep(2500);
  },
  // the steps' first screen
  "2-steps": async (c) => { await easy(c, true); await c.eval(() => { window.__pdfe.showHome(); return true; }); await step(c, "home"); },
  // a kept signature, already on the place to sign
  "3-sign": async (c, lang) => {
    await easy(c, true);
    await c.eval(async (name) => {
      const P = window.__pdfe, k = document.createElement("canvas"); k.width = 560; k.height = 200; const g = k.getContext("2d");
      g.fillStyle = "#1d3fb8"; g.font = `${name.length > 4 ? 110 : 130}px "Nanum Pen Script"`; await document.fonts.load(g.font, name); g.textBaseline = "middle"; g.fillText(name, 30, 95);
      await P.addToLibrary(await P.makeAssetFromSource(k.toDataURL(), { kind: "draw", name: "sig" })); return true;
    }, lang === "ko" ? "홍길동" : "Jordan Lee");
    await openMade(c, lang, "deal"); await next(c); await step(c, "sign.pick");
    await c.eval(() => { document.querySelector(".fl-tile").click(); return true; }); await step(c, "sign.place");
  },
  // the number found in a form, shown covered
  "4-cover": async (c, lang) => { await easy(c, true); await openMade(c, lang, "form"); await next(c); await step(c, "cover.review"); await sleep(800); },
  // the lease, page 2: the signatures and stamps, and the 간인 on the page's left edge (en: initials)
  "5-ganin": async (c, lang, kind) => {
    await example(c, "lease", lang);
    await look(c, 1, 0.5, 0.6, kind === "phone" ? null : 1.15);
    await c.eval(() => { document.querySelector(".stage").scrollLeft = 0; return true; });
    await tidy(c);
  },
  // the ID copy in 가리기: the copy-for-one-use bar, the cover box over the number, the pattern
  "6-idcopy": async (c, lang, kind) => {
    await example(c, "idcopy", lang, "cover");
    await look(c, 0, 0.5, 0.36, kind === "phone" ? null : 1.1);
    await c.eval(() => { document.querySelector(".stage").scrollTop = 0; return true; });
    await tidy(c);
  },
  // the receipts: four photos on one page
  "7-receipts": async (c, lang, kind) => {
    await example(c, "receipts", lang, "pages");
    await look(c, 1, 0.5, 0.5, kind === "phone" ? null : 1.0);
    await tidy(c);
  },
  // Verify seal on the sealed agreement: "Seal intact"
  "8-verify": async (c, lang) => {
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

const TABLET = ["5-ganin", "6-idcopy", "7-receipts"]; // the wide layout has no steps

async function main() {
  await makeDocs();
  const night = sh("cmd uimode night"), size0 = /Override size: (\d+x\d+)/.exec(sh("wm size"))?.[1], dens0 = /Override density: (\d+)/.exec(sh("wm density"))?.[1];
  if (!EMULATOR && /yes/.test(night)) throw new Error("the phone is in dark mode: the listing's pictures are light");
  const restore = () => {
    if (EMULATOR) for (const cmd of [size0 ? `wm size ${size0}` : "wm size reset", dens0 ? `wm density ${dens0}` : "wm density reset", `cmd uimode night ${/yes/.test(night) ? "yes" : "no"}`])
      try { sh(cmd); } catch {}
    try { sh(`rm -f ${DUMP}`); } catch {}
    try { execFileSync(ADB, ["-s", SERIAL, "forward", "--remove", `tcp:${CDP_PORT}`], { stdio: "ignore" }); } catch {}
  };
  process.once("SIGINT", () => { restore(); process.exit(130); });
  try {
    if (EMULATOR) sh("cmd uimode night no");
    for (const lang of LANGS) {
      OUT = path.join(ROOT, "docs", "tools", "out", `play-${lang}`); fs.mkdirSync(OUT, { recursive: true });
      for (const [kind, size, dens] of [["phone", null, null], ...(EMULATOR ? [["tablet", "1600x2560", "320"]] : [])]) {
        const names = Object.keys(SCENES).filter((s) => kind === "phone" || TABLET.includes(s)).map((s) => `${kind}-${s}`).filter((n) => !ONLY || ONLY.has(n));
        if (!names.length) continue;
        if (EMULATOR) { sh(size ? `wm size ${size}` : "wm size reset"); sh(dens ? `wm density ${dens}` : "wm density reset"); await sleep(1500); }
        for (const name of names) {
          const c = await fresh(lang);
          try { await SCENES[name.slice(kind.length + 1)](c, lang, kind); await clearToasts(c); await shot(name); } finally { c.close(); }
        }
      }
    }
  } finally { restore(); }
}
main().catch((e) => { console.error(e); process.exit(1); });
