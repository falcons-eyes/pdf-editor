// Sealworks for Mac, iPhone and iPad: window.claude.use("desktop") for the page (web/pdf-editor.html), loaded before
// the page script. Same shape as the desktop shell's preload (desktop/src/preload.js) and a close port of the Android
// shim (mobile/src/android-desktop.js); design: docs/superpowers/specs/2026-12-08-apple-native-app-design.md.
//
// Paths the page sees, read and checked in Swift (apple/Shared/Files*.swift); this shim passes them through:
//   Mac (platform "darwin"): real paths. "~" is the real home, "~/Library/Application Support/…" the app's container,
//     as desktop/src/paths.js maps them for the Electron store build. Outside the container only what the user picked,
//     saved or opened (security-scoped bookmarks); anything else is EPERM, which the page shows as "needs permission".
//   iPhone/iPad (platform "ios"): "~/Library/Application Support/PDF Editor/…" is the app's private store;
//     "/ios/<id>/<name>" a document the user picked, created or shared, "/ios/<id>" its folder or a picked folder.
//
// The bridge: webkit.messageHandlers.sw.postMessage({ plugin, method, args }) -> a promise of the reply (Swift's
// WKScriptMessageHandlerWithReply); events from Swift arrive through window.__swEvent(name, data).
"use strict";

const LABELS = {
  ko: {
    replaceQ: "지금 쓰는 봉인 정보를 바꿀까요?", replaceD: "지금 열쇠로 만든 봉인은 그대로 확인되지만, 앞으로는 새 열쇠로 봉인합니다. 백업이 없으면 지금 열쇠는 되찾을 수 없습니다.",
    removeQ: "봉인 정보를 지울까요?", removeD: "백업이 없으면 지금 열쇠는 되찾을 수 없습니다.", replaceOk: "바꾸기", removeOk: "지우기", cancel: "취소",
  },
  en: {
    replaceQ: "Replace your current sealer identity?", replaceD: "Files you already sealed still verify, but new seals will use the new key. Without a backup, the current key can't be recovered.",
    removeQ: "Delete your sealer identity?", removeD: "Without a backup, the current key can't be recovered.", replaceOk: "Replace", removeOk: "Delete", cancel: "Cancel",
  },
};

/* ---------------- bridge ---------------- */
const CODE_RE = /^(E[A-Z0-9]+):/;
const OCR_CODES = new Set(["unavailable", "models", "failed"]);
function fsError(code, message) {
  const e = new Error(`${code}: ${message}`);
  e.code = code;
  return e;
}
/** Swift's rejections are "CODE: message" strings; keep the code as .code, like the desktop preload */
function normalize(e) {
  const msg = String(e?.message || e || "EIO: failed");
  const code = CODE_RE.exec(msg)?.[1] || (OCR_CODES.has(msg.split(":")[0]) ? msg.split(":")[0] : "EIO");
  const out = new Error(CODE_RE.test(msg) || OCR_CODES.has(code) ? msg : `${code}: ${msg}`);
  out.code = code;
  return out;
}
const handler = () => window.webkit?.messageHandlers?.sw;
async function native(plugin, method, args = {}) {
  const h = handler();
  if (!h) throw fsError("EUNAVAILABLE", "not running in the Sealworks app");
  try { return await h.postMessage({ plugin, method, args }); } catch (e) { throw normalize(e); }
}
const plugin = (name) => new Proxy({}, { get: (_t, method) => (args) => native(name, String(method), args) });
const Files = plugin("Files"), SealFiles = plugin("Seal"), Sys = plugin("System"), Ocr = plugin("Ocr"), Scan = plugin("Scan");

const listeners = new Map();
function on(name, cb) {
  if (!listeners.has(name)) listeners.set(name, new Set());
  listeners.get(name).add(cb);
  return () => listeners.get(name)?.delete(cb);
}
Object.defineProperty(window, "__swEvent", {
  value: (name, data) => { for (const cb of [...(listeners.get(name) || [])]) { try { cb(data); } catch (err) { console.error(err); } } },
  writable: false, configurable: false,
});

