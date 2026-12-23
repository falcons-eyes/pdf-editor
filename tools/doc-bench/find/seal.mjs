// node tools/doc-bench/find/seal.mjs --side dev|held [--wide] [--score]: seals already on a page, found by the app itself.
//   the pages of sign/<side>/truth.json, with the seals labelled by hand; --wide: also up to 4 pages of every document,
//   for false finds on ordinary pages → $DATA/out/find/sign/<side>/patches[-wide].json (private), then seal_score.py
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { DATA, REPO, docUrl, openBench, overDocs } from "../app.mjs";
import { PAGE_LIB } from "./ocr.mjs";
const side = process.argv[process.argv.indexOf("--side") + 1]; if (!["dev", "held"].includes(side)) { console.error("--side dev|held"); process.exit(2); }
const dir = path.join(DATA, "out/find/sign", side), has = (k) => process.argv.includes(k); let bad = 0;
const patches = async ({ url, key, pages, wide }) => {
  const { pdf, pages: all } = await window.__bench.open({ url, key }, wide ? null : pages, null), out = [];
  try {
    const n = all.length, pick = wide ? all.filter((_, i) => [0, Math.floor(n / 3), Math.floor((2 * n) / 3), n - 1].includes(i)) : all;
    for (const p of pick) { const t = performance.now(), found = await window.__pdfeSend.pagePatches(p); out.push({ page: p.i, w: p.w, h: p.h, ms: Math.round(performance.now() - t), boxes: window.__pdfeSend.wholeSeals(found), patches: found.map((f) => ({ ...f, seal: window.__pdfeSend.sealLike(f) })) }); }
  } finally { await pdf.loadingTask.destroy(); }
  return out;
};
async function go(bench, name, items, wide) {
  const rows = [], failed = [], ready = new WeakSet();
  const st = await overDocs(bench, items, async (page, it, err) => {
    if (err) { failed.push(it.doc); return; }
    if (!ready.has(page)) { ready.add(page); await page.evaluate(PAGE_LIB); }
    for (const r of await page.evaluate(patches, { url: docUrl(it.doc), key: it.doc, pages: it.pages, wide })) rows.push({ doc: it.doc, ...r });
  }, { n: Number(process.env.TABS) || 6, ms: 120000 });
  fs.writeFileSync(path.join(dir, name), JSON.stringify({ rows, failed })); console.log(name, st, rows.length, "pages"); bad += failed.length;
}
if (!has("--score")) {
  const bench = await openBench(), by = new Map();
  for (const r of JSON.parse(fs.readFileSync(path.join(dir, "truth.json"), "utf8"))) by.set(r.doc, [...new Set([...(by.get(r.doc) || []), r.page])]);
  await go(bench, "patches.json", [...by].map(([doc, pages]) => ({ doc, pages })), false);
  if (has("--wide")) { const split = JSON.parse(fs.readFileSync(path.join(DATA, "split.json"), "utf8")); await go(bench, "patches-wide.json", Object.keys(split).filter((i) => split[i].side === side).map((doc) => ({ doc })), true); }
  await bench.stop();
}
const r = spawnSync(path.join(os.homedir(), "datasets/venv/bin/python"), ["-I", path.join(REPO, "tools/doc-bench/find/seal_score.py"), "--side", side], { stdio: "inherit" });
if (bad) console.error(`${bad} documents failed`);
process.exit(r.status || (bad > 2 ? 1 : 0));
