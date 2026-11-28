// Shared bench helpers: paths, the page served offline (like desktop/scripts/build-page.mjs, but in memory),
// headless Chrome for Testing, statistics and RSS sampling. Nothing here touches the network or the real data store.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

export const BENCH = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const RUST = path.resolve(BENCH, "..");
export const ROOT = path.resolve(RUST, "..");
export const DESKTOP = path.join(ROOT, "desktop");
export const WEB = path.join(ROOT, "web");
export const FIX = path.join(BENCH, "fixtures");
export const OUT = path.join(BENCH, "out");

// pdf-lib, pdf.js, Playwright: the exact builds the app pins, from desktop/node_modules (read only)
export const require = createRequire(path.join(DESKTOP, "package.json"));
export const versionOf = (pkg) => JSON.parse(fs.readFileSync(require.resolve(`${pkg}/package.json`), "utf8")).version;

export const sha256 = (b) => createHash("sha256").update(b).digest("hex");
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const argv = process.argv.slice(2);
export const flag = (name, d) => { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : d; };
export const has = (name) => argv.includes(name);

/* ---------- statistics ---------- */
export function stats(xs) {
  const s = [...xs].sort((a, b) => a - b), n = s.length;
  const q = (p) => s[Math.min(n - 1, Math.max(0, Math.ceil(p * n) - 1))]; // nearest rank
  return { n, median: n % 2 ? s[(n - 1) / 2] : (s[n / 2 - 1] + s[n / 2]) / 2, p95: q(0.95), min: s[0], max: s[n - 1], mean: s.reduce((a, b) => a + b, 0) / n };
}

