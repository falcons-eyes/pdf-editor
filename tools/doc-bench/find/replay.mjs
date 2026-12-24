// The app's number finding replayed in node over page texts kept on this Mac, so that a change is scored in seconds.
//   node replay.mjs --side dev --dump            page texts with positions, as the app makes them → $DATA/out/find/ft/ (private)
//   node replay.mjs --side dev [--html f] [--tag t]   findInPages of that page file → found-<side>-<cond>[@t].json, and its time
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import zlib from "node:zlib";
import { DATA, REPO, docUrl, openBench, overDocs } from "../app.mjs";
import { PAGE_LIB, readers } from "./ocr.mjs";
const opt = (k, d) => { const i = process.argv.indexOf(k); return i < 0 ? d : process.argv[i + 1]; };
const side = opt("--side"), OUT = path.join(DATA, "out/find"), FT = path.join(OUT, "ft"), CONDS = opt("--cond", "text,vision,paddle").split(",");
if (!["dev", "held"].includes(side)) throw new Error("--side dev or held");
/** The finding part of a page file, on its own. */
export function finder(html) {
  const T = fs.readFileSync(html, "utf8"), a = T.indexOf("const FIND_KINDS ="), z = T.indexOf("Where to sign (docs/", a), code = T.slice(a, T.lastIndexOf("/* ====", z));
  const box = vm.createContext({ console, performance, setTimeout, DOMException, canvasOf: () => ({ getContext: () => ({ measureText: () => ({ width: 50 }) }) }), clamp: (v, a, b) => Math.max(a, Math.min(b, v)), MIN_PT: 6, uid: () => 0, S: {}, pdfjsLib: {} });
  vm.runInContext(code + "\nthis.API = { FIND_ON, FIND_KINDS, findInText, findSplit, findInPages, PAGE_TEXT, OCR_TEXT };", box);
  return box.API;
}
const DUMP = async ({ src, pick, scan }) => {
  const { pdf, pages } = await window.__bench.open(src, pick, null), out = [], r2 = (v) => Math.round(v * 100) / 100;
  for (const p of pages) {
    if (scan?.[p.i]) { const v = scan[p.i], s = Math.min(300 / 72, 4096 / Math.max(p.w, p.h)); out.push({ i: p.i, w: p.w, h: p.h, ocr: { text: v.text, boxes: v.boxes, s } }); continue; }
    if (scan) continue;
    try { const F = await window.__pdfeSend.pageText(p.pg, p.vp); if (!F.text.trim()) { out.push({ i: p.i, w: p.w, h: p.h, none: 1 }); continue; }
      out.push({ i: p.i, w: p.w, h: p.h, text: F.text, runs: F.runs.map((r) => [r.ox, r.oy, r.dx, r.dy, r.ux, r.uy, r.h].map((v) => Math.round(v * 1e4) / 1e4).concat([r.cum.map(r2)])), map: F.map.map((m) => m && m[0]) }); } catch { out.push({ i: p.i, bad: 1 }); }
  }
  await pdf.loadingTask.destroy(); return out;
};
if (process.argv.includes("--dump")) {
  const split = JSON.parse(fs.readFileSync(path.join(DATA, "split.json"), "utf8")), bench = await openBench(), ready = new WeakSet();
  for (const c of CONDS) {
    const dir = path.join(FT, `${side}-${c}`); fs.mkdirSync(dir, { recursive: true });
    const items = c === "text" ? Object.keys(split).filter((i) => split[i].side === side).map((id) => ({ id })) : Object.entries(JSON.parse(fs.readFileSync(path.join(OUT, `ocr-pages-${side}.json`), "utf8"))).map(([id, pick]) => ({ id, pick }));
    console.log(c, await overDocs(bench, items.filter((i) => !fs.existsSync(path.join(dir, i.id + ".gz"))), async (page, it, err) => {
      if (err) return; if (!ready.has(page)) { ready.add(page); await page.evaluate(PAGE_LIB); }
      const scan = it.pick && Object.fromEntries(it.pick.map((i) => [i, path.join(OUT, "ocr", c, `${it.id}-${i}.json`)]).filter(([, f]) => fs.existsSync(f)).map(([i, f]) => [i, JSON.parse(fs.readFileSync(f, "utf8"))]));
      fs.writeFileSync(path.join(dir, it.id + ".gz"), zlib.gzipSync(JSON.stringify(await page.evaluate(DUMP, { src: { key: it.id, url: docUrl(it.id) }, pick: it.pick, scan }))));
    }, { n: 6, ms: 240000 }));
  }
  await bench.stop(); process.exit(0);
}
if (process.argv[1].endsWith("replay.mjs")) {
  const A = finder(opt("--html", path.join(REPO, "web/pdf-editor.html"))), tag = opt("--tag", "") && "@" + opt("--tag");
  for (const c of CONDS) {
    const dir = path.join(FT, `${side}-${c}`), rows = []; let ms = 0, worst = 0;
    for (const f of fs.readdirSync(dir)) {
      const P = JSON.parse(zlib.gunzipSync(fs.readFileSync(path.join(dir, f)))), pages = [], row = { doc: f.slice(0, -3), read: [], unread: [] };
      for (const p of P) {
        const pg = {}; if (p.bad) { row.unread.push(p.i); continue; }
        if (p.ocr) { const quads = []; Array.from(p.ocr.text).forEach((ch, k) => { const b = Array.isArray(p.ocr.boxes?.[k]) && p.ocr.boxes[k].length === 8 ? p.ocr.boxes[k].map((x) => x / p.ocr.s) : null; for (let u = 0; u < ch.length; u++) quads.push(b); }); A.PAGE_TEXT.set(pg, { text: "", map: [], runs: [] }); A.OCR_TEXT.set(pg, { text: p.ocr.text, ocr: { quads } }); row.read.push(p.i); }
        else if (p.none) { row.unread.push(p.i); continue; }
        else { let last = -1, k = 0; A.PAGE_TEXT.set(pg, { text: p.text, runs: p.runs.map(([ox, oy, dx, dy, ux, uy, h, cum]) => ({ ox, oy, dx, dy, ux, uy, h, cum })), map: p.map.map((r) => { if (r === null) return null; if (r !== last) { last = r; k = 0; } return [r, k++]; }) }); row.read.push(p.i); }
        pages.push({ i: p.i, pg, vp: {}, w: p.w, h: p.h });
      }
      for (const [name, kinds] of [["default", A.FIND_ON], ["bizno", A.FIND_KINDS.filter((k) => k !== "corp" && k !== "seal")], ["corp", A.FIND_KINDS.filter((k) => k !== "seal")]]) {
        const t0 = performance.now(), r = await A.findInPages(pages, { kinds }), t = performance.now() - t0; ms += t; worst = Math.max(worst, t);
        row[name] = r.matches.map((m) => ({ page: m.page, kind: m.kind, norm: m.norm, boxes: m.boxes.map((b) => [b.x, b.y, b.x + b.w, b.y + b.h].map((v) => Math.round(v * 100) / 100)) }));
      }
      rows.push(row);
    }
    fs.writeFileSync(path.join(OUT, `found-${side}-${c}${tag}.json`), JSON.stringify(rows)); console.log(side, c, tag, rows.length, "documents,", Math.round(ms), "ms in all, longest document", Math.round(worst), "ms");
  }
}
