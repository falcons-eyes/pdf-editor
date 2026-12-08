// Builds apple/build/www/, the page the Mac and iPhone/iPad apps carry (served in the app at app://sealworks/):
//   1. the offline page, assembled exactly like the desktop app (desktop/scripts/build-page.mjs, run from a patched copy
//      so it writes here and resolves its packages from mobile/node_modules; desktop/ itself is never written to)
//   2. the same strict CSP <meta> as the Android app, and the Apple `desktop` shim (apple/web/apple-desktop.js) before
//      the page script
//   3. the seal: desktop/src/{seal,pdfsig,pki,der,pdfobj}.js bundled for the web view, as Android does it
//      (mobile/src/seal/*: Node stand-ins and the worker), the key store answered in Swift (apple/Shared/SealKeys.swift)
//   4. the shared native-frame scripts (web/native-frame/), which the frames inject themselves
//
//   node apple/scripts/build-www.mjs
// Design: docs/superpowers/specs/2026-12-08-apple-native-app-design.md.
import fs from "node:fs";
import path from "node:path";
import { createRequire } from "node:module";
import { pathToFileURL, fileURLToPath } from "node:url";

const APPLE = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = path.resolve(APPLE, "..");
const MOBILE = path.join(ROOT, "mobile");
const DESKTOP = path.join(ROOT, "desktop");
const WWW = path.join(APPLE, "build", "www");
const fail = (m) => { console.error(`build-www: ${m}`); process.exit(1); };
if (!fs.existsSync(path.join(MOBILE, "node_modules", "esbuild"))) fail("mobile/node_modules is missing: run `npm ci` in mobile/ first");
const requireMobile = createRequire(path.join(MOBILE, "package.json"));
const esbuild = requireMobile("esbuild");

// The Android app's policy (mobile/scripts/build-www.mjs), which is the desktop app's: nothing leaves the device;
// workers only from the app itself (pdf.js, the seal worker).
const CSP = [
  "default-src 'self'",
  "script-src 'self' 'unsafe-inline'",
  "style-src 'self' 'unsafe-inline'",
  "img-src 'self' data: blob:",
  "font-src 'self' data:",
  "connect-src 'self' data: blob:",
  "worker-src 'self' blob:",
  "media-src 'self' data: blob:",
  "object-src 'none'",
  "frame-src 'none'",
  "base-uri 'self'",
  "form-action 'none'",
].join("; ");

// bare imports in desktop/src resolve from mobile/node_modules (never desktop/node_modules)
const fromMobile = {
  name: "from-mobile",
  setup(build) {
    build.onResolve({ filter: /^[^./]/ }, async (args) => {
      if (args.pluginData === "from-mobile" || !args.importer.startsWith(DESKTOP + path.sep)) return undefined;
      const r = await build.resolve(args.path, { resolveDir: MOBILE, kind: args.kind, pluginData: "from-mobile" });
      return r.errors.length ? { errors: r.errors } : r;
    });
  },
};
// pdfsig.js reads tls.rootCertificates to check a seal's trusted-time token: the bundle carries this Node's list, so
// the apps trust exactly the timestamp authorities desktop trusts (as on Android)
const tlsRoots = {
  name: "tls-roots",
  setup(build) {
    build.onResolve({ filter: /^node:tls$/ }, () => ({ path: "tls-roots", namespace: "sealworks" }));
    build.onLoad({ filter: /^tls-roots$/, namespace: "sealworks" }, async () => {
      const { rootCertificates } = await import("node:tls");
      return { contents: `module.exports = { rootCertificates: ${JSON.stringify(rootCertificates)} };`, loader: "js" };
    });
  },
};
const SEAL_SRC = path.join(MOBILE, "src", "seal");
const nodeAliases = {
  "node:crypto": path.join(SEAL_SRC, "node-crypto.js"),
  crypto: path.join(SEAL_SRC, "node-crypto.js"),
  "node:fs": path.join(SEAL_SRC, "node-fs.cjs"),
  "node:path": path.join(SEAL_SRC, "node-path.cjs"),
  "node:util": path.join(SEAL_SRC, "node-util.cjs"),
  buffer: path.join(MOBILE, "node_modules", "buffer", "index.js"),
};

async function buildSeal() {
  fs.mkdirSync(path.join(WWW, "seal"), { recursive: true });
  const r = await esbuild.build({
    entryPoints: [path.join(SEAL_SRC, "entry.js")],
    outfile: path.join(WWW, "seal", "seal-core.js"),
    bundle: true, format: "iife", globalName: "SealworksSeal", platform: "browser", target: "es2022",
    minify: true, legalComments: "eof", logLevel: "warning", metafile: true,
    alias: nodeAliases,
    inject: [path.join(SEAL_SRC, "globals.js")],
    define: { global: "globalThis" },
    plugins: [tlsRoots, fromMobile],
  });
  const inputs = Object.keys(r.metafile.inputs);
  const bad = inputs.filter((f) => /(^|\/)node:/.test(f));
  if (bad.length) fail(`node built-ins left in the seal bundle: ${bad.join(", ")}`);
  for (const f of ["seal.js", "pdfsig.js", "pki.js", "der.js", "pdfobj.js"]) {
    if (!inputs.some((i) => i.endsWith(`desktop/src/${f}`))) fail(`desktop/src/${f} is not in the seal bundle`);
  }
  // the worker is Android's: it talks to the native key store at /_sealworks/<op> (same origin), which the Apple apps
  // answer in their app:// scheme handler
  fs.copyFileSync(path.join(SEAL_SRC, "seal-worker.js"), path.join(WWW, "seal", "seal-worker.js"));
  console.log(`seal: seal/seal-core.js (${(fs.statSync(path.join(WWW, "seal", "seal-core.js")).size / 1024).toFixed(0)} KB)`);
}

