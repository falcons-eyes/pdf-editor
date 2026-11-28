// Reference outputs of the current app (web/pdf-editor.html, pdf.js + pdf-lib) for sw-pdf's comparison test.
//
//   node rust/crates/sw-pdf/tests/ref/make_ref.mjs [--port 4519]
//
// Makes made-up fixtures (three PDFs with plain, rotated and offset pages; a drawn signature with transparency,
// a red stamp on white paper, a photo-like JPEG; five receipt pictures), opens the page through web/dev_server.py
// in a throwaway home folder (PDFE_DEV_HOME, never the real store, never web/.devhome), places items through the
// page's own state, and saves what `buildPdf` and the page operations produce into rust/fixtures/pdf/ref/, with
// scenarios.json describing each case so the Rust test can make the same edit. Uses Playwright, pdf-lib and
// pdf.js from desktop/node_modules (offline: nothing leaves the machine).
import { spawn } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, "../../../../..");
const DESKTOP = path.join(ROOT, "desktop");
const require = createRequire(path.join(DESKTOP, "package.json"));
const { chromium } = require("playwright");
const { PDFDocument, StandardFonts, rgb, degrees } = require("pdf-lib");
const FIX = path.join(ROOT, "rust", "fixtures", "pdf");
const OUT = path.join(FIX, "ref");
const argv = process.argv.slice(2);
const PORT = +(argv[argv.indexOf("--port") + 1] || 4519);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function textPdf(pages) {
  const doc = await PDFDocument.create(), font = await doc.embedFont(StandardFonts.Helvetica);
  doc.setTitle("Sample lease (made up)");
  for (const p of pages) {
    const pg = doc.addPage(p.size);
    if (p.media) pg.setMediaBox(...p.media);
    if (p.crop) pg.setCropBox(...p.crop);
    if (p.rotate) pg.setRotation(degrees(p.rotate));
    const [x0, y0] = p.media ? [p.media[0], p.media[1]] : [0, 0];
    p.lines.forEach((s, k) => pg.drawText(s, { x: x0 + 60, y: y0 + p.size[1] - 80 - k * 26, size: 15, font, color: rgb(0.1, 0.1, 0.12) }));
  }
  return doc.save();
}

async function makeFixtures() {
  fs.mkdirSync(OUT, { recursive: true });
  fs.writeFileSync(path.join(FIX, "mixed.pdf"), await textPdf([
    { size: [595.28, 841.89], lines: ["LEASE AGREEMENT (sample)", "Between Jordan Lee and Northwind Rentals", "Unit 4B, 12 Example Street"] },
    { size: [612, 792], crop: [36, 36, 540, 720], rotate: 90, lines: ["PAGE TWO turned a quarter", "Deposit 1,000 (made up)"] },
    { size: [842, 595], media: [20, 30, 842, 595], rotate: 270, lines: ["PAGE THREE offset media box", "Signed in Seoul"] },
  ]));
  // a document that already has an XMP packet (other properties, and an old reservation to be replaced)
  {
    const { PDFName } = require("pdf-lib");
    const doc = await PDFDocument.load(await textPdf([{ size: [595.28, 841.89], lines: ["WITH METADATA (sample)"] }]));
    const xmp = `<?xpacket begin="\ufeff" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="Sample 1.0">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:tdm="http://www.w3.org/ns/tdmrep/" xmp:CreatorTool="Sample Writer &amp; Co" tdm:reservation="0">
   <xmp:CreateDate>2026-01-02T10:00:00Z</xmp:CreateDate>
   <tdm:policy>https://example.invalid/policy</tdm:policy>
  </rdf:Description>
  <rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/">
   <dc:title><rdf:Alt><rdf:li xml:lang="x-default">Sample lease</rdf:li></rdf:Alt></dc:title>
   <dc:rights><rdf:Alt><rdf:li xml:lang="x-default">old rights</rdf:li></rdf:Alt></dc:rights>
   <dc:creator><rdf:Seq><rdf:li>Jordan Lee</rdf:li></rdf:Seq></dc:creator>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
<?xpacket end="w"?>`;
    const st = doc.context.stream(new TextEncoder().encode(xmp), { Type: "Metadata", Subtype: "XML" });
    doc.catalog.set(PDFName.of("Metadata"), doc.context.register(st));
    fs.writeFileSync(path.join(FIX, "xmp.pdf"), await doc.save());
  }
  fs.writeFileSync(path.join(FIX, "extra.pdf"), await textPdf([
    { size: [595.28, 841.89], lines: ["EXTRA ONE"] },
    { size: [841.89, 595.28], lines: ["EXTRA TWO landscape"] },
  ]));
}