/* ---------------- bytes ---------------- */
const tag = (v) => Object.prototype.toString.call(v);
function b64encode(u8) {
  if (typeof u8.toBase64 === "function") return u8.toBase64();
  let s = "";
  for (let i = 0; i < u8.length; i += 0x8000) s += String.fromCharCode.apply(null, u8.subarray(i, i + 0x8000));
  return btoa(s);
}
function b64decode(s) {
  if (typeof Uint8Array.fromBase64 === "function") return Uint8Array.fromBase64(s);
  const bin = atob(s), out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
async function toBytes(data, enc) {
  if (typeof data === "string") return enc === "base64" ? b64decode(data) : new TextEncoder().encode(data);
  if (data instanceof ArrayBuffer || tag(data) === "[object ArrayBuffer]") return new Uint8Array(data);
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  if (data && typeof data.arrayBuffer === "function") return new Uint8Array(await data.arrayBuffer());
  throw fsError("EINVAL", "data must be a string, ArrayBuffer, typed array or Blob");
}
const pathArg = (p) => {
  if (typeof p !== "string" || !p || p.includes("\0")) throw fsError("EINVAL", `invalid path: ${String(p)}`);
  return p;
};

/* ---------------- fs ---------------- */
// Reads come back over the app's own scheme as bytes (no base64 in a message), writes go as base64 in one message.
async function readAll(path, enc) {
  const r = await fetch(`/_files/read?${new URLSearchParams({ path: pathArg(path) })}`, { cache: "no-store" });
  if (!r.ok) throw normalize(await r.text().catch(() => "EIO: read failed"));
  if (enc === "base64") return b64encode(new Uint8Array(await r.arrayBuffer()));
  if (enc === "utf8" || enc === "utf-8") return r.text();
  return new Uint8Array(await r.arrayBuffer());
}
const fs = {
  readFile: (path, enc) => readAll(path, enc),
  writeFile: async (path, data, enc) => { await Files.writeFile({ path: pathArg(path), data: b64encode(await toBytes(data, enc)) }); },
  readdir: async (path) => (await Files.readdir({ path: pathArg(path) })).entries,
  stat: (path) => Files.stat({ path: pathArg(path) }),
  exists: async (path) => { try { return !!(await Files.exists({ path: pathArg(path) })).exists; } catch { return false; } },
  mkdir: async (path, o) => { await Files.mkdir({ path: pathArg(path), recursive: !!o?.recursive }); },
  rename: async (from, to) => { await Files.rename({ from: pathArg(from), to: pathArg(to) }); },
  rm: async (path, o) => { await Files.rm({ path: pathArg(path), force: !!o?.force }); },
  copyFile: async (from, to) => { await Files.copyFile({ from: pathArg(from), to: pathArg(to) }); },
};

/* ---------------- dialogs ---------------- */
const KINDS = new Set(["pdf", "image", "cert", "folder"]);
const str = (v) => (typeof v === "string" ? v : undefined);
const dialog = {
  /** the system's open panel / document picker -> page paths | null; access is kept (bookmarks) */
  open: async (o = {}) => {
    const kind = KINDS.has(o?.kind) ? o.kind : "pdf";
    const r = await Files.pick({ kind, multiple: !!o?.multiple && kind !== "folder", start: str(o?.start), title: str(o?.title), ok: str(o?.ok) });
    return r?.paths?.length ? r.paths : null;
  },
  /** the system's save panel (Mac) / a folder to save in (iOS) -> page path | null */
  save: async (o = {}) => {
    let name = str(o?.name) || "document.pdf";
    if (!/\.pdf$/i.test(name)) name += ".pdf";
    const r = await Files.save({ name, start: str(o?.start), title: str(o?.title) });
    return r?.path || null;
  },
};
const access = {
  /** grant a file or folder again -> granted page path (may differ when another is picked) | null */
  request: async (path, o) => (await Files.access({ path: String(path), kind: o?.kind === "folder" ? "folder" : "pdf" }))?.path || null,
};

/* ---------------- documents handed to the app (Finder, Files, the share sheet, a drop) ---------------- */
const openCallbacks = [];
const openQueue = [];
let openReady = false;
const deliver = (p) => {
  if (!openCallbacks.length) { openQueue.push(p); return; }
  for (const cb of openCallbacks) { try { cb(p); } catch (err) { console.error(err); } }
};
on("openFile", (d) => { if (typeof d?.path === "string") deliver(d.path); });
function onOpenFile(cb) {
  if (typeof cb !== "function") throw fsError("EINVAL", "callback required");
  openCallbacks.push(cb);
  for (const p of openQueue.splice(0)) deliver(p);
  if (!openReady) {
    openReady = true;
    Files.openReady().then((r) => (r?.paths || []).forEach(deliver)).catch(() => {});
  }
  return () => { const i = openCallbacks.indexOf(cb); if (i >= 0) openCallbacks.splice(i, 1); };
}

/* ---------------- scanning paper (docs/superpowers/specs/2026-12-16-scan-camera-design.md) ---------------- */
// iPhone/iPad: VisionKit's document camera; Mac: Continuity Camera from a nearby iPhone or iPad (apple/Shared/Scan).
// Either way the pages come back flattened: [{ jpeg: base64, w, h }], [] when the person cancels. Pages scanned with no
// scanPages() call waiting (the Mac's File menu, the iPad's menu, a Mac scan that arrived after its call gave up) come
// as the window event "pdfe:scanned" with detail the same list. Rejections: e.code "unavailable" | "EPERM" (camera access
// turned off; VisionKit has already offered Settings) | "EBUSY" | "failed".
const scanList = (r) => (Array.isArray(r) ? r : []).filter((p) => typeof p?.jpeg === "string" && p.jpeg)
  .map((p) => ({ jpeg: p.jpeg, w: Number(p.w) || 0, h: Number(p.h) || 0 }));
on("scanned", (d) => {
  const list = scanList(d?.pages);
  if (list.length) window.dispatchEvent(new CustomEvent("pdfe:scanned", { detail: list }));
});
function scanFor(supported) {
  if (!supported) return {};
  return {
    scanPages: async () => {
      try { return scanList(await Scan.pages()); }
      catch (e) {
        const m = String(e?.message || e), code = e?.code === "EBUSY" || e?.code === "EPERM" ? e.code : /^(unavailable|failed):/.exec(m)?.[1] || "failed";
        const err = new Error(m.startsWith(`${code}:`) ? m : `${code}: ${m}`);
        err.code = code;
        throw err;
      }
    },
  };
}

/* ---------------- the default PDF app (Mac: desktop.defaultApp, kind "mac") ---------------- */
// Swift answers only for an app installed in /Applications or ~/Applications (as desktop/src/defaultapp.js); iOS has no
// such setting, and the page offers nothing there.
function defaultAppFor(kind) {
  if (kind !== "mac") return {};
  return {
    defaultApp: Object.freeze({
      kind,
      check: async () => {
        try { const r = await Sys.defaultAppCheck(); return { state: r?.state === "yes" || r?.state === "no" ? r.state : "unknown" }; }
        catch { return { state: "unknown" }; }
      },
      set: async () => { await Sys.defaultAppSet(); },
      openSettings: async () => { throw fsError("EPERM", "no settings page here"); },
    }),
  };
}

/* ---------------- seal (desktop/src/seal.js in a worker, as on Android) ---------------- */
let lang = "en";
let worker = null, workerReady = null, nextCall = 1;
const pendingSeal = new Map();
// the seal folder's plain files (identity.json, cert.pem, chain.pem, key.bin); the key itself is stored and used by
// Swift (apple/Shared/SealKeys.swift), which the worker reaches at /_sealworks/<op>
const sealFs = {
  readFile: async (p) => b64decode((await SealFiles.readFile({ path: p })).data),
  writeFile: async (p, bytes) => { await SealFiles.writeFile({ path: p, data: b64encode(bytes) }); },
  rename: async (a, b) => { await SealFiles.rename({ from: a, to: b }); },
  rm: async (p) => { await SealFiles.rm({ path: p }); },
  mkdir: async (p) => { await SealFiles.mkdir({ path: p }); },
};
function startWorker() {
  if (workerReady) return workerReady;
  workerReady = (async () => {
    worker = new Worker("seal/seal-worker.js");
    worker.onmessage = async (ev) => {
      const m = ev.data || {};
      if (m.t === "fs") {
        try {
          const value = await sealFs[m.op](...m.args);
          worker.postMessage({ t: "fs-reply", id: m.id, ok: true, value });
        } catch (e) {
          const n = normalize(e);
          worker.postMessage({ t: "fs-reply", id: m.id, ok: false, error: n.message, code: n.code });
        }
        return;
      }
      if (m.t === "result") {
        const p = pendingSeal.get(m.id); if (!p) return;
        pendingSeal.delete(m.id);
        if (m.ok) p.resolve(m.value);
        else { const e = new Error(m.error); e.code = m.code; p.reject(e); }
      }
    };
    worker.onerror = (e) => console.error("seal worker", e.message);
    worker.postMessage({ t: "init", version: info.version, lang });
  })();
  return workerReady;
}
async function sealCall(op, ...args) {
  await startWorker();
  return new Promise((resolve, reject) => {
    const id = nextCall++;
    pendingSeal.set(id, { resolve, reject });
    worker.postMessage({ t: "call", id, op, args });
  });
}
const bytesOf = async (data) => {
  if (typeof data === "string") throw fsError("EINVAL", "bytes expected");
  return new Uint8Array(await toBytes(data)); // a copy the worker may keep
};
const opt = (o, keys) => {
  const out = {};
  if (o && typeof o === "object") for (const k of keys) if (o[k] !== undefined && o[k] !== null) out[k] = typeof o[k] === "boolean" ? o[k] : String(o[k]);
  return out;
};
async function confirmNative(q, d, ok) {
  const r = await Sys.confirm({ title: q, message: d, ok, cancel: LABELS[lang].cancel, destructive: true });
  return !!r?.ok;
}
const cancelled = () => fsError("ECANCELED", "cancelled");
const seal = {
  identity: () => sealCall("identity"),
  createIdentity: async (o) => {
    const a = opt(o, ["name", "org", "email", "replace"]);
    if (a.replace && (await sealCall("identity").catch(() => null)) && !(await confirmNative(LABELS[lang].replaceQ, LABELS[lang].replaceD, LABELS[lang].replaceOk))) throw cancelled();
    return sealCall("createIdentity", a);
  },
  /**
   * asks where to save (the system's save panel) and writes the .p12 -> { path } | null. The panel comes first: picking
   * a place gives the native key store a one-time export ticket, so the key only leaves Swift for a backup the user is
   * saving right now (as Android's SealKeys.kt).
   */
  exportIdentity: async (o) => {
    const a = opt(o, ["password", "defaultName", "start"]);
    if (!a.password || !(await sealCall("identity"))) return sealCall("exportIdentity", { password: a.password });
    let name = String(a.defaultName || "sealer-backup.p12").replace(/[\\/:*?"<>|\u0000-\u001f]/g, "_").slice(0, 120);
    if (!/\.p12$/i.test(name)) name += ".p12";
    const r = await SealFiles.saveBackup({ name, start: a.start }); // Files.saveBackup + the key store's export ticket
    if (!r?.path) return null;
    try {
      const p12 = await sealCall("exportIdentity", { password: a.password });
      await Files.writeFile({ path: r.path, data: b64encode(p12) });
    } catch (e) {
      Files.discard({ path: r.path }).catch(() => {}); // the empty file the panel made
      throw e;
    }
    return { path: r.path };
  },
  importIdentity: async (p12, o) => {
    const bytes = await bytesOf(p12);
    if ((await sealCall("identity").catch(() => null)) && !(await confirmNative(LABELS[lang].replaceQ, LABELS[lang].replaceD, LABELS[lang].replaceOk))) throw cancelled();
    return sealCall("importIdentity", bytes, opt(o, ["password"]));
  },
  removeIdentity: async () => {
    if ((await sealCall("identity").catch(() => null)) && !(await confirmNative(LABELS[lang].removeQ, LABELS[lang].removeD, LABELS[lang].removeOk))) throw cancelled();
    await sealCall("removeIdentity");
  },
  sign: async (pdf, o) => sealCall("sign", await bytesOf(pdf), opt(o, ["reason", "location", "lang"])),
  verify: async (pdf) => sealCall("verify", await bytesOf(pdf)),
};

/* ---------------- the desktop object ---------------- */
let info = { platform: "darwin", version: "", appName: "Sealworks", lang: "en", debug: false, defaultApp: null, scan: false, links: {} };

async function setLanguage(l) {
  if (l !== "ko" && l !== "en") throw fsError("EINVAL", `unsupported language: ${String(l)}`);
  await Sys.setLanguage({ lang: l });
  lang = l;
  if (worker) worker.postMessage({ t: "lang", lang: l });
}

function build() {
  const ios = info.platform === "ios";
  const links = Object.freeze({ privacy: String(info.links?.privacy || ""), support: String(info.links?.support || ""), repo: String(info.links?.repo || "") });
  return {
    standalone: true,
    platform: ios ? "ios" : "darwin",
    mobile: ios,
    sandboxed: true,
    version: info.version,
    // the app's own name ("Sealworks Native" for the GitHub DMG, which sits beside the Electron app)
    appName: String(info.appName || "Sealworks"),
    links,
    fs,
    shell: {
      openPath: async (p) => { await Files.openPath({ path: pathArg(p) }); },
      showItemInFolder: async (p) => { await Files.showItemInFolder({ path: pathArg(p) }); },
      trashItem: async (p) => { await Files.trashItem({ path: pathArg(p) }); },
    },
    permissions: {
      state: async (name) => (name ? (name === "full-access" ? "granted" : "unavailable") : { "full-access": "granted" }),
      request: async () => ({ "full-access": "granted" }),
      manage: async () => {},
    },
    install: { state: async () => "installed", request: async () => "installed" },
    // the native frame owns the window: the page's own window options have nothing to change
    window: {
      setOptions: async () => ({ applied: "never" }),
      getOptions: async () => ({}),
      show: async () => {},
      hide: async () => {},
    },
    // the Mac menu bar is the frame's (apple/Mac/Keys.swift); the page's template has nowhere to go
    Menu: { setApplicationMenu: async () => {}, popup: async () => {} },
    app: { dock: { setIcon: async () => ({ written: false }), setBadge: async () => false } },
    os: { platform: async () => (ios ? "ios" : "darwin"), arch: async () => "arm64" },
    dialog,
    access,
    // a file dropped on the page: Swift records the drop's paths, the page asks for this one (Mac only)
    pathForFile: (file) => (file && typeof file.name === "string" ? (window.__swDropPaths?.[file.name] ?? null) : null),
    onOpenFile,
    openExternal: async (url) => { await Sys.openExternal({ url: String(url) }); },
    seal,
    // the text of a scanned page (apple/Shared/Ocr.swift, Apple's Vision): { engine, width, height, text, boxes };
    // rejects with e.code "unavailable" | "models" | "failed", like the desktop preload
    ocrPage: async (png, words = []) => {
      const u8 = png instanceof Uint8Array ? png : new Uint8Array(png);
      try { return await Ocr.readPage({ png: b64encode(u8), words: Array.isArray(words) ? words.map(String).slice(0, 30) : [] }); }
      catch (e) {
        const m = String(e?.message || e), code = OCR_CODES.has(e?.code) ? e.code : /^(unavailable|models|failed):/.exec(m)?.[1] || "failed";
        const err = new Error(m.startsWith(`${code}:`) ? m : `${code}: ${m}`);
        err.code = code;
        throw err;
      }
    },
    setLanguage,
    ...defaultAppFor(info.defaultApp),
    // only where a scanner works (System.info's scan): the page shows its scan buttons when this is there
    ...scanFor(info.scan === true),
  };
}

if (handler()) {
  const ready = (async () => {
    try { info = { ...info, ...(await Sys.info()) }; } catch (e) { console.warn("System.info", e); }
    lang = info.lang === "ko" ? "ko" : "en";
    const desktop = Object.freeze(build());
    if (info.debug) window.__sealworksTest = { Files, Sys, SealFiles, Ocr, Scan, scanList, startWorker };
    return desktop;
  })();
  Object.defineProperty(window, "claude", {
    value: Object.freeze({ use: async (name) => (name === "desktop" ? ready : null) }),
    writable: false, configurable: false,
  });
}