async function addAppleLicenses() {
  const { addLicenses } = await import(pathToFileURL(path.join(DESKTOP, "scripts", "licenses.mjs")).href);
  const n = addLicenses({ out: path.join(WWW, "licenses"), require: requireMobile, entries: [
    { pkg: "@noble/curves", name: "@noble/curves", license: "MIT" },
    { pkg: "@noble/hashes", name: "@noble/hashes", license: "MIT" },
    { pkg: "buffer", name: "buffer", license: "MIT" },
    { pkg: "base64-js", from: "buffer", name: "base64-js", license: "MIT" },
    { pkg: "ieee754", from: "buffer", name: "ieee754", license: "BSD-3-Clause" },
    { pkg: "path-browserify", name: "path-browserify", license: "MIT" },
  ] });
  console.log(`licenses: ${n} documents (with the seal's components)`);
}

async function buildPage() {
  // 1. desktop's page assembly, retargeted
  const src = fs.readFileSync(path.join(DESKTOP, "scripts", "build-page.mjs"), "utf8");
  let patched = src;
  const swap = (from, to) => {
    const n = patched.split(from).length - 1;
    if (n !== 1) fail(`desktop/scripts/build-page.mjs changed: expected one \`${from}\`, found ${n}`);
    patched = patched.replace(from, () => to);
  };
  swap("const require = createRequire(import.meta.url);", `const require = createRequire(${JSON.stringify(path.join(MOBILE, "package.json"))});`);
  swap("const HERE = path.dirname(fileURLToPath(import.meta.url));", `const HERE = ${JSON.stringify(path.join(DESKTOP, "scripts"))};`);
  swap('const OUT = path.join(DESKTOP, "app");', `const OUT = ${JSON.stringify(WWW)};`);
  const tmpDir = path.join(APPLE, "build", ".tmp");
  fs.mkdirSync(tmpDir, { recursive: true });
  const tmp = path.join(tmpDir, "build-page.patched.mjs");
  fs.writeFileSync(tmp, patched);
  await import(pathToFileURL(tmp).href + `?t=${Date.now()}`);
  fs.rmSync(path.join(WWW, "icon.png"), { force: true }); // desktop's Linux window icon

  // 2. CSP + shim before the page's own scripts
  const index = path.join(WWW, "index.html");
  let html = fs.readFileSync(index, "utf8");
  const head = html.indexOf("</head>");
  const firstScript = html.search(/<script\b(?![^>]*type="application\/json")/i);
  if (head < 0 || (firstScript >= 0 && firstScript < head)) fail("unexpected page skeleton (</head> missing or a script before it)");
  html = html.slice(0, head)
    + `<meta http-equiv="Content-Security-Policy" content="${CSP}">`
    + `<meta name="color-scheme" content="light dark">`
    + `<script src="apple-desktop.js"></script>`
    + html.slice(head);
  fs.writeFileSync(index, html);

  await esbuild.build({
    entryPoints: [path.join(APPLE, "web", "apple-desktop.js")],
    outfile: path.join(WWW, "apple-desktop.js"),
    bundle: true, format: "iife", platform: "browser", target: "es2022", minify: false, logLevel: "warning",
  });

  // 4. the shared mirror scripts, as they are; each frame injects its adapter and these as user scripts
  fs.mkdirSync(path.join(WWW, "native-frame"), { recursive: true });
  for (const f of ["core.js", "panel.js", "overlays.js"]) fs.copyFileSync(path.join(ROOT, "web", "native-frame", f), path.join(WWW, "native-frame", f));

  await addAppleLicenses();

  // nothing in www/ may point at the network (the page check is build-page's; this covers ours)
  for (const f of ["index.html", "apple-desktop.js", "native-frame/core.js", "native-frame/panel.js", "native-frame/overlays.js"]) {
    const text = fs.readFileSync(path.join(WWW, f), "utf8");
    const remote = text.match(/<(script|link|img|iframe)\b[^>]*(src|href)="(https?:)?\/\/[^"]*"/gi);
    if (remote) fail(`remote resources in www/${f}:\n  ${remote.join("\n  ")}`);
  }
}

await buildPage();
await buildSeal();
fs.rmSync(path.join(APPLE, "build", ".tmp"), { recursive: true, force: true });
console.log(`www: ${path.relative(ROOT, WWW)}`);
