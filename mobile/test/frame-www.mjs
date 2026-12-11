// Checks the native frame's files in mobile/www/ after scripts/build-www.mjs: the adapter and the shared mirror
// scripts are shipped as is, loaded in order (the shim, then the adapter, then the page), and the CSP is unchanged.
//
//   npm run test:frame-www      (builds www/ first)
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const MOBILE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(MOBILE, "..");
const WWW = path.join(MOBILE, "www");
let fail = 0;
const check = (name, ok, detail = "") => { if (!ok) fail++; console.log(`${ok ? "ok  " : "FAIL"} ${name}${!ok && detail ? ` (${detail})` : ""}`); };
const same = (a, b) => fs.existsSync(a) && fs.existsSync(b) && fs.readFileSync(a).equals(fs.readFileSync(b));

const html = fs.readFileSync(path.join(WWW, "index.html"), "utf8");
const shim = html.indexOf('<script src="android-desktop.js"></script>');
const adapter = html.indexOf('<script src="android-frame.js"></script>');
const firstPage = html.slice(Math.max(shim, adapter) + 1).search(/<script\b(?![^>]*src="android-)(?![^>]*type="application\/json")/i);
check("index.html: the shim, then the adapter, before the page's scripts", shim >= 0 && adapter > shim && firstPage >= 0, `shim ${shim}, adapter ${adapter}`);
for (const f of ["core.js", "panel.js"]) {
  check(`www/native-frame/${f} is web/native-frame/${f} as is`, same(path.join(WWW, "native-frame", f), path.join(ROOT, "web", "native-frame", f)));
}
check("www/native-frame/overlays.js is not shipped in phase 1", !fs.existsSync(path.join(WWW, "native-frame", "overlays.js")));
check("www/android-frame.js is mobile/src/android-frame.js as is", same(path.join(WWW, "android-frame.js"), path.join(MOBILE, "src", "android-frame.js")));
// the CSP build-www.mjs writes (read from its source: importing it would run the build)
const cspSrc = /export const CSP = (\[[\s\S]*?\])\.join\("; "\);/.exec(fs.readFileSync(path.join(MOBILE, "scripts", "build-www.mjs"), "utf8"))?.[1];
const CSP = cspSrc ? JSON.parse(cspSrc.replace(/,\s*\]$/, "]")).join("; ") : null;
const meta = /<meta http-equiv="Content-Security-Policy" content="([^"]*)">/.exec(html)?.[1];
check("the CSP is unchanged", !!CSP && meta === CSP, meta);

console.log(`\n${fail ? `${fail} failed` : "all passed"}`);
process.exit(fail ? 1 : 0);
