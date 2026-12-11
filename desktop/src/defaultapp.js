"use strict";
// The default PDF app guide's native side (page: desktop.defaultApp). Pure over its injected deps, so unit
// tests use fakes and nothing here can change the real default.
//
//   kind: "mac" | "win" | "win-store" | null (null: the page gets no desktop.defaultApp at all)
//   check()         -> { state: "yes" | "no" | "unknown" }, never rejects
//   set()           -> macOS only: makes this bundle the default PDF app (the person's tap is the page's)
//   openSettings()  -> Windows: Settings' Default apps, straight to Sealworks where the install allows
//
// macOS compares by path, never by bundle id: dev builds share the DMG's id, so a dev copy must never count
// as "this app" nor be offered.
const path = require("node:path");

const PROG_ID = "PDFEditor.pdf";
const FILE_EXT = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.pdf";
const USER_CHOICE_LATEST = FILE_EXT + "\\UserChoiceLatest"; // newer Windows 11 builds keep the choice here
const USER_CHOICE = FILE_EXT + "\\UserChoice";

/** the .app folder of a running executable (".../X.app/Contents/MacOS/exe"), or null */
function bundleOf(execPath) {
  const m = /^(.*\.app)\/Contents\/MacOS\/[^/]+$/.exec(String(execPath || ""));
  return m ? m[1] : null;
}

function createDefaultApp({ platform, isPackaged, execPath, home, isStore, isPortable, aumid, native, realpath, regQuery, openUrl } = {}) {
  const real = (p) => { try { return String(realpath ? realpath(p) : p).replace(/\/+$/, ""); } catch { return String(p).replace(/\/+$/, ""); } };
  const reg = async (key, value) => { try { return (await regQuery(key, value)) || null; } catch { return null; } };

  // ---- macOS
  const bundle = platform === "darwin" ? bundleOf(execPath) : null;
  const macOk = !!bundle && !!isPackaged && !/AppTranslocation/.test(bundle) && !bundle.startsWith("/Volumes/")
    && (path.posix.dirname(bundle) === "/Applications" || (!!home && path.posix.dirname(bundle) === `${String(home).replace(/\/+$/, "")}/Applications`));

  // ---- Windows
  const winOk = platform === "win32" && !!isPackaged && !isPortable;

  const kind = macOk ? "mac" : winOk ? (isStore ? "win-store" : "win") : null;

  async function checkMac() {
    let handler;
    try { handler = typeof native?.pdfHandler === "function" ? native.pdfHandler() : null; } catch { return "unknown"; }
    if (!handler || typeof handler !== "string") return "unknown";
    return real(handler) === real(bundle) ? "yes" : "no";
  }
  async function checkWin() {
    const progId = (await reg(USER_CHOICE_LATEST, "ProgId")) || (await reg(USER_CHOICE, "ProgId"));
    if (!progId) return "unknown";
    if (kind === "win") return progId === PROG_ID ? "yes" : "no";
    // Store build: the UserChoice is a package ProgId (AppX...), told apart by the app it points at
    if (!aumid) return "unknown";
    const other = await reg(`HKCU\\Software\\Classes\\${progId}\\Application`, "AppUserModelId");
    if (!other) return "unknown";
    return other.toLowerCase() === String(aumid).toLowerCase() ? "yes" : "no";
  }

  return {
    kind,
    async check() {
      try { return { state: kind === "mac" ? await checkMac() : kind ? await checkWin() : "unknown" }; }
      catch { return { state: "unknown" }; }
    },
    async set() {
      if (kind !== "mac") throw new Error("EPERM: the default PDF app can only be set from /Applications or ~/Applications");
      if (typeof native?.setPdfHandler !== "function") throw new Error("EUNAVAILABLE: the native addon has no setPdfHandler");
      await native.setPdfHandler(bundle);
    },
    async openSettings() {
      if (!kind || kind === "mac") throw new Error("EPERM: no settings page here");
      // "just me" installs register in HKCU, "all users" in HKLM; the Store build and unknown cases get the plain list
      let url = "ms-settings:defaultapps";
      if (kind === "win") {
        if (await reg("HKCU\\Software\\RegisteredApplications", "Sealworks")) url += "?registeredAppUser=Sealworks";
        else if (await reg("HKLM\\Software\\RegisteredApplications", "Sealworks")) url += "?registeredAppMachine=Sealworks";
      }
      await openUrl(url);
    },
  };
}

module.exports = { createDefaultApp, bundleOf };
