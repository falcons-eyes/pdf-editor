// Runs everything in order and writes rust/bench/RESULTS.md:
//   fixtures -> sw-bench (release, with whichever crates build) -> current stack (page, seal, app) -> Rust cases
//   (one process each, under /usr/bin/time -l for peak memory) -> output checks -> report.
//
//   node rust/bench/js/run-all.mjs [--runs 10] [--warmup 2] [--skip-js] [--skip-app] [--rust-app <exe>]
// No network: fixtures are generated locally, libraries come from desktop/node_modules, the browser from
// Playwright's cache. Disk: checks free space before building (rust/ARCHITECTURE.md rule 7).
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { BENCH, RUST, OUT, flag, has, writeJson } from "./common.mjs";

const RUNS = flag("--runs", "10"), WARMUP = flag("--warmup", "2");
const node = (script, args = [], { time = false } = {}) => {
  const cmd = time ? ["/usr/bin/time", ["-l", process.execPath, path.join(BENCH, "js", script), ...args]] : [process.execPath, [path.join(BENCH, "js", script), ...args]];
  const r = spawnSync(cmd[0], cmd[1], { stdio: ["ignore", "inherit", time ? "pipe" : "inherit"], encoding: "utf8" });
  if (time) process.stderr.write(r.stderr.split("\n").filter((l) => !/^\s+\d+\s+[a-z]/.test(l) || /maximum resident/.test(l)).join("\n"));
  if (r.status !== 0) throw new Error(`${script} failed (${r.status})`);
  return r;
};
const maxRss = (stderr) => { const m = /(\d+)\s+maximum resident set size/.exec(stderr || ""); return m ? +m[1] / 2 ** 20 : null; }; // bytes on macOS

function freeGiB() { const l = execFileSync("df", ["-k", process.env.HOME], { encoding: "utf8" }).trim().split("\n").pop().split(/\s+/); return +l[3] / 2 ** 20; }

const load = () => { try { return execFileSync("sysctl", ["-n", "vm.loadavg"], { encoding: "utf8" }).trim().replace(/[{}]/g, "").trim(); } catch { return "?"; } };
async function main() {
  const loadStart = load();
  node("gen-fixtures.mjs");
  // the Rust harness, with every crate that builds today
  if (freeGiB() < 6) throw new Error(`only ${freeGiB().toFixed(1)} GiB free; not building (rule 7)`);
  let features = null;
  for (const f of ["render,pdf,seal", "render,pdf", "render,seal", "render", ""]) {
    const r = spawnSync("cargo", ["build", "--release", "-p", "sw-bench", "--no-default-features", ...(f ? ["--features", f] : [])], { cwd: RUST, stdio: ["ignore", "ignore", "pipe"], encoding: "utf8" });
    if (r.status === 0) { features = f; break; }
    console.log(`sw-bench with [${f}] does not build yet: ${(/error[^\n]*\n[^\n]*/.exec(r.stderr) || [""])[0].replace(/\s+/g, " ").slice(0, 160)}`);
  }
  if (features === null) throw new Error("sw-bench does not build");
  console.log(`sw-bench built with features [${features}]`);
  const BIN = path.join(RUST, "target", "release", "sw-bench");
  if (!has("--skip-js")) {
    node("bench-page.mjs", ["--runs", RUNS, "--warmup", WARMUP]);
    node("bench-seal.mjs", ["--runs", RUNS, "--warmup", WARMUP], { time: true });
  }
  if (!has("--skip-app")) node("bench-app.mjs", ["--runs", RUNS, "--warmup", "1"]);
  if (flag("--rust-app")) node("bench-app.mjs", ["--rust-app", flag("--rust-app"), "--runs", RUNS, "--warmup", "1"]);
  // the Rust cases, one process each
  const list = execFileSync(BIN, ["list"], { encoding: "utf8" }).trim().split("\n").map((l) => l.trim().split(/\s+/)).filter((p) => p[1] === "yes").map((p) => p[0]);
  const mem = {};
  for (const c of list) {
    const r = spawnSync("/usr/bin/time", ["-l", BIN, c, "--runs", RUNS, "--warmup", WARMUP], { encoding: "utf8" });
    process.stdout.write(r.stdout);
    if (r.status !== 0) { console.log(`${c}: failed\n${r.stderr.slice(0, 2000)}`); continue; }
    mem[c] = maxRss(r.stderr);
  }
  writeJson(path.join(OUT, "rust", "mem.json"), mem);
  const ver = (cmd, args) => { try { return execFileSync(cmd, args, { encoding: "utf8" }).trim(); } catch { return "?"; } };
  writeJson(path.join(OUT, "rust", "env.json"), { rustc: ver("rustc", ["-V"]), cargo: ver("cargo", ["-V"]), features, cases: list, load: { start: loadStart, end: load() } });
  node("compare.mjs");
  node("report.mjs");
}
main().catch((e) => { console.error(e.message || e); process.exit(1); });
