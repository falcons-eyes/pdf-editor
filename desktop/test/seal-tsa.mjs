// Seal timestamp test (plain Node): PAdES B-T signature timestamps from a fake RFC 3161 TSA on
// 127.0.0.1 that signs real tokens with its own test root. No request leaves this machine unless
// TSA_LIVE=1, which also seals once against http://timestamp.digicert.com.
//   node test/seal-tsa.mjs
import crypto from "node:crypto";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const { PDFDocument, StandardFonts } = require("pdf-lib");
const der = require(path.join(DESKTOP, "src", "der.js"));
const sig = require(path.join(DESKTOP, "src", "pdfsig.js"));
const pki = require(path.join(DESKTOP, "src", "pki.js"));
import { makeCert, makeToken, fakeTsa, FAKE_TIME, OID } from "./fake-tsa.mjs";
import fs from "node:fs";
import os from "node:os";
const { createSeal } = require(path.join(DESKTOP, "src", "seal.js"));

const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
  return !!ok;
};
const rejection = async (p) => { try { await p; return null; } catch (e) { return e; } };


async function samplePdf() {
  const doc = await PDFDocument.create();
  const font = await doc.embedFont(StandardFonts.Helvetica);
  doc.addPage([400, 300]).drawText("timestamp test", { x: 40, y: 150, size: 20, font });
  return Buffer.from(await doc.save());
}

// the signer's /Contents hex in a sealed file, and a copy with one byte of the timestamp token changed
function flipTokenByte(sealed) {
  const s = sealed.toString("latin1");
  const m = /\/Contents\s*<([0-9a-fA-F]+)>/.exec(s);
  const hex = m[1], start = m.index + m[0].indexOf("<") + 1;
  const cms = Buffer.from(hex, "hex");
  const at = cms.indexOf(Buffer.from(FAKE_TIME.toISOString().slice(0, 4), "latin1")); // inside TSTInfo.genTime
  const out = Buffer.from(sealed);
  const pos = start + at * 2;
  out.write(((cms[at] ^ 0x01).toString(16)).padStart(2, "0"), pos, "latin1");
  return out;
}

// a sealed file whose timestamp token is swapped for makeTok(imprint): what a sealer who writes every
// byte of the file can do (unsignedAttrs aren't covered by the seal's own signature)
function swapToken(sealed, makeTok) {
  const m = /\/Contents\s*<([0-9a-fA-F]+)>/.exec(sealed.toString("latin1"));
  const start = m.index + m[0].indexOf("<") + 1;
  const raw = (n) => Buffer.from(der.raw(n));
  const [ct, body] = der.children(der.read(Buffer.from(m[1], "hex")));
  const sd = der.children(der.children(body)[0]);
  const si = der.children(der.children(sd.at(-1))[0]);
  const imprint = crypto.createHash("sha256").update(der.octets(si[5])).digest();
  const signerInfo = der.seq(...si.slice(0, 6).map(raw), der.tlv(0xa1, der.seq(der.oid("1.2.840.113549.1.9.16.2.14"), der.set(makeTok(imprint)))));
  const cms = der.seq(raw(ct), der.ctx(0, der.seq(...sd.slice(0, -1).map(raw), der.set(signerInfo))));
  const hex = cms.toString("hex");
  if (hex.length > m[1].length) throw new Error("the swapped token doesn't fit");
  const out = Buffer.from(sealed);
  out.write(hex.padEnd(m[1].length, "0"), start, "latin1");
  return out;
}

// the timestamp token's size in a sealed file
function tokenSize(sealed) {
  const cms = Buffer.from(/\/Contents\s*<([0-9a-fA-F]+)>/.exec(sealed.toString("latin1"))[1], "hex");
  const sd = der.children(der.children(der.children(der.read(cms))[1])[0]);
  const si = der.children(der.children(sd.at(-1))[0]);
  return der.raw(der.children(der.children(der.children(si[6])[0])[1])[0]).length;
}

