// What the app shows while it works on something long (workView, workToast in web/pdf-editor.html): how far it is, by
// the reader's own count of lines (desktop.ocrProgress) or by the time a page takes, what was found, how long still.
//
//   node test/workflows-working.mjs [--port 4790] [--only steps,editor,frame]
//
// The reader is a stand-in in the page; pictures of the waits go to test/out/working/.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { PDFDocument, rgb } from "pdf-lib";
import { startDevServer } from "./support/dev-server.mjs";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), ".."), ROOT = path.resolve(DESKTOP, "..");
const flag = (name, d) => { const i = process.argv.indexOf(name); return i >= 0 ? process.argv[i + 1] : d; };
const PORT = +flag("--port", 4790), ONLY = flag("--only", "").split(",").filter(Boolean), SHOTS = path.join(DESKTOP, "test", "out", "working");
const LOCAL = { "pdf.min.js": path.join(DESKTOP, "node_modules/pdfjs-dist/build/pdf.min.js"), "pdf-lib.min.js": path.join(DESKTOP, "node_modules/pdf-lib/dist/pdf-lib.min.js") };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { ok ? pass++ : fail++; console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : ` (${JSON.stringify(detail)})`}`); };

// pages of grey bars, no text: scans to the app
const doc = await PDFDocument.create();
for (let k = 0; k < 4; k++) { const p = doc.addPage([595, 842]); for (let y = 760; y > 200; y -= 26) p.drawRectangle({ x: 70, y, width: 300 + ((y * 7 + k * 60) % 150), height: 8, color: rgb(0.4, 0.4, 0.45) }); }
const PDF = Buffer.from(await doc.save()).toString("base64");

let opened = 0;
async function open(browser, { android = true, lines = true, reduced = false, easy = true, pageMs = 1500 } = {}) {
  const port = PORT + opened++, home = fs.mkdtempSync(path.join(os.tmpdir(), "sealworks-working-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const srv = await startDevServer({ root: ROOT, port, home });
  const ctx = await browser.newContext({ viewport: android ? { width: 412, height: 915 } : { width: 1360, height: 860 }, isMobile: android, hasTouch: android, locale: "ko-KR", reducedMotion: reduced ? "reduce" : "no-preference" });
  await ctx.route(/^https?:\/\//, (r) => {
    const u = r.request().url(); if (u.startsWith(`http://localhost:${port}/`)) return r.continue();
    const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
    return f ? r.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } }) : r.abort();
  });
  const page = await ctx.newPage(), errors = []; page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(`http://localhost:${port}/?desktop=1&standalone=1&sandboxed=1${android ? "&os=android&mobile=1" : ""}`);
  await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length && window.__pdfeScan, null, { timeout: 20000 });
  await page.evaluate(async ([b64, lines, easy, pageMs]) => {
    const D = window.__pdfe.S.desktop; window.__pdfeSend.OCR.off = false; window.__now = { read: 0, found: 0 };
    D.ocrPage = async (png) => {
      const im = await createImageBitmap(new Blob([png])); if (im.width <= 64) return { engine: "stub", width: 1, height: 1, text: "", boxes: [] };
      await new Promise((r) => setTimeout(r, pageMs * 0.2)); // the page before's count is still up meanwhile
      for (let k = 0; k < 20; k++) { window.__now = { read: k, found: 20 }; await new Promise((r) => setTimeout(r, pageMs * 0.04)); }
      window.__now = { read: 20, found: 20 };
      const text = "주민등록번호 900101-1234567", boxes = [...text].map((_, i) => [200 + i * 30, 400, 230 + i * 30, 400, 230 + i * 30, 450, 200 + i * 30, 450]);
      return { engine: "stub", width: im.width, height: im.height, text, boxes };
    };
    if (lines) D.ocrProgress = async () => window.__now; else delete D.ocrProgress;
    window.__pdfe.setEasy(easy); window.__pdfeScan.sync();
    await window.__pdfe.openPdfBytes(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)), "scan.pdf");
    // what every frame of the wait shows, kept for the checks
    window.__seen = []; const keep = () => { const w = document.querySelector(".working"); if (w) window.__seen.push({ say: w.querySelector(".work-say").textContent, more: w.querySelector(".work-more").textContent, bar: +w.querySelector(".work-bar").getAttribute("aria-valuenow"), pic: !w.querySelector(".work-page").hidden, same: (window.__first ||= w) === w }); setTimeout(keep, 60); }; keep();
  }, [PDF, lines, easy, pageMs]);
  return { page, errors, close: async (name) => { check(`${name}: no errors on the page`, !errors.length, errors); await ctx.close(); srv.kill(); fs.rmSync(home, { recursive: true, force: true }); } };
}
const seen = (P) => P.page.evaluate(() => window.__seen);
const shot = async (P, name) => { fs.mkdirSync(SHOTS, { recursive: true }); await P.page.screenshot({ path: path.join(SHOTS, `${name}.png`) }); };
function story(name, s, { lines, say = (i) => `4쪽 가운데 ${i}쪽` }) {
  const bars = s.map((x) => x.bar).filter((x) => !Number.isNaN(x));
  check(`${name}: the bar never goes back and gets near the end`, bars.every((b, k) => !k || b >= bars[k - 1]) && bars.at(-1) >= 85, bars.at(-1));
  check(`${name}: it moves within a page, not only between pages`, new Set(bars).size >= 7, [...new Set(bars)]);
  check(`${name}: a page starts where the one before ended, not at its own end`, [2, 3, 4].every((i) => (s.find((x) => x.say === say(i))?.bar ?? 99) <= (i - 1) * 25 + 12), [2, 3, 4].map((i) => s.find((x) => x.say === say(i))?.bar));
  check(`${name}: every page is counted`, [1, 2, 3, 4].every((i) => s.some((x) => x.say === say(i))), [...new Set(s.map((x) => x.say))]);
  check(`${name}: the page being read is shown`, s.at(-1).pic);
  check(`${name}: what was found so far is counted`, s.some((x) => /지금까지 3곳 찾음/.test(x.more)), [...new Set(s.map((x) => x.more))]);
  check(`${name}: how long still, after the first page`, s.some((x) => /남음|곧 끝남/.test(x.more)) && !s.some((x) => x.say === say(1) && /남음/.test(x.more)));
  check(`${name}: lines ${lines ? "are" : "aren't"} counted ${lines ? "as the reader tells" : "where the reader can't tell"}`, s.some((x) => /글자 \d+줄 읽음/.test(x.more)) === lines);
  check(`${name}: one view for the whole wait, never drawn again`, s.every((x) => x.same));
}

