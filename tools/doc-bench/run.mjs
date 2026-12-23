// The whole benchmark in one command, against the kept baseline:
//   node tools/doc-bench/run.mjs --side dev|held [--area ocr,find,sign,paper] [--fast] [--table]
//   --fast: development side only, a sample for ocr and paper, and no picture reading for find and sign
//   --table: only print the table of the last run
// Everything is read afresh by the code as it is now (about half an hour a side in full, a few minutes with --fast).
// Results go to $DATA/out/run/<side>[-fast]/, never over the ones kept in results/; copy one there to keep it.
// held is for a finished candidate: look at its totals, never at its errors, and never tune on it.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { DATA, REPO } from "./app.mjs";

const opt = (k, d) => { const i = process.argv.indexOf(k); return i < 0 ? d : process.argv[i + 1]; }, has = (k) => process.argv.includes(k);
const side = opt("--side"), fast = has("--fast"), areas = opt("--area", "ocr,find,sign,paper").split(",");
if (!["dev", "held"].includes(side)) { console.error("--side dev|held"); process.exit(2); }
if (fast && side === "held") { console.error("--fast is for dev: the held-out side is scored whole or not at all"); process.exit(2); }
const HERE = path.join(REPO, "tools/doc-bench"), KEPT = path.join(HERE, "results"), OUT = path.join(DATA, "out/run", side + (fast ? "-fast" : ""));
const reads = path.join(OUT, "reads"), target = path.join(REPO, "rust/target/doc-bench"), reader = path.join(target, "release/doc-bench-reader");
const env = { ...process.env, DOC_BENCH_RESULTS: OUT, DOC_BENCH_READS: reads, FIND_READER: reader, PATH: "/opt/homebrew/opt/rustup/bin:" + process.env.PATH };
const failed = [];
function step(name, cmd, args, more = {}) {
  console.log(`\n── ${name}`); const t = Date.now();
  const r = spawnSync(cmd, args, { stdio: "inherit", cwd: REPO, env: { ...env, ...more } });
  if (r.status !== 0) { failed.push(name); console.error(`   failed (${r.status ?? r.signal})`); }
  console.log(`   ${Math.round((Date.now() - t) / 1000)} s`); return r.status === 0;
}
const py = (name, file, ...a) => step(name, path.join(os.homedir(), "datasets/venv/bin/python"), ["-I", path.join(HERE, file), ...a]);
const node = (name, file, ...a) => step(name, process.execPath, [path.join(HERE, file), "--side", side, ...a]);

if (!has("--table")) {
  fs.mkdirSync(OUT, { recursive: true }); fs.rmSync(reads, { recursive: true, force: true });
  const q = fast ? ["--quick"] : [], pictures = !fast && (areas.includes("find") || areas.includes("sign"));
  if (pictures) step("the reader", "cargo", ["build", "-q", "--release", "--offline", "--manifest-path", path.join(HERE, "find/reader/Cargo.toml")], { CARGO_TARGET_DIR: target });
  if (areas.includes("ocr")) for (const e of ["paddle", "vision"]) for (const c of ["clean", "scan"])
    py(`letters: ${e}, ${c}`, "ocr/run.py", "--side", side, "--engine", e, "--cond", c, "--label", `now-${e}`, "--fresh", ...q);
  if (areas.includes("find")) { node("numbers: text", "find/run.mjs"); if (pictures) node("numbers: pictures", "find/run.mjs", "--ocr"); }
  if (areas.includes("sign")) {
    node("places to sign", "find/sign.mjs", ...(fast ? ["--cond", "text"] : []));
    node("seals already on a page", "find/seal.mjs", ...(fast ? [] : ["--wide"]));
  }
  if (areas.includes("paper")) for (const s of [side, "real"]) { py(`paper: ${s}`, "paper/run.py", "--side", s, "--label", `now-${s}`, ...q); if (s !== "real") py(`paper: ${s}, plain desks`, "paper/run.py", "--side", s, "--part", "plain", "--label", `now-${s}-plain`, ...q); }
}

