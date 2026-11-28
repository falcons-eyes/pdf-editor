// Probe (tests only): Electron 45 safeStorage with Chromium's mock keychain (password "mock_password"),
// so no Keychain item is read or created. Writes a raw blob and an identity store in "os" mode.
const { app, safeStorage } = require("electron");
const fs = require("node:fs"), path = require("node:path");
const out = process.env.PROBE_OUT, desktop = process.env.DESKTOP;
app.setName("SwSealProbe");
app.setPath("userData", path.join(out, "userdata"));
app.commandLine.appendSwitch("use-mock-keychain");
app.whenReady().then(async () => {
  try {
    const blob = safeStorage.encryptString("SGVsbG8gZnJvbSBFbGVjdHJvbiBzYWZlU3RvcmFnZQ==");
    fs.writeFileSync(path.join(out, "mac-mock.bin"), blob);
    const { createSeal } = require(path.join(desktop, "src", "seal.js"));
    const dir = path.join(out, "os-store", "seal");
    fs.rmSync(path.join(out, "os-store"), { recursive: true, force: true });
    const seal = createSeal({ dir, safeStorage, useOs: true, appVersion: "1.3.0" });
    const id = await seal.createIdentity({ name: "Kim Minji", org: "Example Studio", email: "minji@example.com" });
    fs.writeFileSync(path.join(out, "mac-mock.txt"), `${app.getName()} ${process.versions.electron} ${id.protected} ${id.fingerprint}\n`);
  } catch (e) { fs.writeFileSync(path.join(out, "mac-mock.txt"), "ERR " + (e.stack || e.message)); }
  app.quit();
});