/* ---------- RSS of a process tree (macOS ps, KiB -> MiB) ---------- */
export function procTable() {
  const out = execFileSync("ps", ["-A", "-o", "pid=,ppid=,rss=,command="], { encoding: "utf8", maxBuffer: 64 << 20 });
  return out.split("\n").filter(Boolean).map((l) => {
    const m = /^\s*(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/.exec(l);
    return m && { pid: +m[1], ppid: +m[2], rss: +m[3] / 1024, cmd: m[4] };
  }).filter(Boolean);
}
export function treeOf(rootPid, table = procTable()) {
  const kids = new Map();
  for (const p of table) { if (!kids.has(p.ppid)) kids.set(p.ppid, []); kids.get(p.ppid).push(p); }
  const out = [], todo = table.filter((p) => p.pid === rootPid);
  while (todo.length) { const p = todo.pop(); out.push(p); todo.push(...(kids.get(p.pid) || [])); }
  return out;
}
/** samples the tree every `ms` until stop(); returns peaks of the whole tree and of the busiest renderer */
export function rssSampler(rootPid, ms = 40) {
  let tree = 0, renderer = 0, alive = true;
  const tick = () => {
    if (!alive) return;
    try {
      const t = treeOf(rootPid);
      tree = Math.max(tree, t.reduce((a, p) => a + p.rss, 0));
      renderer = Math.max(renderer, ...t.filter((p) => /--type=renderer/.test(p.cmd)).map((p) => p.rss), 0);
    } catch {}
    if (alive) setTimeout(tick, ms);
  };
  tick();
  return { stop: () => { alive = false; return { treeMiB: tree, rendererMiB: renderer }; } };
}

/* ---------- the page, served offline from 127.0.0.1 ---------- */
const SKELETON_HEAD =
  "<!doctype html><html><head><meta charset=utf8>" +
  '<meta name=viewport content="width=device-width,initial-scale=1,viewport-fit=cover">' +
  "<style>:root{color-scheme:light;padding-top:env(safe-area-inset-top,0px);" +
  "padding-bottom:env(safe-area-inset-bottom,0px)}body{margin:0;" +
  "font:14px/1.4 system-ui,-apple-system,sans-serif}img{max-width:100%}" +
  "[hidden]{display:none!important}</style></head><body>";
const SKELETON_TAIL = "</body></html>";
const sri = (file) => "sha384-" + createHash("sha384").update(fs.readFileSync(file)).digest("base64");
const LIBS = [
  { re: /https:\/\/cdnjs\.cloudflare\.com\/ajax\/libs\/pdf\.js\/([\d.]+)\/pdf\.min\.js/, pkg: "pdfjs-dist", file: "build/pdf.min.js", out: "lib/pdf.min.js" },
  { re: /https:\/\/cdnjs\.cloudflare\.com\/ajax\/libs\/pdf-lib\/([\d.]+)\/pdf-lib\.min\.js/, pkg: "pdf-lib", file: "dist/pdf-lib.min.js", out: "lib/pdf-lib.min.js" },
];
/** web/pdf-editor.html as the desktop app ships it: skeleton, local pdf.js / pdf-lib (SRI-checked), local fonts */
export function appPage() {
  let page = fs.readFileSync(path.join(WEB, "pdf-editor.html"), "utf8");
  const files = {};
  page = page.replace(/<script\b([^>]*)\bsrc="(https:\/\/[^"]+)"([^>]*)><\/script>/g, (tag, _a, src) => {
    const lib = LIBS.find((l) => l.re.test(src));
    if (!lib) throw new Error(`unknown remote script ${src}`);
    const want = lib.re.exec(src)[1], have = versionOf(lib.pkg);
    if (have !== want) throw new Error(`${lib.pkg}@${have} installed, page loads ${want}`);
    const file = path.join(path.dirname(require.resolve(`${lib.pkg}/package.json`)), lib.file);
    const integrity = /integrity="([^"]+)"/.exec(tag)?.[1];
    if (integrity && integrity !== sri(file)) throw new Error(`${lib.pkg} does not match the page's SRI hash`);
    files["/" + lib.out] = file;
    return `<script src="${lib.out}"></script>`;
  });
  page = page.replace(/<link\s+rel="preconnect"\s+href="https:\/\/fonts\.(googleapis|gstatic)\.com"[^>]*>\s*/g, "");
  page = page.replace(/<link\s+rel="stylesheet"\s+href="https:\/\/fonts\.googleapis\.com\/css2\?[^"]+"\s*>/g, '<link rel="stylesheet" href="fonts/fonts.css">');
  return { html: SKELETON_HEAD + page + SKELETON_TAIL, files };
}
const TYPES = { ".html": "text/html; charset=utf-8", ".js": "application/javascript", ".json": "application/json", ".css": "text/css", ".woff2": "font/woff2", ".pdf": "application/pdf", ".png": "image/png", ".csv": "text/csv; charset=utf-8", ".txt": "text/plain" };
/** a static server on 127.0.0.1: "/" the app page, /vendor/pdfjs, /lib, /fonts, /fixtures, plus extra routes */
export async function startServer(extra = {}) {
  const { html, files } = appPage();
  const roots = { "/vendor/pdfjs/": path.join(WEB, "vendor", "pdfjs"), "/fonts/": path.join(DESKTOP, "app", "fonts"), "/fixtures/": FIX, "/out/": OUT };
  const server = http.createServer((req, res) => {
    const u = decodeURIComponent(new URL(req.url, "http://x").pathname);
    const send = (body, type) => { res.writeHead(200, { "content-type": type, "cache-control": "no-store", "content-length": Buffer.byteLength(body) }); res.end(body); };
    try {
      if (u === "/" || u === "/index.html") return send(html, TYPES[".html"]);
      if (extra[u]) { const e = typeof extra[u] === "function" ? extra[u]() : extra[u]; return send(e.body, e.type || TYPES[path.extname(u)] || "application/octet-stream"); }
      if (files[u]) return send(fs.readFileSync(files[u]), TYPES[".js"]);
      for (const [pre, dir] of Object.entries(roots)) {
        if (!u.startsWith(pre)) continue;
        const f = path.resolve(dir, "." + u.slice(pre.length - 1));
        if (!f.startsWith(dir + path.sep) || !fs.existsSync(f)) break;
        return send(fs.readFileSync(f), TYPES[path.extname(f)] || "application/octet-stream");
      }
    } catch (e) { res.writeHead(500); res.end(String(e)); return; }
    res.writeHead(404); res.end("not found");
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const origin = `http://127.0.0.1:${server.address().port}`;
  return { origin, close: () => new Promise((r) => server.close(r)) };
}

/* ---------- headless Chrome for Testing (Playwright's download) ---------- */
export function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const cache = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  for (const d of fs.readdirSync(cache).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse()) {
    for (const arch of ["chrome-mac-arm64", "chrome-mac", "chrome-mac-x64"]) {
      const p = path.join(cache, d, arch, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
      if (fs.existsSync(p)) return p;
    }
  }
  throw new Error("Chrome for Testing not found in ~/Library/Caches/ms-playwright");
}
export function chromeVersion() {
  const app = chromiumPath().replace(/\/Contents\/MacOS\/.*$/, "");
  try { return execFileSync("defaults", ["read", path.join(app, "Contents", "Info.plist"), "CFBundleShortVersionString"], { encoding: "utf8" }).trim(); } catch { return "?"; }
}
/** launches the browser; every request that isn't the local server is aborted (offline) */
export async function launch({ origin, headless = true } = {}) {
  const { chromium } = require("playwright");
  const browser = await chromium.launch({ executablePath: chromiumPath(), headless });
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 860 }, deviceScaleFactor: 1, locale: "ko-KR" });
  await ctx.route("**/*", (route) => {
    const u = route.request().url();
    if ((origin && u.startsWith(origin + "/")) || u.startsWith("data:") || u.startsWith("blob:")) return route.continue();
    return route.abort();
  });
  // the browser process: our child running Chrome for Testing without --type= (renderers, GPU etc. are its children)
  const me = treeOf(process.pid).find((p) => p.pid !== process.pid && p.cmd.includes("Google Chrome for Testing") && !/--type=/.test(p.cmd));
  return { browser, ctx, pid: me?.pid };
}
/** the app page, booted (window.__pdfe present, pdf.js and pdf-lib loaded) */
export async function openApp(ctx, origin) {
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  await page.goto(origin + "/");
  await page.waitForFunction(() => window.__pdfe && window.__pdfeSeal && window.__pdfeForms && window.pdfjsLib && window.PDFLib, null, { timeout: 30000 });
  await page.evaluate(() => window.__pdfe.setLang("ko"));
  await sleep(300);
  return { page, errors };
}
/** bytes out of the page (an expression evaluating to an async fn returning Uint8Array) */
export async function fromPage(page, fnSrc, arg) {
  const s = await page.evaluate(async ([f, a]) => {
    const u8 = await (0, eval)(f)(a); let s = "";
    for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode(...u8.subarray(i, i + 0x8000));
    return btoa(s);
  }, [fnSrc, arg ?? null]);
  return Buffer.from(s, "base64");
}

/** machine description for the results */
export function machine() {
  const cpus = os.cpus();
  let model = cpus[0]?.model || "?";
  try { model = execFileSync("sysctl", ["-n", "machdep.cpu.brand_string"], { encoding: "utf8" }).trim(); } catch {}
  let osv = "?"; try { osv = execFileSync("sw_vers", ["-productVersion"], { encoding: "utf8" }).trim(); } catch {}
  return { cpu: model, cores: cpus.length, memGiB: Math.round(os.totalmem() / 2 ** 30), macos: osv, node: process.version };
}
export function writeJson(file, obj) { fs.mkdirSync(path.dirname(file), { recursive: true }); fs.writeFileSync(file, JSON.stringify(obj, null, 2) + "\n"); }
