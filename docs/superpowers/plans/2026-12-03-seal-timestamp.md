# Seal timestamp (PAdES B-T, opt-in) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When the user turns it on, a desktop seal carries an RFC 3161 signature timestamp from DigiCert, and the verify view shows that time.

**Architecture:** A new `desktop/src/tsa.js` requests and checks timestamp tokens. `pdfsig.js` puts the token in the signer's unsignedAttrs when `signPdf` gets `timestamp`, and `verifyCms` reads it back. Main asks once, natively, when the TSA fails. The page keeps an opt-in pref and passes `timestamp: true`.

**Tech Stack:** Node crypto, own DER helpers (`desktop/src/der.js`), Electron main `fetch`, pdf-lib/@signpdf (unchanged).

**Spec:** `docs/superpowers/specs/2026-12-03-seal-timestamp-design.md`

## Global Constraints

- Off by default. With it off, no network request is made.
- Only the TimeStampReq is sent: SHA-256 of the signature value, a random nonce, certReq=true.
- TSA: `http://timestamp.digicert.com`. Timeout 10 s.
- A TSA failure never silently yields an un-timestamped seal: main asks "seal without time / cancel".
- Desktop only (macOS, Windows). Android and Rust `sw-seal` are untouched.
- A broken or untrusted token never changes the seal's status; it is reported on the signature as `timestamp`.

## Review Focus

1. TSA answers with a token for a different hash or nonce: must reject (ETSA), not embed.
2. TSA hangs: sign fails within the timeout instead of freezing the save.
3. Token bytes altered inside `/Contents` (outside the ByteRange): seal stays intact, `timestamp.ok` is false.
4. Batch sealing with the network down: one question, not one per file.
5. Mobile build: the toggle is hidden (no `canTimestamp`), sign options with `timestamp` are ignored.

---

### Task 1: tsa.js + pdfsig timestamp (sign and verify)

**Files:** Create `desktop/src/tsa.js`. Modify `desktop/src/pdfsig.js`. Test `desktop/test/seal.mjs` (fake TSA on 127.0.0.1).

**Interfaces:**
- `requestTimestamp(sigValue: Buffer, { url, fetch?, timeoutMs? = 10000 }): Promise<Buffer>` → TimeStampToken DER; throws `code: "ETSA"`.
- `readTimestamp(token: Buffer, sigValue: Buffer, { roots? }): { ok, at, by, trusted, error? }`.
- `signPdf(input, { ..., timestamp?: { url, fetch?, timeoutMs?, roots? } })`.
- verify result signature info gains `timestamp?: { ok, at, by, trusted, error? }`.

- [ ] Tests first: signed with fake TSA → `timestamp.ok && trusted (fake root) && at == fake time`; status intact; TSA closed port → rejects ETSA; wrong imprint → ETSA; wrong nonce → ETSA; hang → ETSA within timeout; no `timestamp` → 0 requests; token byte flipped in `/Contents` → status intact, `timestamp.ok === false`; untrusted root → `trusted === false`.
- [ ] Run `node test/seal.mjs`, watch them fail.
- [ ] Implement; rerun until all pass.

### Task 2: main, preload, page, wording

**Files:** `desktop/src/seal.js`, `desktop/src/main.js`, `desktop/src/preload.js`, `web/pdf-editor.html`, `desktop/build/entitlements.mas.plist`, `desktop/README.md`, `README.md`, `README.ko.md`, `docs/appstore/metadata.md`.

- [ ] `seal.sign(pdf, { timestamp: true })` → pdfsig with `{ url: TSA_URL, fetch }`.
- [ ] main: on ETSA ask `confirmNative(tsaFailQ, tsaFailD, tsaWithout)`; yes → sign without and skip the TSA for 2 minutes; no → ECANCELED.
- [ ] preload: pass `timestamp`; `seal.canTimestamp = true`.
- [ ] page: pref `sealTimestamp` (default false), checkbox in the sealer's main view (only with `S.seal.canTimestamp`), `sealOpts()` used by the four sign calls, verify row "시각 인증".
- [ ] MAS entitlement `com.apple.security.network.client`; docs say "offline by default; with trusted time on, only the signature's hash goes to DigiCert".
- [ ] Run `npm test` (seal, unit, smoke) and `node test/workflows-seal.mjs`.
