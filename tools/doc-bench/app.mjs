// The app's page (web/pdf-editor.html) in a headless browser, for measuring its own functions on private documents.
// Everything but the local dev server is refused, so no document can leave this computer.
import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

export const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
export const DATA = process.env.DOC_BENCH_DATA || path.join(os.homedir(), "datasets", "docs-private");
const CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
const DESKTOP = path.join(REPO, "desktop");
const require = createRequire(path.join(DESKTOP, "package.json"));
const { startDevServer } = await import(path.join(DESKTOP, "test/support/dev-server.mjs"));
const { easyOff } = await import(path.join(DESKTOP, "test/support/easy.mjs"));

const free = (port) => new Promise((res) => { const s = net.createServer().once("error", () => res(false)).once("listening", () => s.close(() => res(true))).listen(port, "127.0.0.1"); });

/** Start the dev server and a browser. `tab()` opens the app; in it, `docUrl(id)` is a document's bytes. */
export async function openBench() {
  let port = 0;
  for (let p = 4900 + (process.pid % 50); p < 4990 && !port; p++) if (await free(p)) port = p;
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-doc-bench-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for tools/doc-bench\n");
  easyOff(home);
  for (const d of ["Documents", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d), { recursive: true });
  const srv = await startDevServer({ root: REPO, port, home, ready: "/vendor/pdfjs/LICENSE.txt" });
  // the documents, from a server of their own on this computer only (a large one is too much for route.fulfill)
  const docs = http.createServer((q, r) => {
    const m = /^\/(\d\d-[0-9a-f]{10})\.pdf$/.exec(q.url), f = m && path.join(DATA, "files", `${m[1]}.pdf`);
    if (!f || !fs.existsSync(f)) return r.writeHead(404).end();
    r.writeHead(200, { "content-type": "application/pdf", "content-length": fs.statSync(f).size, "access-control-allow-origin": `http://localhost:${port}` });
    fs.createReadStream(f).pipe(r);
  });
  await new Promise((r) => docs.listen(0, "127.0.0.1", r));
  docBase = `http://127.0.0.1:${docs.address().port}`;
  const { chromium } = require("playwright");
  process.on("exit", () => srv.kill());
  const launch = () => chromium.launch({ headless: true, executablePath: process.env.PW_CHROMIUM || (fs.existsSync(CHROME) ? CHROME : undefined) });
  let browser = launch();
  // a document can take the whole browser down: the next tab starts another one
  const alive = async () => { const b = await browser; if (b.isConnected()) return b; if ((await browser) === b) browser = launch(); return browser; };
  const LIBS = { "pdf.min.js": "pdfjs-dist/build/pdf.min.js", "pdf-lib.min.js": "pdf-lib/dist/pdf-lib.min.js" };
  async function tab() {
    const ctx = await (await alive()).newContext({ locale: "ko-KR", viewport: { width: 1280, height: 860 } });
    await ctx.route("**/*", (route) => {
      const u = new URL(route.request().url());
      if (u.origin === `http://localhost:${port}`) {
        return route.continue();
      }
      if (docBase && u.origin === docBase) return route.continue();
      const lib = Object.keys(LIBS).find((k) => u.host === "cdnjs.cloudflare.com" && u.pathname.endsWith("/" + k));
      if (lib) return route.fulfill({ status: 200, contentType: "application/javascript", headers: { "access-control-allow-origin": "*" }, body: fs.readFileSync(path.join(DESKTOP, "node_modules", LIBS[lib])) });
      return route.abort();
    });
    const page = await ctx.newPage();
    try {
      await page.goto(`http://localhost:${port}/?desktop=1&standalone=1`);
      await page.waitForFunction(() => window.__pdfe?.findSignSpots && window.__pdfeSend?.pageText && window.__pdfe.S.fs, null, { timeout: 60000 });
    } catch (e) { await ctx.close().catch(() => {}); throw e; }
    return { page, close: () => ctx.close() };
  }
  return { tab, stop: async () => { await (await browser).close().catch(() => {}); srv.kill(); docs.close(); docs.closeAllConnections(); fs.rmSync(home, { recursive: true, force: true }); } };
}
let docBase = "";
/** Where the app's page fetches a document; call it after openBench(). */
export const docUrl = (id) => `${docBase}/${id}.pdf`;

/** Run `fn(tab, item)` over items on `n` tabs; a tab that dies or takes over `ms` is replaced and the item recorded as failed. */
export async function overDocs(bench, items, fn, { n = 10, ms = 180000 } = {}) {
  let next = 0, done = 0, failed = 0;
  await Promise.all(Array.from({ length: n }, async () => {
    let t = null;
    for (;;) {
      const i = next++; if (i >= items.length) break;
      for (let k = 0; !t; k++) try { t = await bench.tab(); } catch (e) { if (k > 4) throw e; }
      let timer;
      try { await Promise.race([fn(t.page, items[i]), new Promise((_, no) => { timer = setTimeout(() => no(new Error("timeout")), ms); })]); }
      catch (e) { failed++; await fn(null, items[i], String(e?.message || e).split("\n")[0].slice(0, 160)); await t.close().catch(() => {}); t = null; }
      clearTimeout(timer);
      if (++done % 100 === 0) console.log(`${done}/${items.length}, failed ${failed}`);
    }
    await t?.close().catch(() => {});
  }));
  return { done, failed };
}
