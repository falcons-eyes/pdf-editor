// Number finding on the pages of find/run.mjs --ocr, read by another build of the reader, without touching that part's kept
// reads or results.   FIND_READER=<doc-bench-reader> node tools/doc-bench/ocr/find.mjs --side dev|held --tag p2 [--reads old]
//   → $DATA/out/ocr/find-<tag>/out/find/found-<side>-paddle@<tag>.json, beside links to the labels. Then:
//   DOC_BENCH_DATA=$DATA/out/ocr/find-<tag> python -I tools/doc-bench/find/compare.py --side dev --cond paddle --a final --b <tag> --json ocr-find-<tag>-<side>
// --reads old answers with the kept reads of the old engine: the check that this script finds what find/replay.mjs found.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
const opt = (k, d) => { const i = process.argv.indexOf(k); return i < 0 ? d : process.argv[i + 1]; };
const side = opt("--side"), tag = opt("--tag"), REAL = path.join(os.homedir(), "datasets", "docs-private");
if (!["dev", "held"].includes(side) || !tag) throw new Error("--side dev|held --tag name");
if (!process.env.FIND_READER && opt("--reads") !== "old") throw new Error("FIND_READER: the reader to try");
const D = path.join(REAL, "out/ocr", `find-${tag}`), F = path.join(D, "out/find");
fs.mkdirSync(path.join(F, "ocr"), { recursive: true });
const link = (from, to) => { if (!fs.existsSync(to)) fs.symlinkSync(from, to); };
for (const f of ["files", "index", "split.json"]) link(path.join(REAL, f), path.join(D, f));
for (const f of [`cands-${side}.jsonl`, `truth-${side}.jsonl`, `ocr-pages-${side}.json`, `found-${side}-paddle@final.json`]) link(path.join(REAL, "out/find", f), path.join(F, f));
if (opt("--reads") === "old") link(path.join(REAL, "out/find/ocr/paddle"), path.join(F, "ocr/paddle"));
process.env.DOC_BENCH_DATA = D;
const { docUrl, openBench, overDocs } = await import("../app.mjs"), { PAGE_LIB, readers } = await import("../find/ocr.mjs");

const FIND = async ({ src, pick, scan }) => {
  const kinds = ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport"], { pdf, pages } = await window.__bench.open(src, pick, scan), out = {};
  window.__bench.ocr();
  for (const [name, k] of [["default", kinds], ["bizno", [...kinds, "bizno"]]]) {
    const r = await window.__pdfeSend.findInPages(pages, { kinds: k, ocr: "run" });
    out[name] = r.matches.map((m) => ({ page: m.page, kind: m.kind, norm: m.norm, boxes: m.boxes.map((b) => [b.x, b.y, b.x + b.w, b.y + b.h].map((v) => Math.round(v * 100) / 100)) }));
    out.read = r.ocrRead; out.unread = r.noText;
  }
  await pdf.loadingTask.destroy();
  return out;
};
const bench = await openBench(), lib = readers("paddle", Number(process.env.READERS || 5)), rows = [], ready = new WeakSet();
try {
  const items = Object.entries(JSON.parse(fs.readFileSync(path.join(F, `ocr-pages-${side}.json`), "utf8"))).map(([id, pick]) => ({ id, pick }));
  console.log(await overDocs(bench, items, async (page, it, err) => {
    if (err) { rows.push({ doc: it.id, error: err }); return; }
    if (!ready.has(page)) { ready.add(page); await page.evaluate(PAGE_LIB); await page.exposeFunction("__benchRead", (k, b) => lib.read(k, b)); }
    rows.push({ doc: it.id, ...(await page.evaluate(FIND, { src: { key: it.id, url: docUrl(it.id) }, pick: it.pick, scan: { done: it.pick.filter((i) => lib.has(`${it.id}-${i}`)) } })) });
  }, { n: 5, ms: 1200000 }));
} finally { lib.stop(); await bench.stop(); }
fs.writeFileSync(path.join(F, `found-${side}-paddle@${tag}.json`), JSON.stringify(rows));
console.log(rows.length, "documents, failed", rows.filter((r) => r.error).length);
process.exit(0);
