// Builds the OCR addon (rust/crates/sw-ocr-node) and copies it to desktop/native/sw_ocr.node, where main.js
// loads it (asarUnpack keeps it outside app.asar in packaged builds).
//
//   node scripts/build-ocr.mjs                    this machine's platform and architecture
//   node scripts/build-ocr.mjs --universal        macOS: arm64 + x64 built and joined with lipo (DMG and MAS)
//   node scripts/build-ocr.mjs --target <triple>  one Rust target, written to native/<arch>/sw_ocr.node (x64,
//                                                 arm64), e.g. both Windows targets for the Microsoft Store build
//
// Uses rustup's cargo and rustc when rustup is installed (a cross target needs rustup's standard library).
// Windows builds also need the Paddle model files in rust/crates/sw-ocr/models (fetch-models.sh), which
// electron-builder copies to resources/ocr-models.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const DESKTOP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const RUST = path.resolve(DESKTOP, "..", "rust");
const OUT = path.join(DESKTOP, "native", "sw_ocr.node");
const argv = process.argv.slice(2);
const flag = (n) => { const i = argv.indexOf(n); return i >= 0 ? argv[i + 1] : undefined; };

function rustup(tool) {
  try { return execFileSync("rustup", ["which", tool, "--toolchain", "stable"], { encoding: "utf8" }).trim(); } catch { return null; }
}
const cargo = rustup("cargo") || "cargo";
const env = { ...process.env };
const rustc = rustup("rustc");
if (rustc) env.RUSTC = rustc;

function libName(target) {
  const t = target || { darwin: "apple", win32: "windows" }[process.platform] || "linux";
  return /windows/.test(t) ? "sw_ocr_node.dll" : /apple/.test(t) ? "libsw_ocr_node.dylib" : "libsw_ocr_node.so";
}

function build(target) {
  const args = ["build", "--release", "-p", "sw-ocr-node", ...(target ? ["--target", target] : [])];
  console.log(`> ${path.basename(cargo)} ${args.join(" ")}`);
  execFileSync(cargo, args, { cwd: RUST, env, stdio: "inherit" });
  return path.join(RUST, "target", ...(target ? [target] : []), "release", libName(target));
}

// what ships is whatever is in native/ (package.json files: native/**), and main.js prefers native/<arch>/: a
// host or universal build starts from an empty native/; a --target build replaces only native/<arch>/ and drops the
// generic native/sw_ocr.node, so an older build can never ride along
const NATIVE = path.dirname(OUT);
if (flag("--target")) fs.rmSync(OUT, { force: true });
else fs.rmSync(NATIVE, { recursive: true, force: true });
fs.mkdirSync(NATIVE, { recursive: true });
if (argv.includes("--universal")) {
  const parts = ["aarch64-apple-darwin", "x86_64-apple-darwin"].map(build);
  execFileSync("lipo", ["-create", ...parts, "-output", OUT], { stdio: "inherit" });
  done(OUT);
} else if (flag("--target")) {
  const t = flag("--target"), arch = t.startsWith("aarch64") ? "arm64" : t.startsWith("x86_64") ? "x64" : t.split("-")[0];
  const out = path.join(NATIVE, arch, "sw_ocr.node");
  fs.rmSync(path.dirname(out), { recursive: true, force: true });
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.copyFileSync(build(t), out);
  done(out);
} else {
  fs.copyFileSync(build(), OUT);
  done(OUT);
}
// macOS 27's dyld rejects a Mach-O whose LINKEDIT string pool is not 8-byte aligned, and Apple's linker leaves it
// 4-byte aligned when the indirect symbol table has an odd length (see the note in sw-ocr-node/src/defaultapp.rs).
// Catch that here, not when the app starts.
function checkAligned(p) {
  if (process.platform !== "darwin") return;
  let out;
  try { out = execFileSync("otool", ["-l", p], { encoding: "utf8" }); } catch { return; }
  for (const m of out.matchAll(/stroff (\d+)/g)) {
    if (Number(m[1]) % 8) throw new Error(`${p}: the string pool is not 8-byte aligned (stroff ${m[1]}); dyld will refuse it. Change the addon's imports so the indirect symbol count is even (defaultapp.rs).`);
  }
}
function done(p) { checkAligned(p); console.log(`wrote ${path.relative(DESKTOP, p)} (${(fs.statSync(p).size / 1e6).toFixed(1)} MB)`); }