async function main() {
  const root = makeCert({ cn: "Fake TSA Root" , ca: true });
  const tsaCert = makeCert({ cn: "Fake TSA", issuer: root.forgeCert, issuerKey: root.forgeKey, tsa: true });
  const tsa = await fakeTsa({ root, tsaCert });
  try {
    const id = await pki.createSelfSigned({ name: "홍길동" });
    const key = crypto.createPrivateKey({ key: id.keyDer, format: "der", type: "pkcs8" });
    const plain = await samplePdf();
    const base = { certDer: id.certDer, key, name: "홍길동", reason: "test" };
    const ts = (o = {}) => ({ url: tsa.url, timeoutMs: 2000, roots: [root.der], ...o });

    // ---- off: nothing is sent ----
    const noTs = await sig.signPdf(plain, base);
    const vNo = await sig.verifyPdf(noTs);
    check("off: no request to the TSA", tsa.requests.length === 0, `${tsa.requests.length} requests`);
    check("off: no timestamp on the signature", vNo.status === "intact" && vNo.signatures[0].timestamp === undefined);

    // ---- on: B-T ----
    const sealed = await sig.signPdf(plain, { ...base, timestamp: ts() });
    const v = await sig.verifyPdf(sealed, { tsaRoots: [root.der] });
    const t0 = v.signatures[0]?.timestamp;
    check("on: one request, SHA-256 imprint, nonce, certReq, timestamp-query", tsa.requests.length === 1 && tsa.requests[0].alg === OID.sha256 && tsa.requests[0].imprint.length === 32 && tsa.requests[0].nonce?.length >= 8 && tsa.requests[0].certReq && tsa.requests[0].contentType === "application/timestamp-query", JSON.stringify({ ...tsa.requests[0], imprint: undefined, nonce: undefined }));
    check("on: the request is small (only the hash goes out)", tsa.requests[0]?.size < 120, `${tsa.requests[0]?.size} B`);
    check("on: seal intact", v.status === "intact" && v.signatures[0].digestOk && v.signatures[0].signatureOk);
    check("on: timestamp ok, TSA time, issuer name", t0?.ok === true && t0.at === FAKE_TIME.getTime() && t0.by === "Fake TSA", JSON.stringify(t0));
    check("on: trusted with the TSA's root", t0?.trusted === true);
    check("on: the imprint is the hash of the signature value", (() => {
      const cms = Buffer.from(/\/Contents\s*<([0-9a-fA-F]+)>/.exec(sealed.toString("latin1"))[1], "hex");
      const si = der.children(der.children(der.children(der.children(der.read(cms))[1])[0]).at(-1))[0];
      const sigValue = der.octets(der.children(si).find((n) => n.cls === 0 && n.tag === 4));
      return crypto.createHash("sha256").update(sigValue).digest().equals(tsa.requests[0].imprint);
    })());
    const vUntrusted = await sig.verifyPdf(sealed, { tsaRoots: [] });
    check("on: an unknown TSA root reads as not trusted, still ok", vUntrusted.signatures[0].timestamp?.ok === true && vUntrusted.signatures[0].timestamp?.trusted === false);
    const vSystem = await sig.verifyPdf(sealed);
    check("on: default roots are the system's (the fake root isn't one)", vSystem.signatures[0].timestamp?.trusted === false);

    // ---- a changed token: the seal still holds, the timestamp doesn't ----
    const flipped = flipTokenByte(sealed);
    const vf = await sig.verifyPdf(flipped, { tsaRoots: [root.der] });
    check("changed token: seal still intact", vf.status === "intact", vf.status);
    check("changed token: timestamp not ok, with a reason", vf.signatures[0].timestamp?.ok === false && !!vf.signatures[0].timestamp?.error, JSON.stringify(vf.signatures[0].timestamp));

    // ---- a token whose outer header is damaged: still only the timestamp fails ----
    {
      const cms = (b) => { const m = /\/Contents\s*<([0-9a-fA-F]+)>/.exec(b.toString("latin1")); return { hex: m[1], start: m.index + m[0].indexOf("<") + 1 }; };
      const { hex, start } = cms(sealed);
      const raw = Buffer.from(hex, "hex");
      const oid = Buffer.from("060b2a864886f70d010910020e", "hex"); // id-aa-signatureTimeStampToken
      const at = raw.indexOf(oid) + oid.length; // SET { token }: corrupt the token's SEQUENCE length
      const tokenLen = at + (raw[at + 1] & 0x80 ? 2 + (raw[at + 1] & 0x7f) : 2) + 1;
      const out = Buffer.from(sealed);
      out.write("ff", start + tokenLen * 2, "latin1");
      const vh = await sig.verifyPdf(out, { tsaRoots: [root.der] });
      check("damaged token header: seal still intact, timestamp not ok", vh.status === "intact" && vh.signatures[0].timestamp?.ok === false, `${vh.status} ${JSON.stringify(vh.signatures[0].timestamp || vh.signatures[0].error)}`);
    }

    // ---- seal time: a token that wouldn't read as trusted is never embedded ----
    {
      const before = tsa.requests.length;
      const eSys = await rejection(sig.signPdf(plain, { ...base, timestamp: ts({ roots: undefined }) }));
      check("seal time: a TSA the system doesn't trust is refused (ETSA)", eSys?.code === "ETSA" && /trust/i.test(eSys.message) && tsa.requests.length === before + 1, eSys ? `${eSys.code}: ${eSys.message}` : "resolved");
      const notCa = makeCert({ cn: "Leaf Not A CA", issuer: root.forgeCert, issuerKey: root.forgeKey }); // under the trusted root, no cA
      const forged = makeCert({ cn: "DigiCert Timestamp (forged)", issuer: notCa.forgeCert, issuerKey: notCa.forgeKey, tsa: true });
      tsa.signer = forged; tsa.chain = [notCa, root];
      const eF = await rejection(sig.signPdf(plain, { ...base, timestamp: ts() }));
      check("seal time: TSA certificate under a non-CA certificate is refused (ETSA)", eF?.code === "ETSA", eF ? eF.message : "resolved");
      tsa.signer = tsaCert; tsa.chain = [root]; tsa.time = new Date(Date.UTC(2040, 0, 1));
      const eT = await rejection(sig.signPdf(plain, { ...base, timestamp: ts() }));
      check("seal time: a time outside the TSA certificate's validity is refused (ETSA)", eT?.code === "ETSA", eT ? eT.message : "resolved");
      tsa.time = FAKE_TIME;

      // ---- forged tokens written into the file afterwards: never "trusted" on reading ----
      const f1 = swapToken(sealed, (imprint) => makeToken({ tsaCert: forged, chain: [notCa, root], imprint }));
      const v1f = await sig.verifyPdf(f1, { tsaRoots: [root.der] });
      check("forged: TSA certificate issued by a non-CA certificate is not trusted", v1f.status === "intact" && v1f.signatures[0].timestamp?.ok === true && v1f.signatures[0].timestamp?.trusted === false, JSON.stringify(v1f.signatures[0].timestamp));
      const f2 = swapToken(sealed, (imprint) => makeToken({ tsaCert, chain: [root], imprint, time: new Date(Date.UTC(2040, 0, 1)) }));
      const t2f = (await sig.verifyPdf(f2, { tsaRoots: [root.der] })).signatures[0].timestamp;
      check("time outside the TSA certificate's validity is not trusted", t2f?.ok === true && t2f?.trusted === false, JSON.stringify(t2f));
    }

    // ---- a token bigger than the room set aside: sealed with a second request and more room ----
    {
      tsa.chain = [root, ...Array(24).fill(tsaCert)]; // ~20 KB of certificates in the token
      const before = tsa.requests.length;
      const big = await sig.signPdf(plain, { ...base, timestamp: ts() }).then((b) => ({ b }), (e) => e);
      const vb = big?.b && (await sig.verifyPdf(big.b, { tsaRoots: [root.der] }));
      check("big token (> 16 KB): sealed, B-T trusted", !!vb && vb.status === "intact" && vb.signatures[0].timestamp?.trusted === true && tokenSize(big.b) > 16384, big?.b ? `${tokenSize(big.b)} B token, ${vb.status}` : `${big?.code}: ${big?.message}`);
      check("big token: one more request, no more", tsa.requests.length === before + 2, `${tsa.requests.length - before} requests`);
      tsa.chain = [root];
    }

    // ---- TSA failures: ETSA, nothing embedded ----
    for (const mode of ["badImprint", "badNonce", "rejected", "http500"]) {
      tsa.mode = mode;
      const e = await rejection(sig.signPdf(plain, { ...base, timestamp: ts() }));
      check(`TSA ${mode}: rejects with ETSA`, e?.code === "ETSA", e ? `${e.code}: ${e.message}` : "resolved");
    }
    tsa.mode = "hang";
    const t1 = Date.now();
    const eHang = await rejection(sig.signPdf(plain, { ...base, timestamp: ts({ timeoutMs: 400 }) }));
    check("TSA hangs: ETSA within the timeout", eHang?.code === "ETSA" && Date.now() - t1 < 3000, `${Date.now() - t1} ms, ${eHang?.message}`);
    tsa.mode = "endless";
    const t2 = Date.now();
    const eBig = await rejection(sig.signPdf(plain, { ...base, timestamp: ts({ timeoutMs: 3000 }) }));
    check("TSA answer never ends: ETSA 'too large' long before the timeout", eBig?.code === "ETSA" && /too large/.test(eBig.message) && Date.now() - t2 < 1500, `${Date.now() - t2} ms, ${eBig?.message}`);
    await new Promise((r) => setTimeout(r, 100));
    check("TSA answer never ends: the connection is closed", !!tsa.endlessClosedAt && tsa.endlessClosedAt - t2 < 1500, String(tsa.endlessClosedAt && tsa.endlessClosedAt - t2));
    const eDown = await rejection(sig.signPdf(plain, { ...base, timestamp: ts({ url: "http://127.0.0.1:9/" }) }));
    check("TSA unreachable: ETSA", eDown?.code === "ETSA", eDown?.message);
    tsa.mode = "ok";

    // ---- the store (seal.js): ETSA survives its localized errors, so main can ask ----
    {
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-tsa-store-"));
      try {
        const store = createSeal({ dir, useOs: false, lang: () => "ko", tsa: { url: tsa.url, timeoutMs: 1000, roots: [root.der] } });
        await store.createIdentity({ name: "홍길동" });
        const before = tsa.requests.length;
        const offOut = await store.sign(plain, {});
        check("store: without timestamp: true, no request", tsa.requests.length === before && !(await sig.verifyPdf(offOut)).signatures[0].timestamp);
        const onOut = await store.sign(plain, { timestamp: true });
        check("store: timestamp: true -> B-T", tsa.requests.length === before + 1 && (await sig.verifyPdf(onOut, { tsaRoots: [root.der] })).signatures[0].timestamp?.trusted === true);
        tsa.mode = "http500";
        const e = await rejection(store.sign(plain, { timestamp: true }));
        check("store: TSA failure rejects as ETSA (localized)", e?.code === "ETSA" && /^ETSA: 시간 인증 서버/.test(e.message), e?.message);
        tsa.mode = "ok";
      } finally { fs.rmSync(dir, { recursive: true, force: true }); }
    }

    // ---- optional: the real DigiCert TSA ----
    if (process.env.TSA_LIVE === "1") {
      const live = await sig.signPdf(plain, { ...base, timestamp: { url: "http://timestamp.digicert.com" } });
      const vl = await sig.verifyPdf(live);
      const tl = vl.signatures[0].timestamp;
      check("live DigiCert: ok, trusted by the system roots, recent", vl.status === "intact" && tl?.ok && tl.trusted && Math.abs(tl.at - Date.now()) < 300e3, JSON.stringify(tl));
    }
  } finally {
    await tsa.close();
  }
  const failed = results.filter((r) => !r.ok);
  console.log(`\n${results.length - failed.length}/${results.length} timestamp checks passed`);
  process.exit(failed.length ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });
