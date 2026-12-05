// A fake RFC 3161 time server on 127.0.0.1 for the seal timestamp tests: a test root, a TSA
// certificate (EKU timeStamping) under it, and real signed tokens. Modes: ok, badImprint, badNonce,
// rejected, http500, hang, endless (an answer that never ends). `requests` records what each request
// carried.
import crypto from "node:crypto";
import http from "node:http";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const forge = require("node-forge");
const der = require(path.join(DESKTOP, "src", "der.js"));
const sig = require(path.join(DESKTOP, "src", "pdfsig.js"));

export const OID = {
  signedData: "1.2.840.113549.1.7.2", tstInfo: "1.2.840.113549.1.9.16.1.4", contentType: "1.2.840.113549.1.9.3",
  messageDigest: "1.2.840.113549.1.9.4", sha256: "2.16.840.1.101.3.4.2.1", sha256WithRSA: "1.2.840.113549.1.1.11",
  policy: "1.2.3.4.5.6",
};
export const FAKE_TIME = new Date(Date.UTC(2026, 11, 3, 2, 30, 15));

export function makeCert({ cn, issuer, issuerKey, ca, tsa }) {
  const keys = forge.pki.rsa.generateKeyPair(2048);
  const c = forge.pki.createCertificate();
  c.publicKey = keys.publicKey;
  // positive with no leading zero byte, like src/pki.js: newer OpenSSL refuses a non-minimal INTEGER
  const serial = crypto.randomBytes(9);
  serial[0] = (serial[0] & 0x3f) | 0x40;
  c.serialNumber = serial.toString("hex");
  c.validity.notBefore = new Date(Date.UTC(2025, 0, 1));
  c.validity.notAfter = new Date(Date.UTC(2035, 0, 1));
  c.setSubject([{ shortName: "CN", value: cn }]);
  c.setIssuer(issuer ? issuer.subject.attributes : [{ shortName: "CN", value: cn }]);
  const exts = [{ name: "basicConstraints", cA: !!ca, critical: true }];
  if (ca) exts.push({ name: "keyUsage", keyCertSign: true, cRLSign: true, critical: true });
  if (tsa) exts.push({ name: "keyUsage", digitalSignature: true, critical: true }, { name: "extKeyUsage", timeStamping: true, critical: true });
  c.setExtensions(exts);
  c.sign(issuerKey || keys.privateKey, forge.md.sha256.create());
  const certDer = Buffer.from(forge.asn1.toDer(forge.pki.certificateToAsn1(c)).getBytes(), "binary");
  new crypto.X509Certificate(certDer); // a certificate this Node can't read would fail the tests far from here
  const keyPem = forge.pki.privateKeyToPem(keys.privateKey);
  return { forgeCert: c, forgeKey: keys.privateKey, der: certDer, key: crypto.createPrivateKey(keyPem) };
}

const genTime = (d) => der.tlv(0x18, Buffer.from(d.toISOString().replace(/[-:T]/g, "").replace(/\.\d+Z$/, "Z"), "latin1"));

export function makeToken({ tsaCert, chain, imprint, nonce, time = FAKE_TIME }) {
  const ci = sig.certInfo(tsaCert.der);
  const tst = der.seq(
    der.int(1), der.oid(OID.policy),
    der.seq(der.seq(der.oid(OID.sha256), der.nul()), der.octet(imprint)),
    der.int(crypto.randomBytes(8).fill(0x11, 0, 1)), genTime(time),
    ...(nonce ? [der.int(nonce)] : []),
  );
  const attrs = [
    der.seq(der.oid(OID.contentType), der.set(der.oid(OID.tstInfo))),
    der.seq(der.oid(OID.messageDigest), der.set(der.octet(crypto.createHash("sha256").update(tst).digest()))),
  ].sort(Buffer.compare);
  const signature = crypto.sign("sha256", der.tlv(0x31, attrs), { key: tsaCert.key, padding: crypto.constants.RSA_PKCS1_PADDING });
  const sha = der.seq(der.oid(OID.sha256));
  const signerInfo = der.seq(der.int(1), der.seq(ci.issuerRaw, ci.serialRaw), sha, der.tlv(0xa0, attrs), der.seq(der.oid(OID.sha256WithRSA), der.nul()), der.octet(signature));
  const sd = der.seq(der.int(3), der.set(sha), der.seq(der.oid(OID.tstInfo), der.ctx(0, der.octet(tst))), der.ctx(0, tsaCert.der, ...chain.map((c) => c.der)), der.set(signerInfo));
  return der.seq(der.oid(OID.signedData), der.ctx(0, sd));
}

function parseRequest(body) {
  const [version, mi, ...rest] = der.children(der.read(body));
  const [alg, hash] = der.children(mi);
  const nonceNode = rest.find((n) => n.cls === 0 && n.tag === 2);
  return { version: der.value(version)[0], alg: der.oidString(der.children(alg)[0]), imprint: der.octets(hash), nonce: nonceNode ? der.value(nonceNode) : null, certReq: rest.some((n) => n.cls === 0 && n.tag === 1) };
}

// state.signer / state.chain / state.time can be swapped between requests (forged chains, expired certificates)
export async function fakeTsa({ root, tsaCert }) {
  const state = { mode: "ok", requests: [], signer: tsaCert, chain: [root], time: FAKE_TIME };
  const server = http.createServer((req, res) => {
    const parts = [];
    req.on("data", (c) => parts.push(c));
    req.on("end", () => {
      const body = Buffer.concat(parts);
      let q;
      try { q = parseRequest(body); } catch { res.writeHead(400).end(); return; }
      state.requests.push({ ...q, contentType: req.headers["content-type"], size: body.length });
      if (state.mode === "hang") return; // never answers
      if (state.mode === "http500") { res.writeHead(500).end(); return; }
      if (state.mode === "endless") {
        res.writeHead(200, { "Content-Type": "application/timestamp-reply" });
        const chunk = Buffer.alloc(16384, 0x30);
        const timer = setInterval(() => res.write(chunk), 5);
        res.on("close", () => { clearInterval(timer); state.endlessClosedAt = Date.now(); });
        return;
      }
      let resp;
      if (state.mode === "rejected") resp = der.seq(der.seq(der.int(2)));
      else {
        const imprint = state.mode === "badImprint" ? crypto.randomBytes(32) : q.imprint;
        const nonce = state.mode === "badNonce" ? Buffer.from([0x01, 0x02]) : q.nonce;
        resp = der.seq(der.seq(der.int(0)), makeToken({ tsaCert: state.signer, chain: state.chain, imprint, nonce, time: state.time }));
      }
      res.writeHead(200, { "Content-Type": "application/timestamp-reply" }).end(resp);
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  state.url = `http://127.0.0.1:${server.address().port}/`;
  state.close = () => { server.closeAllConnections?.(); return new Promise((r) => server.close(r)); };
  return state;
}