const PARTS = {
  // the steps on a phone, the reader counting lines; then a stop
  async steps(browser) {
    const P = await open(browser), go = () => P.page.locator("#fl-main .fl-row").filter({ hasText: "번호 가리기" }).tap();
    await go(); await sleep(3400); await shot(P, "steps");
    await P.page.waitForFunction(() => window.__pdfe.FLOW.step === "cover.review", null, { timeout: 15000 });
    story("steps", await seen(P), { lines: true });
    check("steps: nothing asks the reader once the wait is over", await P.page.evaluate(async () => { let n = 0; window.__pdfe.S.desktop.ocrProgress = async () => { n++; return { read: 0, found: 0 }; }; await new Promise((r) => setTimeout(r, 1300)); return n; }) <= 1);
    await P.close("steps");
    const Q = await open(browser);
    await Q.page.locator("#fl-main .fl-row").filter({ hasText: "번호 가리기" }).tap(); await sleep(700); await Q.page.tap("#fl-second");
    check("steps: 그만 찾기 leaves at once", await Q.page.waitForFunction(() => window.__pdfe.FLOW.step === "cover.review", null, { timeout: 1500 }).then(() => true, () => false));
    await Q.close("steps, stopped");
  },
  // find and cover's own dialog on a computer, a reader that can't count (Vision)
  async editor(browser) {
    const P = await open(browser, { android: false, lines: false });
    const run = () => P.page.evaluate(() => { window.__pdfe.setMode("cover"); [...document.querySelectorAll("button")].find((b) => /찾아서 가리기/.test(b.textContent) && b.offsetParent).click(); document.querySelector("#find-go").click(); });
    await run(); await sleep(3400); await shot(P, "editor");
    await P.page.waitForFunction(() => /찾은 곳/.test(document.querySelector("#find-body").textContent), null, { timeout: 15000 });
    story("editor", await seen(P), { lines: false, say: (i) => `스캔한 쪽을 읽는 중 (${i}/4)` });
    await P.close("editor");
  },
  // less motion: nothing travels but the small spinner; and what a native frame gets
  async frame(browser) {
    const P = await open(browser, { reduced: true, easy: false });
    await P.page.evaluate(() => { window.__posts = []; window.__nativePost = (n, v) => window.__posts.push([n, v]); window.__frameConfig = { work: true }; });
    for (const f of ["core.js", "panel.js", "overlays.js"]) await P.page.addScriptTag({ path: path.join(ROOT, "web", "native-frame", f) });
    await P.page.evaluate(() => { window.__pdfe.setMode("cover"); [...document.querySelectorAll("button")].find((b) => /찾아서 가리기/.test(b.textContent) && b.offsetParent).click(); document.querySelector("#find-go").click(); });
    await sleep(2600);
    const m = await P.page.evaluate(() => ({ spin: getComputedStyle(document.querySelector(".working .spinner")).animation, sweep: getComputedStyle(document.querySelector(".work-page"), "::after").display }));
    check("less motion: the light over the page is gone, the small spinner still turns, slowly", /spin/.test(m.spin) && /1\.4s/.test(m.spin) && m.sweep === "none", m);
    const works = await P.page.evaluate(() => window.__posts.filter(([n, v]) => n === "dialog" && v !== "null").flatMap(([, v]) => JSON.parse(v).body.filter((x) => x.t === "work")));
    check("a native frame gets the work as one node: words, how far, the page", works.length > 3 && works.at(-1).num > 0.2 && /읽는 중 \(\d\/4\)/.test(works.at(-1).text) && /^data:image\/jpeg/.test(works.at(-1).src), works.map((w) => [w.text, w.num]).slice(-3));
    await P.page.click("#find-stop", { force: true }).catch(() => P.page.evaluate(() => document.querySelector("#find-stop").click()));
    check("stopped: back at the choices", await P.page.evaluate(() => !!document.querySelector("#find-go")));
    await P.page.evaluate(() => document.querySelector("#dlg-find").close());
    const rows = await P.page.evaluate(async () => {
      window.__frameConfig.toggleAct = true; window.__pdfeSend.openFind(); document.querySelector("#find-go").click();
      for (let k = 0; k < 150 && window.__pdfeSend.FIND.step !== "review"; k++) await new Promise((r) => setTimeout(r, 100));
      await new Promise((r) => setTimeout(r, 400)); const v = JSON.parse(window.__posts.filter(([n, v]) => n === "dialog" && v !== "null").at(-1)[1]).body; document.querySelector("#dlg-find").close();
      return v.filter((x) => x.alt).map((x) => [x.t, x.label, x.hint, x.altLabel]);
    });
    check("a find and its 보기 reach the native frame as one line", rows.length === 4 && rows.every((r) => r[0] === "toggle" && /쪽/.test(r[1]) && /읽어서 찾음/.test(r[2]) && r[3] === "보기"), rows);
    // photos read over the page: one toast, its words and line changing in place
    const toast = await P.page.evaluate(async () => {
      const c = document.createElement("canvas"); c.width = 700; c.height = 900; const g = c.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, 700, 900);
      const u = c.toDataURL("image/jpeg"), scan = { jpeg: u.slice(u.indexOf(",") + 1), w: 700, h: 900 }; window.__pdfe.S.desktop.scanPages = async () => [scan, scan];
      const nodes = new Set(), words = new Set(), at = []; let on = true;
      const watch = (async () => { while (on) { const t = document.querySelector(".toast.work-t"); if (t) { nodes.add(t); words.add(t.querySelector("span").textContent); at.push(+/[\d.]+/.exec(t.querySelector(".work-line i").style.transform)[0]); } await new Promise((r) => setTimeout(r, 40)); } })();
      await window.__pdfeScan.scanWithCamera(); on = false; await watch;
      return { nodes: nodes.size, words: [...words], up: at.every((x, k) => !k || x >= at[k - 1]), far: at.at(-1), left: document.querySelectorAll(".toast.work-t").length };
    }).catch((e) => String(e));
    check("photos: one toast for the whole job, its line only going on, gone at the end", toast.nodes === 1 && toast.words.length === 2 && toast.up && toast.far > 0.7 && toast.left === 0, toast);
    check("photos: a native frame gets how far the toast's work is", await P.page.evaluate(() => window.__posts.some(([n, v]) => n === "toast" && JSON.parse(v).some((t) => t.progress > 0.3))));
    await P.close("frame");
  },
};
const browser = await chromium.launch({ headless: true, executablePath: process.env.PW_CHROMIUM });
for (const [name, run] of Object.entries(PARTS)) if (!ONLY.length || ONLY.includes(name)) try { await run(browser); } catch (e) { check(`${name}: ran to the end`, false, String(e).slice(0, 300)); }
await browser.close();
console.log(`${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
