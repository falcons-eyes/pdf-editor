// electron-builder config for the GitHub Mac DMG signed with a Developer ID and notarized: `npm run dist:mac-devid`.
// The release workflow uses it in place of dist:mac once the Developer ID secrets are configured (see
// .github/workflows/release.yml); without them the DMG stays ad-hoc signed and the first launch needs "Open Anyway".
// It is package.json's "build" with the ad-hoc identity taken out and the hardened runtime on (notarization needs it):
//
//   CSC_LINK / CSC_KEY_PASSWORD   the "Developer ID Application" certificate (.p12) and its password; electron-builder
//                                 imports it into a temporary keychain. Locally: leave both unset and the identity is
//                                 found in the login keychain (CSC_IDENTITY_AUTO_DISCOVERY must not be "false")
//   DEVID_IDENTITY                optional: which identity, e.g. "Falcon Eyes Inc. (TEAMID)" (without the
//                                 "Developer ID Application: " prefix), when the keychain has more than one
//   APPLE_API_KEY                 path to the App Store Connect API key (.p8) that notarizes the app
//   APPLE_API_KEY_ID / APPLE_API_ISSUER   its key ID and issuer ID
//   DEVID_SKIP_NOTARIZE=1         a local signing check that is not notarized (nothing to give to anyone)
//
// Entitlements: electron-builder's own default (allow-jit and allow-unsigned-executable-memory for V8, and
// disable-library-validation, which the smoke test's re-signed copy needs), the same file the ad-hoc DMG embeds.
const build = structuredClone(require("./package.json").build);
const env = process.env;

// the DMG's ad-hoc identity "-" must not stop electron-builder from using the Developer ID
delete build.mac.identity;
if (env.DEVID_IDENTITY) build.mac.identity = env.DEVID_IDENTITY;
build.mac.hardenedRuntime = true;
// only a "Developer ID Application" identity: without "distribution" electron-builder falls back to an "Apple
// Development" certificate, which Gatekeeper rejects. No such identity is an error, not an unsigned DMG
build.mac.type = "distribution";
build.forceCodeSigning = true;
// …and electron-builder also takes any certificate whose name has no Apple prefix ("Apple Development: …" included)
// as a Developer ID, so check what actually signed the app (in CI the temporary keychain holds only the Developer ID)
build.afterSign = async (ctx) => {
  if (ctx.electronPlatformName !== "darwin") return;
  const app = require("node:path").join(ctx.appOutDir, `${ctx.packager.appInfo.productFilename}.app`);
  const out = require("node:child_process").spawnSync("codesign", ["-dvv", app], { encoding: "utf8" });
  const info = `${out.stdout}${out.stderr}`;
  if (!/^Authority=Developer ID Application: /m.test(info) || !/flags=.*runtime/.test(info)) {
    throw new Error(`${app} is not signed with a Developer ID and the hardened runtime:\n${info.split("\n").filter((l) => /^(Authority|TeamIdentifier|CodeDirectory)/.test(l)).join("\n")}`);
  }
};

// a Developer ID DMG that isn't notarized still shows the warning it exists to remove: stop early
const notary = ["APPLE_API_KEY", "APPLE_API_KEY_ID", "APPLE_API_ISSUER"];
if (env.DEVID_SKIP_NOTARIZE === "1") build.mac.notarize = false;
else if (notary.some((k) => !env[k])) {
  throw new Error(`dist:mac-devid notarizes the app: set ${notary.join(", ")} (an App Store Connect API key), or DEVID_SKIP_NOTARIZE=1 for a local signing check`);
}

module.exports = build;
