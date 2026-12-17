// Starts web/dev_server.py for the workflow tests: a throwaway home folder served as "~" on 127.0.0.1:<port>.
//
// It never hands back a server it didn't start. A port that is already taken (say, a dev server left over from an
// earlier run, serving another home folder) is an error at once: otherwise the new server fails to bind, the old one
// answers the readiness check, and the test runs against the wrong files. A server that exits while starting is an
// error with what it printed.
import { spawn } from "node:child_process";
import net from "node:net";
import path from "node:path";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Resolves true when nothing listens on 127.0.0.1:<port> (the address web/dev_server.py binds). */
function portFree(port) {
  return new Promise((resolve) => {
    const probe = net.createServer();
    probe.once("error", () => resolve(false));
    probe.listen(port, "127.0.0.1", () => probe.close(() => resolve(true)));
  });
}

/**
 * Start the dev server and wait until `ready` answers.
 * @param {{ root: string, port: number, home: string, ready?: string, tries?: number, every?: number }} o
 *   root: the repository root (web/dev_server.py lives under it); home: the folder served as "~";
 *   ready: the path that must answer 200 before the server counts as up
 * @returns {Promise<import("node:child_process").ChildProcess>} the server process (kill it when done)
 */
export async function startDevServer({ root, port, home, ready = "/", tries = 60, every = 150 }) {
  if (!(await portFree(port)))
    throw new Error(`port ${port} is already in use: another server (a dev server left from an earlier run?) would answer in place of this test's. Stop it, or pass --port <n>.`);
  const srv = spawn("python3", [path.join(root, "web", "dev_server.py"), String(port)], { env: { ...process.env, PDFE_DEV_HOME: home }, stdio: ["ignore", "pipe", "pipe"] });
  let out = ""; srv.stdout.on("data", (d) => { out += d; }); srv.stderr.on("data", (d) => { out += d; });
  let exited = null;
  const gone = new Promise((r) => srv.once("exit", (code, sig) => { exited = sig ?? code; r(); }));
  srv.once("error", (e) => { out += String(e); });
  for (let i = 0; i < tries && exited === null; i++) {
    try { if ((await fetch(`http://localhost:${port}${ready}`)).ok && exited === null) return srv; } catch {}
    await Promise.race([sleep(every), gone]);
  }
  if (exited !== null) { await sleep(50); throw new Error(`dev server on ${port} exited (${exited}) while starting: ${out.trim()}`); }
  srv.kill();
  throw new Error(`dev server did not start on ${port}: ${out.trim()}`);
}