async function startServer(home) {
  const srv = spawn("python3", [path.join(ROOT, "web", "dev_server.py"), String(PORT)], { env: { ...process.env, PDFE_DEV_HOME: home }, stdio: ["ignore", "pipe", "pipe"] });
  let out = ""; srv.stdout.on("data", (d) => { out += d; }); srv.stderr.on("data", (d) => { out += d; });
  for (let i = 0; i < 80; i++) {
    try { const r = await fetch(`http://localhost:${PORT}/`); if (r.ok) return srv; } catch {}
    await sleep(150);
  }
  srv.kill(); throw new Error(`dev server did not start: ${out}`);
}
const LOCAL = {
  "pdf.min.js": path.join(DESKTOP, "node_modules", "pdfjs-dist", "build", "pdf.min.js"),
  "pdf-lib.min.js": path.join(DESKTOP, "node_modules", "pdf-lib", "dist", "pdf-lib.min.js"),
};
function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const base = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  try {
    for (const d of fs.readdirSync(base).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse()) {
      for (const sub of fs.readdirSync(path.join(base, d))) {
        const p = path.join(base, d, sub, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
        if (fs.existsSync(p)) return p;
      }
    }
  } catch {}
  return undefined;
}

async function main() {
  await makeFixtures();
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "swpdf-ref-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "");
  for (const d of ["Documents", "Pictures", "Downloads", "Desktop"]) fs.mkdirSync(path.join(home, d));
  const srv = await startServer(home);
  const browser = await chromium.launch({ executablePath: chromiumPath() });
  try {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, locale: "en-US" });
    await ctx.route(/^https?:\/\//, (route) => {
      const u = route.request().url();
      if (u.startsWith(`http://localhost:${PORT}/`)) return route.continue();
      const f = Object.keys(LOCAL).find((k) => u.endsWith("/" + k));
      if (f && /cdnjs\.cloudflare\.com/.test(u)) return route.fulfill({ path: LOCAL[f], contentType: "application/javascript", headers: { "Access-Control-Allow-Origin": "*" } });
      return route.abort();
    });
    const page = await ctx.newPage();
    const errors = [];
    page.on("pageerror", (e) => errors.push(String(e)));
    await page.goto(`http://localhost:${PORT}/?desktop=1&standalone=1`);
    await page.waitForFunction(() => window.__pdfe?.S?.fs && window.__pdfe.S.samples?.length, null, { timeout: 30000 });
    await page.evaluate(() => window.__pdfe.setLang("en"));

    // pictures, drawn on the page's canvas (made up)
    const pics = await page.evaluate(async () => {
      const c = (w, h) => { const e = document.createElement("canvas"); e.width = w; e.height = h; return e; };
      const bytesOf = async (cv, type, q) => new Uint8Array(await (await new Promise((r) => cv.toBlob(r, type, q))).arrayBuffer());
      // a drawn signature: dark strokes on transparency
      const s = c(360, 120), g = s.getContext("2d");
      g.strokeStyle = "#1a1a1a"; g.lineWidth = 7; g.lineCap = "round"; g.lineJoin = "round";
      g.beginPath(); g.moveTo(20, 90); g.bezierCurveTo(60, 10, 90, 10, 110, 80); g.bezierCurveTo(130, 120, 170, 20, 200, 60); g.lineTo(340, 40); g.stroke();
      // a red stamp on white paper (no transparency)
      const t = c(240, 240), h = t.getContext("2d");
      h.fillStyle = "#fbfaf6"; h.fillRect(0, 0, 240, 240); h.strokeStyle = "#c3302a"; h.lineWidth = 14;
      h.beginPath(); h.arc(120, 120, 96, 0, Math.PI * 2); h.stroke(); h.fillStyle = "#c3302a"; h.fillRect(70, 100, 100, 40);
      // a photo-like JPEG
      const p = c(400, 300), k = p.getContext("2d");
      const gr = k.createLinearGradient(0, 0, 400, 300); gr.addColorStop(0, "#3a6ea5"); gr.addColorStop(1, "#e7c27d"); k.fillStyle = gr; k.fillRect(0, 0, 400, 300);
      k.fillStyle = "#2f4f2f"; k.beginPath(); k.moveTo(0, 300); k.lineTo(160, 140); k.lineTo(400, 300); k.fill();
      const receipts = [];
      for (let n = 0; n < 5; n++) {
        const r = c(300 + n * 20, 520 - n * 30), x = r.getContext("2d");
        x.fillStyle = `rgb(${250 - n * 30},240,${(n * 50) % 255})`; x.fillRect(0, 0, r.width, r.height); x.fillStyle = "#222"; x.fillRect(30, 40, r.width - 60, 12);
        receipts.push([...(await bytesOf(r, "image/png"))]);
      }
      return { sign: [...(await bytesOf(s, "image/png"))], stamp: [...(await bytesOf(t, "image/png"))], photo: [...(await bytesOf(p, "image/jpeg", 0.9))], receipts };
    });
    const files = { sign: "sign.png", stamp: "stamp-white.png", photo: "photo.jpg" };
    for (const [k, f] of Object.entries(files)) fs.writeFileSync(path.join(FIX, f), Buffer.from(pics[k]));
    pics.receipts.forEach((b, n) => fs.writeFileSync(path.join(FIX, `receipt${n + 1}.png`), Buffer.from(b)));

    const open = async (file) => {
      const bytes = [...fs.readFileSync(path.join(FIX, file))];
      await page.evaluate(async (b) => {
        const P = window.__pdfe; await P.openPdfBytes(new Uint8Array(b), "mixed.pdf", { quiet: true });
      }, bytes);
      await page.waitForFunction(() => window.__pdfe.S.pages.length > 0 && window.__pdfe.S.view === "editor");
    };
    // the assets, through the page's own analysis (hasAlpha, autoRemoveBg, w, h)
    const setup = async () => page.evaluate(async (pics) => {
      const P = window.__pdfe, S = P.S;
      const url = (arr, mime) => { let s = ""; const u = new Uint8Array(arr); for (let i = 0; i < u.length; i += 0x8000) s += String.fromCharCode(...u.subarray(i, i + 0x8000)); return `data:${mime};base64,${btoa(s)}`; };
      const ids = {};
      for (const [k, kind, mime] of [["sign", "draw", "image/png"], ["stamp", "seal", "image/png"], ["photo", "image", "image/jpeg"]]) {
        const a = await P.makeAssetFromSource(url(pics[k], mime), { kind, name: k });
        a.id = "asset-" + k; S.assets.set(a.id, a); ids[k] = { id: a.id, mime: a.mime, w: a.w, h: a.h, hasAlpha: a.hasAlpha, autoRemoveBg: a.autoRemoveBg, src_same: a.src === url(pics[k], mime), src: a.src };
      }
      return ids;
    }, pics);

    const scenarios = [];
    const buildRef = async (name, opts, list, extra = {}) => {
      await page.evaluate((list) => { window.__pdfe.S.overlays = JSON.parse(JSON.stringify(list)); }, list);
      const bytes = await page.evaluate(async (opts) => [...(await window.__pdfe.buildPdf(opts))], opts);
      fs.writeFileSync(path.join(OUT, name + ".pdf"), Buffer.from(bytes));
      scenarios.push({ name, file: name + ".pdf", items: list, opts, ...extra });
      console.log("ok", name, bytes.length, "bytes");
    };

    await open("mixed.pdf");
    const assets = await setup();
    const sizes = await page.evaluate(() => window.__pdfe.S.pages.map((p) => [p.w, p.h]));
    // the Library's own copy of each picture (a picture without transparency is kept as JPEG)
    for (const a of Object.values(assets)) {
      a.file = a.id + (a.mime === "image/jpeg" ? ".jpg" : ".png");
      fs.writeFileSync(path.join(FIX, a.file), Buffer.from(a.src.split(",")[1], "base64"));
      delete a.src;
    }
    const items = [
      { id: "i1", assetId: "asset-sign", page: 0, x: 60, y: 600, w: 180, h: 60, rot: 0, opacity: 1, fx: { removeBg: false, ink: null } },
      { id: "i2", assetId: "asset-sign", page: 0, x: 300, y: 600, w: 180, h: 60, rot: 345, opacity: 0.8, fx: { removeBg: false, ink: "#1d3fb8" } },
      { id: "i3", assetId: "asset-stamp", page: 0, x: 400, y: 80, w: 100, h: 100, rot: 30, opacity: 0.9, fx: { removeBg: true, ink: null } },
      { id: "i4", assetId: "asset-photo", page: 0, x: 50, y: 80, w: 200, h: 150, rot: 0, opacity: 0.5, fx: { removeBg: false, ink: null } },
      { id: "i5", assetId: "asset-photo", page: 1, x: 100, y: 100, w: 160, h: 120, rot: 10, opacity: 1, fx: { removeBg: false, ink: null } },
      { id: "i6", assetId: "asset-stamp", page: 1, x: 500, y: 300, w: 90, h: 90, rot: 0, opacity: 1, fx: { removeBg: true, ink: "#c62a22" } },
      { id: "i7", assetId: "asset-sign", page: 2, x: 200, y: 700, w: 150, h: 50, rot: 0, opacity: 1, fx: { removeBg: false, ink: null } },
      { id: "i8", assetId: "asset-stamp", page: 2, x: 30, y: 40, w: 120, h: 120, rot: 135, opacity: 0.7, fx: { removeBg: false, ink: null } },
    ];
    // a seal across pages, laid by the page's own ganPieces (ganinSel on a selected stamp)
    const gan = await page.evaluate(async (items) => {
      const P = window.__pdfe, S = P.S;
      S.overlays = JSON.parse(JSON.stringify(items));
      S.overlays.push({ id: "gsrc", assetId: "asset-stamp", page: 0, x: 200, y: 300, w: 100, h: 100, rot: 0, opacity: 0.85, fx: { removeBg: true, ink: null } });
      S.sel = "gsrc"; P.ganinSel();
      return S.overlays.filter((o) => o.gan);
    }, items);
    const all = [...items, ...gan];

    await buildRef("items", {}, all);
    await buildRef("subset", { pages: [2, 0] }, all);
    await buildRef("ai-line", { ai: { notice: true, line: true } }, all, { lang: "en" });
    // Korean: the page takes the document's language from its text; an example knows its own, which stands in here
    await page.evaluate(() => { const d = window.__pdfe.S.doc; d.isSample = true; d.sampleLang = "ko"; });
    await buildRef("ai-ko", { ai: { notice: true, line: true } }, all, { lang: "ko" });
    await page.evaluate(() => { const d = window.__pdfe.S.doc; d.isSample = false; d.sampleLang = null; });
    // a cover box on the second page: that page becomes a picture; its items land on the upright picture page
    const withCover = [...all, { id: "c1", page: 1, x: 80, y: 60, w: 300, h: 40, rot: 0, opacity: 1, fx: { removeBg: false, ink: null }, cover: "black" }];
    await buildRef("cover", {}, withCover);

    // an existing XMP packet: everything else it says stays
    await open("xmp.pdf");
    await setup();
    await buildRef("ai-merge", { ai: { notice: true, line: false } }, [], { lang: "en", fixture: "xmp.pdf" });

    // page operations: the document after each one, and where the items went
    const pageOp = async (name, op, arg) => {
      // the Library keeps the edited copy and would open it in place of the original: forget the edits
      await page.evaluate(() => { for (const d of window.__pdfe.S.docs || []) { delete d.edit; delete d.copy; delete d.copyHash; } });
      await open("mixed.pdf");
      await setup();
      await page.evaluate((list) => { window.__pdfe.S.overlays = JSON.parse(JSON.stringify(list)); }, all);
      const before = await page.evaluate(() => window.__pdfe.S.doc.bytes.length);
      await page.evaluate(async ([op, arg]) => {
        const P = window.__pdfe;
        if (op === "rotate") await P.rotatePage(arg);
        if (op === "move") await P.movePageTo(arg[0], arg[1]);
        if (op === "delete") await P.deletePage(arg);
        if (op === "pdf") await P.addPagesFromPdfBytes(new Uint8Array(arg), "extra.pdf");
        if (op === "images") { P.S.prefs.sheetPer = arg.per; await P.imagesToPages(arg.items); }
      }, [op, arg]);
      await page.waitForFunction(() => !document.querySelector("#pg-list[aria-busy]"));
      await sleep(300);
      const after = await page.evaluate(() => ({ bytes: [...window.__pdfe.S.doc.bytes], items: window.__pdfe.S.overlays, sizes: window.__pdfe.S.pages.map((p) => [p.w, p.h]) }));
      fs.writeFileSync(path.join(OUT, name + ".pdf"), Buffer.from(after.bytes));
      scenarios.push({ name, file: name + ".pdf", op, arg: op === "pdf" ? "extra.pdf" : op === "images" ? { per: arg.per, files: arg.files } : arg, items: all, sizes_before: sizes, items_after: after.items, sizes_after: after.sizes });
      console.log("ok", name, before, "->", after.bytes.length, "bytes");
    };
    await pageOp("op-rotate", "rotate", 1);
    await pageOp("op-move", "move", [0, 2]);
    await pageOp("op-delete", "delete", 1);
    await pageOp("op-pdf", "pdf", [...fs.readFileSync(path.join(FIX, "extra.pdf"))]);
    const recFiles = [1, 2, 3, 4, 5].map((n) => `receipt${n}.png`);
    const recItems = recFiles.map((f) => ({ name: f, src: "data:image/png;base64," + fs.readFileSync(path.join(FIX, f)).toString("base64") }));
    const photoItem = { name: "photo.jpg", src: "data:image/jpeg;base64," + fs.readFileSync(path.join(FIX, "photo.jpg")).toString("base64") };
    await pageOp("op-images1", "images", { per: 1, items: [photoItem], files: ["photo.jpg"] });
    await pageOp("op-images4", "images", { per: 4, items: recItems, files: recFiles });
    // text stamps: the page's renderText and the boxed look, on a canvas with the app's bundled fonts
    // (desktop/app/fonts, served at a made-up origin inside the browser), to compare sw-pdf's rasterizer with
    const fontsDir = path.join(DESKTOP, "app", "fonts");
    if (fs.existsSync(path.join(fontsDir, "fonts.css"))) {
      const fp = await ctx.newPage();
      await fp.route("http://fonts.invalid/**", (route) => {
        const rel = decodeURIComponent(new URL(route.request().url()).pathname).replace(/^\//, "");
        const f = path.join(fontsDir, rel);
        if (!f.startsWith(fontsDir) || !fs.existsSync(f)) return route.abort();
        return route.fulfill({ path: f, contentType: f.endsWith(".css") ? "text/css" : "font/woff2" });
      });
      await fp.route("http://stamp.invalid/", (route) => route.fulfill({ contentType: "text/html", body: '<!doctype html><link rel="stylesheet" href="http://fonts.invalid/fonts.css"><body></body>' }));
      await fp.goto("http://stamp.invalid/");
      const cases = [
        ["date-sans", "2026. 11. 28.", "sans", "#1d3fb8"],
        ["name-pen", "홍길동 Jordan", "pen", "#111318"],
        ["word-serif", "확인필", "serif", "#c62a22"],
        ["en-sans", "Nov 28, 2026", "sans", "#111318"],
      ];
      const stamps = await fp.evaluate(async (cases) => {
        const FONTS = { sans: '600 120px "IBM Plex Sans KR", "Apple SD Gothic Neo", sans-serif', pen: '120px "Nanum Pen Script", cursive', serif: '800 120px "Nanum Myeongjo", serif' };
        const canvasOf = (w, h) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return c; };
        const out = [];
        for (const [name, text, font, color] of cases) {
          // renderText, as in web/pdf-editor.html
          try { await document.fonts.load(FONTS[font], text); } catch {}
          const m = canvasOf(4, 4).getContext("2d"); m.font = FONTS[font];
          const mt = m.measureText(text);
          const asc = Math.ceil(mt.actualBoundingBoxAscent || 100), desc = Math.ceil(mt.actualBoundingBoxDescent || 30);
          const p = 14, w = Math.ceil(mt.width) + p * 2, h = asc + desc + p * 2;
          const c = canvasOf(w, h); const g = c.getContext("2d");
          g.font = FONTS[font]; g.fillStyle = color; g.textBaseline = "alphabetic"; g.fillText(text, p, p + asc);
          const png = new Uint8Array(await (await new Promise((r) => c.toBlob(r, "image/png"))).arrayBuffer());
          out.push({ name, text, font, color, w, h, width: mt.width, asc: mt.actualBoundingBoxAscent, desc: mt.actualBoundingBoxDescent, png: [...png] });
        }
        return out;
      }, cases);
      for (const st of stamps) { fs.writeFileSync(path.join(OUT, `stamp-${st.name}.png`), Buffer.from(st.png)); delete st.png; }
      fs.writeFileSync(path.join(OUT, "stamps.json"), JSON.stringify(stamps, null, 1));
      console.log("ok stamps", stamps.map((s) => `${s.name} ${s.w}x${s.h}`).join(", "));
      await fp.close();
    }
    console.log("errors:", errors);
    fs.writeFileSync(path.join(OUT, "scenarios.json"), JSON.stringify({ assets, sizes, scenarios }, null, 1));
  } finally {
    await browser.close();
    srv.kill();
    fs.rmSync(home, { recursive: true, force: true });
  }
}
main().catch((e) => { console.error(e); process.exit(1); });
