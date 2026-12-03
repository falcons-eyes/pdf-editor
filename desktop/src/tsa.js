"use strict";
// RFC 3161 time-stamp requests for PAdES B-T signature timestamps (opt-in; the only network use of
// the seal). What goes out: a TimeStampReq with the SHA-256 of the CMS signature value, a random
// nonce and certReq. Nothing about the document or the signer.
//
// requestTimestamp checks the reply before anything is embedded: status granted, a TimeStampToken
// whose TSTInfo carries our imprint and our nonce. The token's own signature and the TSA's
// certificate chain are checked when the PDF is read back (pdfsig.verifyTimestampToken).
const crypto = require("node:crypto");
const der = require("./der");

const TSA_URL = "http://timestamp.digicert.com";
const OID = {
  sha256: "2.16.840.1.101.3.4.2.1",
  signedData: "1.2.840.113549.1.7.2",
  tstInfo: "1.2.840.113549.1.9.16.1.4",
};
const MAX_REPLY = 64 * 1024;

const tsaErr = (message, cause) => Object.assign(new Error(`ETSA: ${message}`), { code: "ETSA", key: "tsa", cause });

/** TSTInfo of a TimeStampToken (ContentInfo SignedData, eContentType id-ct-TSTInfo), as DER nodes. */
function tstInfoOf(token) {
  const [ct, body] = der.children(der.read(token));
  if (der.oidString(ct) !== OID.signedData) throw new Error("the token is not a CMS SignedData");
  const sd = der.children(der.children(body)[0]);
  const [eType, eContent] = der.children(sd[2]);
  if (der.oidString(eType) !== OID.tstInfo) throw new Error("the token holds no TSTInfo");
  const bytes = der.octets(der.children(eContent)[0]);
  const f = der.children(der.read(bytes));
  const [alg, hash] = der.children(f[2]);
  const nonce = f.slice(5).find((n) => n.cls === 0 && n.tag === 2);
  return { bytes, imprintAlg: der.oidString(der.children(alg)[0]), imprint: der.octets(hash), genTime: der.time(f[4]), nonce: nonce ? der.value(nonce) : null };
}

const intEq = (a, b) => {
  const strip = (x) => { let i = 0; while (i < x.length - 1 && x[i] === 0) i++; return x.subarray(i); };
  return strip(Buffer.from(a)).equals(strip(Buffer.from(b)));
};

/**
 * Asks the TSA at `url` to time-stamp `sigValue` (the signature bytes of a CMS SignerInfo).
 * @returns {Promise<Buffer>} the TimeStampToken (DER ContentInfo) to put in unsignedAttrs
 */
async function requestTimestamp(sigValue, { url = TSA_URL, fetch = globalThis.fetch, timeoutMs = 10000 } = {}) {
  if (typeof fetch !== "function") throw tsaErr("no network access in this build");
  const imprint = crypto.createHash("sha256").update(sigValue).digest();
  const nonce = crypto.randomBytes(8);
  nonce[0] = (nonce[0] & 0x7f) | 0x01; // positive, 8 bytes
  const req = der.seq(
    der.int(1),
    der.seq(der.seq(der.oid(OID.sha256), der.nul()), der.octet(imprint)),
    der.int(nonce),
    der.tlv(0x01, Buffer.from([0xff])), // certReq TRUE
  );
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), timeoutMs);
  let reply;
  try {
    const r = await fetch(url, { method: "POST", headers: { "Content-Type": "application/timestamp-query" }, body: req, signal: ctl.signal, redirect: "error" });
    if (!r.ok) throw tsaErr(`the time server answered HTTP ${r.status}`);
    reply = Buffer.from(await r.arrayBuffer());
  } catch (e) {
    if (e?.code === "ETSA") throw e;
    throw tsaErr(ctl.signal.aborted ? `no answer from the time server in ${+(timeoutMs / 1000).toFixed(1)} s` : `can't reach the time server (${String(e?.cause?.code || e?.message || e).slice(0, 120)})`, e);
  } finally {
    clearTimeout(timer);
  }
  if (reply.length > MAX_REPLY) throw tsaErr("the time server's answer is too large");
  try {
    const [statusInfo, tokenNode] = der.children(der.read(reply));
    const status = der.value(der.children(statusInfo)[0]).readUIntBE(0, 1);
    if (status > 1 || !tokenNode) throw new Error(`the time server refused the request (status ${status})`);
    const token = Buffer.from(der.raw(tokenNode));
    const t = tstInfoOf(token);
    if (t.imprintAlg !== OID.sha256 || !t.imprint.equals(imprint)) throw new Error("the time stamp is for other data");
    if (!t.nonce || !intEq(t.nonce, nonce)) throw new Error("the time stamp doesn't answer this request (nonce)");
    return token;
  } catch (e) {
    if (e?.code === "ETSA") throw e;
    throw tsaErr(String(e?.message || e).replace(/^asn1: /, "unreadable answer: "), e);
  }
}

module.exports = { requestTimestamp, tstInfoOf, TSA_URL };
