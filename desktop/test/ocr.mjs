// The OCR addon (native/sw_ocr.node, built by `npm run build:ocr` from rust/crates/sw-ocr-node) in plain node:
// a PNG of a phone number drawn in Chromium is read back with a box on every char; a non-image is "failed".
// Vision on a Mac (no model files), PaddleOCR elsewhere (rust/crates/sw-ocr/models, or SW_OCR_MODELS).
//
//   node test/ocr.mjs
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const { chromium } = require("playwright");

let fails = 0;
const ok = (cond, what) => { console.log(`${cond ? "ok  " : "FAIL"} ${what}`); if (!cond) fails++; };

function chromiumPath() {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  const cache = path.join(os.homedir(), "Library", "Caches", "ms-playwright");
  if (!fs.existsSync(cache)) return undefined;
  for (const d of fs.readdirSync(cache).filter((x) => /^chromium-\d+$/.test(x)).sort().reverse()) {
    for (const arch of ["chrome-mac-arm64", "chrome-mac", "chrome-mac-x64"]) {
      const p = path.join(cache, d, arch, "Google Chrome for Testing.app", "Contents", "MacOS", "Google Chrome for Testing");
      if (fs.existsSync(p)) return p;
    }
  }
  return undefined;
}

// the same drawing the Android test does in its WebView (mobile/test/android.mjs)
export const DRAW_NUMBERS = `(() => {
  const c = document.createElement("canvas"); c.width = 1200; c.height = 200;
  const g = c.getContext("2d"); g.fillStyle = "#fff"; g.fillRect(0, 0, c.width, c.height);
  g.fillStyle = "#000"; g.font = "40px sans-serif"; g.textBaseline = "middle"; g.fillText("휴대폰 010-1234-5678", 60, 100);
  return c.toDataURL("image/png");
})()`;

const browser = await chromium.launch({ executablePath: chromiumPath() });
const page = await browser.newPage();
const png = Buffer.from((await page.evaluate(DRAW_NUMBERS)).split(",")[1], "base64");
await browser.close();

const addonPath = path.join(DESKTOP, "native", "sw_ocr.node");
ok(fs.existsSync(addonPath), "native/sw_ocr.node is built");
if (fs.existsSync(addonPath)) {
  const ocr = require(addonPath);
  ocr.init();
  const t0 = performance.now();
  const v = JSON.parse(await ocr.readPage(png, []));
  console.log(`     ${v.engine}: ${Math.round(performance.now() - t0)} ms, ${JSON.stringify(v.text)}`);
  ok(typeof v.text === "string" && v.text.includes("010-1234-5678"), "the drawn phone number is read");
  ok(Array.isArray(v.boxes) && v.boxes.length === [...v.text].length, "one box per char");
  const at = [...v.text].join("").indexOf("010-1234-5678");
  ok(at >= 0 && v.boxes.slice(at, at + 13).every((b) => Array.isArray(b) && b.length === 8), "every digit has a box");
  ok(v.width === 1200 && v.height === 200, "the image size comes back");
  let err = null;
  try { await ocr.readPage(Buffer.from("nope"), []); } catch (e) { err = e; }
  ok(err && /^failed: /.test(err.message), `a non-image is rejected as failed (${err?.message})`);
}
console.log(fails ? `${fails} failed` : "all passed");
process.exit(fails ? 1 : 0);
