// The app's own scan reading (readScan → desktop.ocrPage) answered by reader/ (the bridge's read_image_with), with every
// read kept in $DATA/out/find/ocr/<engine>/ so that a change to the finding code can be scored again without reading.
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { DATA, REPO } from "../app.mjs";

const BIN = process.env.FIND_READER || path.join(REPO, "rust/target/find-agent/release/doc-bench-reader");
export function readers(engine, n) {
  const dir = path.join(process.env.DOC_BENCH_READS || path.join(DATA, "out/find/ocr"), engine); fs.mkdirSync(dir, { recursive: true });
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "find-ocr-")), all = [];
  const start = () => {
    const p = spawn(BIN, [engine], { stdio: ["pipe", "pipe", "ignore"] }), w = { p, busy: false, done: null, buf: "" };
    p.stdout.on("data", (d) => { w.buf += d; const k = w.buf.indexOf("\n"); if (k >= 0) { const l = w.buf.slice(0, k); w.buf = w.buf.slice(k + 1); w.done?.(JSON.parse(l)); } });
    p.on("exit", () => { w.dead = true; w.done?.({ error: "reader ended" }); });
    return w;
  };
  const wait = [], failed = [];
  const get = () => new Promise((res) => { const w = all.find((x) => !x.busy && !x.dead) || (all.filter((x) => !x.dead).length < n ? (all.push(start()), all[all.length - 1]) : null); if (w) { w.busy = true; res(w); } else wait.push(res); });
  const free = (w) => { w.busy = false; if (!wait.length) return; if (w.dead) { get().then(wait.shift()); return; } w.busy = true; wait.shift()(w); };
  const file = (key) => path.join(dir, `${key}.json`);
  return {
    has: (key) => fs.existsSync(file(key)),
    async read(key, b64) {
      if (fs.existsSync(file(key))) return JSON.parse(fs.readFileSync(file(key), "utf8"));
      const png = path.join(tmp, `${key}.png`); fs.writeFileSync(png, Buffer.from(b64, "base64"));
      const w = await get(), t0 = Date.now();
      const v = await new Promise((res) => { w.done = res; w.p.stdin.write(png + "\n"); });
      w.done = null; free(w); fs.rmSync(png, { force: true });
      v.ms = Date.now() - t0;
      if (!v.error) fs.writeFileSync(file(key), JSON.stringify(v)); else if (failed.push(v.error) === 1) console.error(`${engine}: a page was not read: ${v.error}`);
      return v;
    },
    stop() { if (failed.length) { console.error(`${engine}: ${failed.length} pages not read`); process.exitCode = 1; } for (const w of all) w.p.kill(); fs.rmSync(tmp, { recursive: true, force: true }); },
  };
}
/** In the page: open a document, and hand its pages to findInPages or findSignSpots as S.pages has them; with
 *  `scan`, a page answers that it has no text, so the app draws it and reads the picture as it does a scan. */
export const PAGE_LIB = `window.__bench = {
  async open(src, pick, scan) {
    const { openScanDoc } = window.__pdfeSeal, { pageText } = window.__pdfeSend;
    const bytes = src.b64 ? Uint8Array.from(atob(src.b64), (c) => c.charCodeAt(0)) : new Uint8Array(await (await fetch(src.url)).arrayBuffer());
    const pdf = await openScanDoc(bytes), pages = [];
    for (const i of pick || Array.from({ length: Math.min(400, pdf.numPages) }, (_, k) => k)) {
      try {
        let pg = await pdf.getPage(i + 1); const vp = pg.getViewport({ scale: 1 });
        if (scan) { const real = pg, key = src.key + "-" + i; pg = new Proxy(real, { get: (t, k) => k === "getTextContent" ? async () => ({ items: [], styles: {} })
          : k === "render" ? (o) => { window.__bench.key = key; return scan.done.includes(i) ? { promise: Promise.resolve() } : t.render(o); }
          : typeof t[k] === "function" ? t[k].bind(t) : t[k] }); }
        pages.push({ i, pg, vp, w: vp.width, h: vp.height });
      } catch {}
    }
    return { pdf, pages };
  },
  ocr() {
    const S = window.__pdfe.S, b64 = (u8) => { let s = ""; for (let i = 0; i < u8.length; i += 32768) s += String.fromCharCode.apply(null, u8.subarray(i, i + 32768)); return btoa(s); };
    window.__pdfeSend.OCR.off = false;
    S.desktop = Object.assign(Object.create(S.desktop || null), { ocrPage: async (png) => { const v = await window.__benchRead(window.__bench.key, b64(png instanceof Uint8Array ? png : new Uint8Array(await new Response(png).arrayBuffer()))); if (v.error) throw new Error(v.error); return v; } });
  },
};`;