// ---- the table: kept baseline → this run
const load = (d, f) => { try { return JSON.parse(fs.readFileSync(path.join(d, f + ".json"), "utf8")); } catch { return null; } };
const pc = (v) => v == null ? "–" : (100 * v).toFixed(1), rows = [];
const add = (what, was, now, better) => { if (now != null) rows.push([what, pc(was), pc(now), was == null ? "" : (now - was >= 0 ? "+" : "") + pc(now - was), better]); };
for (const e of ["paddle", "vision"]) for (const c of ["clean", "scan"]) {
  const now = load(OUT, `ocr-now-${e}-${c}-${side}${fast ? "-quick" : ""}`), was = fast ? null : load(KEPT, `ocr-${e}-${c}-${side}`), n = `letters, ${e}, ${c === "scan" ? "simulated scan" : "clean"}`;
  for (const [k, t, b] of [["cer", "letter errors", "less"], ["wer", "word errors", "less"], ["missed_lines", "missed lines", "less"], ["num6_exact", "long numbers right", "more"]]) add(`${n}: ${t}`, was?.[k]?.mean, now?.[k]?.mean, b);
}
{ const now = load(OUT, `find-${side}`), was = load(KEPT, `find-${side}`);
  for (const c of fast ? ["text"] : ["text", "vision", "paddle"]) { const g = (o) => o?.[c]?.bizno?.kinds?.all;
    add(`numbers, ${c}: found`, g(was)?.recall, g(now)?.recall, "more"); add(`numbers, ${c}: false finds a page`, g(was) && g(was).false_per_100_pages / 100, g(now) && g(now).false_per_100_pages / 100, "less"); } }
{ const now = load(OUT, `sign-${side}`), was = load(KEPT, `sign-${side}`);
  for (const c of Object.keys(now?.conditions || {})) { if (fast && c !== "text") continue; const g = (o) => o?.conditions?.[c]?.all;
    add(`places to sign, ${c}: found`, g(was)?.recall, g(now)?.recall, "more"); add(`places to sign, ${c}: false a page`, g(was)?.false_per_page, g(now)?.false_per_page, "less"); }
  const s = load(OUT, `seal-${side}`), p = load(KEPT, `sign-ink-${side}`); // the baseline is the prototype: the app found none before
  add("seals: found", p?.recall, s?.recall, "more"); add("seals: false a page", p && p.false / p.pages, s && s.false / s.pages, "less"); }
{ const now = load(OUT, `paper-now-${side}`)?.still?.all, was = fast ? null : load(KEPT, `paper-baseline-${side}`)?.still?.all;
  for (const [k, t, b] of [["iou90", "found well", "more"], ["false_find", "false find without paper", "less"]]) add(`paper, SYNTHETIC: ${t}`, was?.[k]?.[0], now?.[k]?.[0], b);
  const real = load(OUT, "paper-now-real")?.still?.set || {}, old = fast ? null : load(KEPT, "paper-baseline-real")?.still?.set;
  for (const s of Object.keys(real)) add(`paper, real ${s}: found well`, old?.[s]?.iou90?.[0], real[s].iou90?.[0], "more"); }
const wide = Math.max(10, ...rows.map((r) => r[0].length)), line = ([a, b, c, d, e]) => `${a.padEnd(wide)} ${b.padStart(9)} ${c.padStart(7)} ${d.padStart(7)}  ${e}`;
const table = [line(["%", "baseline", "now", "change", "better"]), ...rows.map(line)].join("\n");
console.log(`\n${side}${fast ? ", a quick sample: no baseline for letters and paper" : ""}\n${table}`);
fs.mkdirSync(OUT, { recursive: true }); fs.writeFileSync(path.join(OUT, "table.txt"), table + "\n");
if (failed.length) { console.error("\nfailed: " + failed.join("; ")); process.exit(1); }
process.exit(0);
