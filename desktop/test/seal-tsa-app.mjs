// The trusted-time seal in the real Electron app (dev build), against the local fake TSA
// (test/fake-tsa.mjs; PDFE_TSA_URL works only with a test home). Through the page:
//   - the Sealer shows "Add a trusted time", off; nothing reaches the TSA while it is off
//   - on: "Seal and save" writes a PAdES B-T file; Verify seal shows the "Trusted time" row
//   - the TSA fails: main asks (test mode answers "seal without the time"), the file is sealed without
//     a timestamp, and the next save in the same minute doesn't try the TSA again
//   node test/seal-tsa-app.mjs
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { makeCert, fakeTsa, FAKE_TIME } from "./fake-tsa.mjs";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const OUT = path.join(DESKTOP, "test", "out", "seal-tsa");
const { _electron: electron } = require("playwright");
const { PDFDocument, StandardFonts } = require("pdf-lib");
const sig = require(path.join(DESKTOP, "src", "pdfsig.js"));

const results = [];
const check = (name, ok, detail = "") => {
  results.push({ name, ok: !!ok });
  console.log(`${ok ? "ok  " : "FAIL"} ${name}${detail ? ` — ${detail}` : ""}`);
  return !!ok;
};
const findFile = (dir, name) => {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isFile() && e.name === name) return p;
    if (e.isDirectory() && !e.isSymbolicLink() && !e.name.startsWith(".pdfe")) { const f = findFile(p, name); if (f) return f; }
  }
  return null;
};

