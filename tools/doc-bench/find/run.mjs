// node tools/doc-bench/find/run.mjs --side dev|held [--ocr] [--synth] [--score]
//   The app's findInPages (default kinds, with the business number, and with the corporation number too) on the labelled documents of one side, then
//   score.py → results/find-<side>.json. --ocr: also the same pages drawn and read by Vision and PaddleOCR.
//   --synth: also the made-up numbers of synth.mjs. --score: only score what was found before.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { DATA, docUrl, openBench, overDocs } from "../app.mjs";
import { PAGE_LIB, readers } from "./ocr.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url)), OUT = path.join(DATA, "out/find");
const arg = (k) => process.argv.includes(k), side = process.argv[process.argv.indexOf("--side") + 1];
if (!["dev", "held"].includes(side)) throw new Error("--side dev or held");
const PY = path.join(os.homedir(), "datasets/venv/bin/python"), py = (f, ...a) => process.stdout.write(execFileSync(PY, ["-I", path.join(HERE, f), "--side", side, ...a]));
const TABS = Number(process.env.TABS || 6), only = process.env.ENGINES?.split(",") || ["vision", "paddle"];
const split = JSON.parse(fs.readFileSync(path.join(DATA, "split.json"), "utf8")), ids = Object.keys(split).filter((i) => split[i].side === side);

const FIND = async ({ src, pick, scan }) => {
  const { FIND_ON, WITH_BIZNO } = { FIND_ON: ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport"], WITH_BIZNO: ["rrn", "frn", "mobile", "phone", "email", "account", "card", "passport", "bizno"] };
  const { pdf, pages } = await window.__bench.open(src, pick, scan), { findInPages } = window.__pdfeSend, out = {};
  if (scan) window.__bench.ocr();
  for (const [name, kinds] of [["default", FIND_ON], ["bizno", WITH_BIZNO], ["corp", [...WITH_BIZNO, "corp"]]]) {
    const r = await findInPages(pages, { kinds, ocr: scan ? "run" : undefined });
    out[name] = r.matches.map((m) => ({ page: m.page, kind: m.kind, norm: m.norm, boxes: m.boxes.map((b) => [b.x, b.y, b.x + b.w, b.y + b.h].map((v) => Math.round(v * 100) / 100)) }));
    out.read = (scan ? r.ocrRead : pages.map((p) => p.i).filter((i) => !r.noText.includes(i) && !r.ocrPending.includes(i))); out.unread = r.noText;
  }
  await pdf.loadingTask.destroy();
  return out;
};
async function over(bench, name, items, engine) {
  const rows = [], lib = engine && readers(engine, engine === "paddle" ? 4 : 3), ready = new WeakSet();
  const r = await overDocs(bench, items, async (page, it, err) => {
    if (err) { rows.push({ doc: it.id, error: err }); return; }
    if (!ready.has(page)) { ready.add(page); await page.evaluate(PAGE_LIB); if (lib) await page.exposeFunction("__benchRead", (k, b) => lib.read(k, b)); }
    const scan = lib && { done: it.pick.filter((i) => lib.has(`${it.id}-${i}`)) };
    rows.push({ doc: it.id, ...(await page.evaluate(FIND, { src: { key: it.id, ...(it.b64 ? { b64: fs.readFileSync(it.b64).toString("base64") } : { url: docUrl(it.id) }) }, pick: it.pick, scan })) });
  }, { n: engine === "paddle" ? 5 : TABS, ms: engine ? 1200000 : 240000 });
  lib?.stop();
  fs.writeFileSync(path.join(OUT, `found-${name}.json`), JSON.stringify(rows));
  console.log(name, r);
}
if (!arg("--score")) {
  const bench = await openBench();
  try {
    if (arg("--synth")) {
      const { makeSynth } = await import("./synth.mjs"), items = await makeSynth(bench, side);
      await over(bench, `synth-${side}-text`, items);
      if (arg("--ocr")) for (const e of only) await over(bench, `synth-${side}-${e}`, items, e);
    }
    if (!arg("--synth") || arg("--all")) {
      if (!arg("--ocr") || arg("--all")) await over(bench, `${side}-text`, ids.map((id) => ({ id })));
      if (arg("--ocr")) {
        py("pages.py");
        const pages = JSON.parse(fs.readFileSync(path.join(OUT, `ocr-pages-${side}.json`), "utf8"));
        for (const e of only) await over(bench, `${side}-${e}`, Object.entries(pages).map(([id, v]) => ({ id, pick: v })), e);
      }
    }
  } finally { await bench.stop(); }
}
py("score.py");
process.exit();
