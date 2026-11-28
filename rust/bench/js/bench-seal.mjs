// The current stack, case 4: seal (PAdES B-B certification, DocMDP P=1) a ~5 MB PDF with desktop/src/pdfsig.js
// (pdf-lib places the dictionary, @signpdf fills /ByteRange, the CMS is built with Node's crypto), then verify it
// (pdfsig.verifyPdf). The identity is the bench's made-up one (fixtures/seal, made by desktop/src/pki.js); the key is
// used as a Node KeyObject, as desktop/src/seal.js holds it after unwrapping key.bin.
//
//   node rust/bench/js/bench-seal.mjs [--runs 10] [--warmup 2] [--verify-only <file.pdf>]
//
// Writes out/js/c4a.json (seal), out/js/c4b.json (verify) and out/js/c4-sealed.pdf.
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { performance } from "node:perf_hooks";
import { FIX, OUT, DESKTOP, require, stats, writeJson, flag, versionOf, machine } from "./common.mjs";

const sig = require(path.join(DESKTOP, "src", "pdfsig.js"));
const RUNS = +flag("--runs", 10), WARMUP = +flag("--warmup", 2);
const JS_OUT = path.join(OUT, "js");

async function main() {
  const keyDer = fs.readFileSync(path.join(FIX, "seal", "key.p8.der")), certDer = fs.readFileSync(path.join(FIX, "seal", "cert.der"));
  const key = crypto.createPrivateKey({ key: keyDer, format: "der", type: "pkcs8" });
  const fp = sig.fingerprintOf(certDer);
  if (flag("--verify-only")) { // cross-check: a PDF sealed by the Rust side, checked by the current app's verifier
    const v = await sig.verifyPdf(fs.readFileSync(flag("--verify-only")), { myFingerprint: fp });
    const s = v.signatures[0] || {};
    console.log(JSON.stringify({ status: v.status, signatures: v.signatures.length, certify: s.certify, docMdp: s.docMdp, digestOk: s.digestOk, signatureOk: s.signatureOk, coversWholeFile: s.coversWholeFile, mine: s.mine, name: s.name, subFilter: s.subFilter }));
    return;
  }
  const input = fs.readFileSync(path.join(FIX, "big5mb.pdf"));
  const env = { node: process.version, pdfLib: versionOf("pdf-lib"), signpdf: versionOf("@signpdf/signpdf"), nodeForge: versionOf("node-forge"), openssl: process.versions.openssl, machine: machine(), runs: RUNS, warmup: WARMUP };
  const opts = { certDer, key, name: "벤치 봉인자", reason: "Sealed with Sealworks" };
  let sealed;
  const signTimes = [];
  for (let i = 0; i < WARMUP + RUNS; i++) {
    const t0 = performance.now(); sealed = await sig.signPdf(input, opts); const t = performance.now() - t0;
    if (i >= WARMUP) signTimes.push(t);
  }
  const rssAfterSign = process.resourceUsage().maxRSS / 1024;
  let v;
  const verifyTimes = [];
  for (let i = 0; i < WARMUP + RUNS; i++) {
    const t0 = performance.now(); v = await sig.verifyPdf(sealed, { myFingerprint: fp }); const t = performance.now() - t0;
    if (i >= WARMUP) verifyTimes.push(t);
  }
  const s0 = v.signatures[0] || {};
  const ok = v.status === "intact" && v.signatures.length === 1 && s0.certify && s0.docMdp === 1 && s0.coversWholeFile;
  fs.mkdirSync(JS_OUT, { recursive: true });
  fs.writeFileSync(path.join(JS_OUT, "c4-sealed.pdf"), sealed);
  const maxRss = process.resourceUsage().maxRSS / 1024; // getrusage ru_maxrss, KiB on macOS -> MiB
  const common = { input: `big5mb.pdf (${(input.length / 2 ** 20).toFixed(2)} MiB)`, side: "js", env };
  writeJson(path.join(JS_OUT, "c4a.json"), { case: "c4a", title: "Seal a 5 MB PDF", times: signTimes, ...stats(signTimes), memory: { peakProcessMiB: rssAfterSign }, out: { bytes: sealed.length, verified: ok }, ...common });
  writeJson(path.join(JS_OUT, "c4b.json"), { case: "c4b", title: "Verify the sealed 5 MB PDF", times: verifyTimes, ...stats(verifyTimes), memory: { peakProcessMiB: maxRss }, out: { status: v.status, certify: s0.certify, docMdp: s0.docMdp, digestOk: s0.digestOk, signatureOk: s0.signatureOk }, ...common });
  const a = stats(signTimes), b = stats(verifyTimes);
  console.log(`c4a  median ${a.median.toFixed(1).padStart(8)} ms  p95 ${a.p95.toFixed(1).padStart(8)} ms  seal ${input.length} -> ${sealed.length} bytes`);
  console.log(`c4b  median ${b.median.toFixed(1).padStart(8)} ms  p95 ${b.p95.toFixed(1).padStart(8)} ms  verify: ${v.status}${ok ? "" : "  (UNEXPECTED)"}  peak RSS ${maxRss.toFixed(0)} MiB`);
  if (!ok) process.exitCode = 1;
}
main().catch((e) => { console.error(e); process.exit(1); });
