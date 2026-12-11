// The macOS half of the default PDF app guide in plain node: the freshly built addon (native/sw_ocr.node).
//
//   node test/defaultapp-mac.mjs
//
// pdfHandler() is read-only. setPdfHandler() changes the real default, so it runs only with PDFE_TEST_SET_DEFAULT=1:
// never on the owner's Mac (use another macOS user or a VM, and restore the default afterwards).
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

if (process.platform !== "darwin") { console.log("skip: macOS only"); process.exit(0); }
const require = createRequire(import.meta.url);
const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const addon = require(path.join(DESKTOP, "native", "sw_ocr.node"));

let fails = 0;
const ok = (cond, what) => { console.log(`${cond ? "ok  " : "FAIL"} ${what}`); if (!cond) fails++; };
const real = (p) => { try { return fs.realpathSync(p); } catch { return p; } };

ok(typeof addon.pdfHandler === "function", "pdfHandler is exported");
ok(typeof addon.setPdfHandler === "function", "setPdfHandler is exported");
if (typeof addon.pdfHandler === "function") {
  const h = addon.pdfHandler();
  console.log(`     pdfHandler() = ${JSON.stringify(h)}`);
  ok(typeof h === "string" && real(h) === real("/Applications/Sealworks.app"), "pdfHandler() is /Applications/Sealworks.app");
}
if (process.env.PDFE_TEST_SET_DEFAULT === "1" && typeof addon.setPdfHandler === "function") {
  const before = addon.pdfHandler();
  const target = process.env.PDFE_TEST_SET_APP || "/Applications/Sealworks.app";
  const p = addon.setPdfHandler(target);
  ok(p instanceof Promise, "setPdfHandler returns a Promise");
  await p;
  ok(real(addon.pdfHandler()) === real(target), "the default is the app that was set");
  if (before && real(before) !== real(target)) await addon.setPdfHandler(before);
} else {
  console.log("skip setPdfHandler (set PDFE_TEST_SET_DEFAULT=1 on a throwaway macOS user)");
}
process.exit(fails ? 1 : 0);
