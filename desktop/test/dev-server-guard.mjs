// The workflow tests' dev server start (test/support/dev-server.mjs) never runs a test against a server it didn't
// start: a port that is already taken (a dev server left over from an earlier run, serving another home folder) is an
// error that says so, and a server that dies while starting is an error with its output.
//
//   node test/dev-server-guard.mjs [--port <n>]   (default 4590; needs python3)
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { startDevServer } from "./support/dev-server.mjs";

const DESKTOP = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.join(DESKTOP, "..");
const i = process.argv.indexOf("--port");
const PORT = i > 0 ? +process.argv[i + 1] : 4590;

let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) pass++; else fail++;
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail !== "" ? ` (${typeof detail === "string" ? detail : JSON.stringify(detail)})` : ""}`);
}
const makeHome = () => {
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-guard-"));
  fs.writeFileSync(path.join(home, ".pdfe-fake-home"), "throwaway home for test/dev-server-guard.mjs\n");
  fs.writeFileSync(path.join(home, "mine.txt"), "this home\n");
  return home;
};
const statMine = async (port) => {
  const r = await fetch(`http://localhost:${port}/__fs`, { method: "POST", headers: { "X-PDFE-Dev": "1", "Content-Type": "application/json" }, body: JSON.stringify({ op: "stat", path: "~/mine.txt" }) });
  return (await r.json()).result?.isFile === true;
};
const outcome = async (p) => { try { return { srv: await p }; } catch (e) { return { err: String(e?.message || e) }; } };

// 1. a port another server already answers on: an error naming the port, and no test runs against that server
{
  const stranger = http.createServer((_, res) => { res.writeHead(200, { "Content-Type": "text/html" }); res.end("<p>someone else</p>"); });
  await new Promise((r) => stranger.listen(PORT, "127.0.0.1", r));
  const home = makeHome();
  const t0 = Date.now();
  const r = await outcome(startDevServer({ root: ROOT, port: PORT, home }));
  r.srv?.kill();
  check("a taken port is an error", !!r.err, r.srv ? "started against the server already on the port" : "");
  check("the error names the port and says it is in use", !!r.err && r.err.includes(String(PORT)) && /in use/.test(r.err), r.err);
  check("it says so at once, without waiting for the server", Date.now() - t0 < 3000, `${Date.now() - t0} ms`);
  await new Promise((r) => stranger.close(r));
  fs.rmSync(home, { recursive: true, force: true });
}

// 2. a free port: the server that answers is ours, serving this home
{
  const home = makeHome();
  const r = await outcome(startDevServer({ root: ROOT, port: PORT, home }));
  check("a free port starts the server", !!r.srv, r.err);
  check("the server serves this home", !!r.srv && await statMine(PORT).catch(() => false));
  r.srv?.kill();
  await new Promise((res) => (r.srv && r.srv.exitCode === null ? r.srv.once("exit", res) : res()));
  fs.rmSync(home, { recursive: true, force: true });
}

// 3. a server that exits while starting (no web/dev_server.py under root): an error with what it printed, at once
{
  const home = makeHome(), empty = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-guard-root-"));
  const t0 = Date.now();
  const r = await outcome(startDevServer({ root: empty, port: PORT, home }));
  r.srv?.kill();
  check("a server that exits while starting is an error", !!r.err && /exited/.test(r.err), r.err ?? "started");
  check("the error carries the server's output", !!r.err && /dev_server\.py/.test(r.err), r.err);
  check("it says so as soon as the server exits", Date.now() - t0 < 3000, `${Date.now() - t0} ms`);
  fs.rmSync(home, { recursive: true, force: true }); fs.rmSync(empty, { recursive: true, force: true });
}

console.log(`\n${fail ? `${pass} passed, ${fail} failed` : `all ${pass} passed`}`);
process.exit(fail ? 1 : 0);