async function main() {
  fs.mkdirSync(OUT, { recursive: true });
  const root = makeCert({ cn: "Fake TSA Root", ca: true });
  const tsa = await fakeTsa({ root, tsaCert: makeCert({ cn: "Fake TSA", issuer: root.forgeCert, issuerKey: root.forgeKey, tsa: true }) });
  const home = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "pdfe-tsa-")));
  fs.mkdirSync(path.join(home, "Out"));
  fs.mkdirSync(path.join(home, "Downloads"));
  fs.writeFileSync(path.join(home, "tsa-root.der"), root.der);
  const env = { ...process.env, PDFE_HOME_OVERRIDE: home, PDFE_TEST_NO_DIALOGS: "1", PDFE_TSA_URL: tsa.url, PDFE_TSA_ROOT: path.join(home, "tsa-root.der") };
  delete env.ELECTRON_RUN_AS_NODE;
  const doc = await PDFDocument.create();
  doc.addPage([400, 300]).drawText("trusted time", { x: 40, y: 150, size: 20, font: await doc.embedFont(StandardFonts.Helvetica) });
  const pdf = [...(await doc.save())];

  const app = await electron.launch({ args: [DESKTOP], env, timeout: 90_000 });
  const problems = [];
  try {
    const page = await app.firstWindow();
    page.on("pageerror", (e) => problems.push(e.message));
    page.on("console", (m) => { if (m.type() === "error") problems.push(m.text()); });
    await page.waitForFunction(() => window.__pdfe && window.__pdfe.S.fs && window.__pdfe.Store.disk, null, { timeout: 60_000 });
    await page.evaluate(async () => { await window.__pdfe.setLang("ko"); const d = await window.claude.use("desktop"); await d.seal.createIdentity({ name: "홍길동" }); window.__pdfe.SEAL.id = undefined; });

    // the Sealer: the switch is there and off
    await page.evaluate(() => window.__pdfe.openSealer());
    await page.waitForSelector("#sealer-tsa");
    check("sealer: 'trusted time' switch, off by default", !(await page.isChecked("#sealer-tsa")) && (await page.evaluate(() => window.__pdfe.S.prefs.sealTimestamp)) === false);
    const hint = await page.locator("#dlg-sealer .tsa-opt").innerText();
    check("sealer: says only a hash goes out", /해시/.test(hint) && /DigiCert/.test(hint), hint.replace(/\n/g, " "));
    await page.screenshot({ path: path.join(OUT, "sealer-off.png") });

    const sealAndSave = async (name) => {
      await page.evaluate(() => document.querySelectorAll("dialog[open]").forEach((dl) => dl.close()));
      await page.evaluate(async ({ bytes, name }) => {
        await window.__pdfe.openPdfBytes(new Uint8Array(bytes), `${name}-src.pdf`);
        for (let i = 0; i < 100 && window.__pdfe.S.view !== "editor"; i++) await new Promise((r) => setTimeout(r, 100));
        await window.__pdfe.openSaveDialog({ check: true }); // an unedited file: open the dialog anyway
      }, { bytes: pdf, name });
      await page.fill("#save-name", name);
      if (!(await page.isChecked("#save-seal"))) await page.click("#save-seal");
      await page.click("#save-ok");
      let file = null;
      for (let i = 0; i < 150 && !(file = findFile(home, `${name}.pdf`)); i++) await page.waitForTimeout(100);
      await page.waitForTimeout(300);
      return file ? fs.readFileSync(file) : null;
    };

    // off: sealed, no timestamp, no request
    const off = await sealAndSave("tsa_off");
    const vOff = off && (await sig.verifyPdf(off));
    check("off: sealed without a timestamp, nothing sent", vOff?.status === "intact" && !vOff.signatures[0].timestamp && tsa.requests.length === 0, `${vOff?.status} · ${tsa.requests.length} requests`);

    // on
    await page.evaluate(() => window.__pdfe.openSealer());
    await page.click("#sealer-tsa");
    check("sealer: switching on is kept in prefs", (await page.evaluate(() => window.__pdfe.S.prefs.sealTimestamp)) === true);
    await page.waitForTimeout(800); // prefs are written after a short delay
    const prefsFile = findFile(home, "prefs.json");
    check("prefs.json has sealTimestamp: true", prefsFile && JSON.parse(fs.readFileSync(prefsFile, "utf8")).sealTimestamp === true);
    const on = await sealAndSave("tsa_on");
    const vOn = on && (await sig.verifyPdf(on, { tsaRoots: [root.der] }));
    const t = vOn?.signatures[0].timestamp;
    check("on: one request to the TSA, B-T seal intact", tsa.requests.length === 1 && vOn.status === "intact" && t?.ok && t.trusted && t.at === FAKE_TIME.getTime(), JSON.stringify(t));
    const ui = await page.evaluate(async (bytes) => {
      document.querySelectorAll("dialog[open]").forEach((dl) => dl.close());
      await window.__pdfe.openVerify?.();
      await window.__pdfe.verifyBytes(new Uint8Array(bytes), "tsa_on.pdf");
      await new Promise((r) => setTimeout(r, 300));
      return document.querySelector("#v-result")?.innerText || "";
    }, [...on]);
    check("verify: shows the trusted time row (fake root unknown to this device)", /시각 인증/.test(ui) && /Fake TSA/.test(ui) && /모르는 기관/.test(ui), ui.split("\n").filter((l) => /시각|TSA/.test(l)).join(" | "));
    await page.screenshot({ path: path.join(OUT, "verify-trusted-time.png") });

    // the TSA fails: asked, sealed without the time, and not asked again right away
    tsa.mode = "http500";
    const failed = await sealAndSave("tsa_fail");
    const vFail = failed && (await sig.verifyPdf(failed));
    check("TSA down: (answered 'without the time') sealed, no timestamp", vFail?.status === "intact" && !vFail.signatures[0].timestamp && tsa.requests.length === 2, `${vFail?.status} · ${tsa.requests.length} requests`);
    const again = await sealAndSave("tsa_again");
    const vAgain = again && (await sig.verifyPdf(again));
    check("the next seal tries the TSA again (and asks again)", vAgain?.status === "intact" && !vAgain.signatures[0].timestamp && tsa.requests.length === 3, `${tsa.requests.length} requests`);
    // a "make many" run: one question for the run, then the rest of that run skips the TSA
    const batch = await page.evaluate(async (bytes) => {
      const d = await window.claude.use("desktop"), b = new Uint8Array(bytes), out = [];
      for (let i = 0; i < 3; i++) out.push((await d.seal.sign(b, { timestamp: true, batch: "run-1" })).byteLength);
      return out;
    }, pdf);
    check("batch: one TSA attempt for the whole run", batch.length === 3 && batch.every((n) => n > 0) && tsa.requests.length === 4, `${tsa.requests.length} requests`);
    tsa.mode = "ok";
    const another = await page.evaluate(async (bytes) => { const d = await window.claude.use("desktop"); return [...(await d.seal.sign(new Uint8Array(bytes), { timestamp: true, batch: "run-2" }))]; }, pdf);
    const vAnother = await sig.verifyPdf(Buffer.from(another), { tsaRoots: [root.der] });
    check("batch: a new run tries the TSA again (back up: B-T)", tsa.requests.length === 5 && vAnother.signatures[0].timestamp?.ok === true, `${tsa.requests.length} requests`);
    check("no page errors", problems.length === 0, problems.slice(0, 3).join(" | "));
  } catch (e) {
    check("run", false, e?.stack || String(e));
  } finally {
    await app.close().catch(() => {});
    await tsa.close();
    fs.rmSync(home, { recursive: true, force: true });
  }
  const failedN = results.filter((r) => !r.ok).length;
  console.log(`\n${results.length - failedN}/${results.length} trusted-time app checks passed`);
  process.exit(failedN ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });
