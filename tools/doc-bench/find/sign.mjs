// node tools/doc-bench/find/sign.mjs --side dev|held: where to sign (findSignSpots) against the places labelled by hand.
//   text    pages with a text layer: the whole document is given to the app, as when it opens
//   scan    pages without text: read by Vision and by PP-OCR, then given to the app
//   ocr     the text-layer pages again with the text layer taken away and the picture read (Vision and PP-OCR)
// → results/sign-<side>.json (counts), $DATA/out/find/sign/<side>/found-*.json (private). --score: score what is there.
// --tag t [--cond text,...]: keep the run apart (found-*@t.json) for sign_compare.py.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { DATA, REPO, docUrl, openBench, overDocs } from "../app.mjs";
import { PAGE_LIB, readers } from "./ocr.mjs";
const side = process.argv[process.argv.indexOf("--side") + 1]; if (!["dev", "held"].includes(side)) { console.error("--side dev|held"); process.exit(2); }
const dir = path.join(DATA, "out/find/sign", side), here = path.join(REPO, "tools/doc-bench/find"), n = Number(process.env.TABS) || 5;
const tag = process.argv.includes("--tag") ? "@" + process.argv[process.argv.indexOf("--tag") + 1] : "", only = process.argv.includes("--cond") ? process.argv[process.argv.indexOf("--cond") + 1].split(",") : null;
const rows = JSON.parse(fs.readFileSync(path.join(dir, "truth.json"), "utf8"));
const spots = async ({ url, key, pages, whole, scan }) => {
  const { pdf, pages: P } = await window.__bench.open({ url, key }, whole ? null : pages, scan);
  const S = window.__pdfe.S, was = [S.doc, S.pages]; let r;
  try {
    if (scan) { window.__bench.ocr(); await window.__pdfeSend.findInPages(P, { kinds: ["card"], ocr: "run" }); }
    S.doc = { pdf, name: "bench" }; S.pages = P; r = await window.__pdfe.findSignSpots(P);
  } finally { [S.doc, S.pages] = was; await pdf.loadingTask.destroy(); }
  return r.filter((s) => pages.includes(s.page)).map(({ page, x, y, w, h, kind }) => ({ page, x, y, w, h, kind }));
};
if (!process.argv.includes("--score")) {
  const bench = await openBench(), ready = new WeakSet();
  const conditions = [["text", rows.filter((r) => !r.blank), null], ...["vision", "paddle"].flatMap((e) => [["scan-" + e, rows.filter((r) => r.blank), e], ["ocr-" + e, rows.filter((r) => !r.blank), e]])];
  for (const [name, list, engine] of conditions) {
    if (only && !only.includes(name)) continue;
    const by = new Map(); for (const r of list) by.set(r.doc, [...(by.get(r.doc) || []), r.page]);
    const lib = engine && readers(engine, engine === "vision" ? 2 : 4), out = [], failed = [];
    globalThis.lib = lib;
    const st = await overDocs(bench, [...by].map(([doc, pages]) => ({ doc, pages: [...new Set(pages)] })), async (page, it, err) => {
      if (err) { failed.push(it.doc); return; }
      if (!ready.has(page)) { ready.add(page); await page.evaluate(PAGE_LIB); await page.exposeFunction("__benchRead", (k, b) => globalThis.lib.read(k, b)); }
      const got = await page.evaluate(spots, { url: docUrl(it.doc), key: it.doc, pages: it.pages, whole: !engine, scan: engine ? { done: it.pages.filter((i) => lib.has(`${it.doc}-${i}`)) } : null });
      out.push({ doc: it.doc, pages: it.pages, spots: got });
    }, { n, ms: 420000 });
    lib?.stop(); fs.writeFileSync(path.join(dir, `found-${name}${tag}.json`), JSON.stringify({ docs: out, failed })); console.log(name, st);
  }
  await bench.stop();
}
if (tag) process.exit(0); // sign_compare.py scores a tagged run
const r = spawnSync(path.join(os.homedir(), "datasets/venv/bin/python"), ["-I", path.join(here, "sign_score.py"), "--side", side], { stdio: "inherit" }); process.exit(r.status);
