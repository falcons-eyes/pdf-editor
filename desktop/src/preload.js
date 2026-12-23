"use strict";
// Exposes window.claude.use("desktop"): the same desktop API the Claude artifact host provides,
// backed by the main process, plus a few standalone-only members (dialog, pathForFile, onOpenFile…).
const { contextBridge, ipcRenderer, webUtils } = require("electron");

const info = ipcRenderer.sendSync("pdfe:sync", "info") || {};

async function call(channel, ...args) {
  const r = await ipcRenderer.invoke(channel, ...args);
  if (r && r.ok === false) {
    const e = new Error(r.error);
    e.code = String(r.error).split(":")[0];
    throw e;
  }
  return r ? r.value : undefined;
}

const tag = (v) => Object.prototype.toString.call(v);
async function toWire(data) {
  if (typeof data === "string") return data;
  if (data instanceof ArrayBuffer || tag(data) === "[object ArrayBuffer]") return new Uint8Array(data);
  if (ArrayBuffer.isView(data)) return new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
  if (data && typeof data.arrayBuffer === "function") return new Uint8Array(await data.arrayBuffer());
  throw new Error("EINVAL: data must be a string, ArrayBuffer, typed array or Blob");
}

const fsCall = (op, ...args) => call("pdfe:fs", op, ...args);
const fs = {
  readFile: (path, enc) => fsCall("readFile", path, enc),
  writeFile: async (path, data, enc) => fsCall("writeFile", path, await toWire(data), enc),
  readdir: (path) => fsCall("readdir", path),
  stat: (path) => fsCall("stat", path),
  exists: (path) => fsCall("exists", path),
  mkdir: (path, o) => fsCall("mkdir", path, { recursive: !!o?.recursive }),
  rename: (from, to) => fsCall("rename", from, to),
  rm: (path, o) => fsCall("rm", path, { force: !!o?.force }),
  copyFile: (from, to) => fsCall("copyFile", from, to),
};

// Menu: click functions stay here; main gets a plain template with numeric ids.
let menuHandlers = new Map();
function serializeMenu(items, handlers) {
  if (!Array.isArray(items)) return [];
  return items.map((it) => {
    if (!it || typeof it !== "object") return null;
    const out = {};
    for (const k of ["label", "role", "accelerator", "type", "enabled", "visible", "checked"]) if (it[k] !== undefined) out[k] = it[k];
    if (typeof it.click === "function") { const id = handlers.size + 1; handlers.set(id, it.click); out.__clickId = id; }
    if (Array.isArray(it.submenu)) out.submenu = serializeMenu(it.submenu, handlers);
    return out;
  }).filter(Boolean);
}
ipcRenderer.on("pdfe:menu-click", (_e, id) => {
  const fn = menuHandlers.get(id);
  if (fn) { try { fn(); } catch (err) { console.error(err); } }
});

// PDFs opened from the OS (Finder/Explorer, Dock, command line, second launch)
const openCallbacks = [];
const openQueue = [];
let openReady = false;
const deliver = (p) => {
  if (!openCallbacks.length) { openQueue.push(p); return; }
  for (const cb of openCallbacks) { try { cb(p); } catch (err) { console.error(err); } }
};
ipcRenderer.on("pdfe:open-file", (_e, p) => deliver(p));
function onOpenFile(cb) {
  if (typeof cb !== "function") throw new Error("EINVAL: callback required");
  openCallbacks.push(cb);
  for (const p of openQueue.splice(0)) deliver(p);
  if (!openReady) {
    openReady = true;
    call("pdfe:open-file-ready").then((list) => (list || []).forEach(deliver)).catch(() => {});
  }
  return () => { const i = openCallbacks.indexOf(cb); if (i >= 0) openCallbacks.splice(i, 1); };
}

// desktop.seal (contract: docs/design/seal-and-language.md). Bytes cross IPC as Uint8Array.
const sealCall = (op, ...args) => call("pdfe:seal", op, ...args);
const bytesOf = async (data) => {
  const w = await toWire(data);
  if (typeof w === "string") throw new Error("EINVAL: bytes expected");
  return w;
};
const opt = (o, keys) => {
  const out = {};
  if (o && typeof o === "object") for (const k of keys) if (o[k] !== undefined && o[k] !== null) out[k] = typeof o[k] === "boolean" ? o[k] : String(o[k]);
  return out;
};
const seal = {
  identity: () => sealCall("identity"),
  createIdentity: (o) => sealCall("createIdentity", opt(o, ["name", "org", "email", "replace"])),
  exportIdentity: (o) => sealCall("exportIdentity", opt(o, ["password", "defaultName", "start"])),
  importIdentity: async (p12, o) => sealCall("importIdentity", await bytesOf(p12), opt(o, ["password"])),
  removeIdentity: async () => { await sealCall("removeIdentity"); },
  sign: async (pdf, o) => sealCall("sign", await bytesOf(pdf), opt(o, ["reason", "location", "lang", "timestamp", "batch"])),
  canTimestamp: true, // opt-in PAdES B-T (src/tsa.js)
  verify: async (pdf) => sealCall("verify", await bytesOf(pdf)),
};

const str = (v) => (typeof v === "string" ? v : undefined);
const links = Object.freeze({ privacy: String(info.links?.privacy || ""), support: String(info.links?.support || ""), repo: String(info.links?.repo || "") });

const desktop = {
  standalone: true,
  platform: info.platform || process.platform,
  version: info.version || "",
  // true only in the Mac App Store build (App Sandbox): files outside the app's container need the
  // user's permission (open/save panels, access.request); fs errors EPERM/EACCES mean "needs permission"
  sandboxed: info.mas === true,
  links,
  fs,
  shell: {
    openPath: (p) => call("pdfe:shell", "openPath", p),
    showItemInFolder: (p) => call("pdfe:shell", "showItemInFolder", p),
    trashItem: (p) => call("pdfe:shell", "trashItem", p),
  },
  permissions: {
    state: async (name) => (name ? (name === "full-access" ? "granted" : "unavailable") : { "full-access": "granted" }),
    request: async () => ({ "full-access": "granted" }),
    manage: async () => {},
  },
  install: { state: async () => "installed", request: async () => "installed" },
  window: {
    setOptions: (o) => call("pdfe:window", "setOptions", o && typeof o === "object" ? JSON.parse(JSON.stringify(o)) : {}),
    getOptions: () => call("pdfe:window", "getOptions"),
    show: () => call("pdfe:window", "show"),
    hide: () => call("pdfe:window", "hide"),
  },
  Menu: {
    setApplicationMenu: async (template) => {
      const handlers = new Map();
      const wire = serializeMenu(template, handlers);
      await call("pdfe:menu", wire);
      menuHandlers = handlers;
    },
    popup: async () => {},
  },
  app: { dock: { setIcon: async () => ({ written: false }), setBadge: async () => false } },
  os: { platform: async () => info.platform || process.platform, arch: async () => info.arch || process.arch },
  dialog: {
    open: (o) => call("pdfe:dialog", o && typeof o === "object" ? { kind: o.kind, title: o.title, start: o.start, multiple: !!o.multiple } : {}),
    // native save panel for a PDF in folder `start` with file `name` -> chosen page path (access kept) or null
    save: (o) => call("pdfe:dialog-save", o && typeof o === "object" ? { start: str(o.start), name: str(o.name), title: str(o.title) } : {}),
  },
  access: {
    // ask the user to grant a file or folder again -> granted page path (may differ) or null
    request: (path, o) => call("pdfe:access", String(path), { kind: o?.kind === "folder" ? "folder" : "pdf" }),
  },
  pathForFile: (file) => {
    try {
      const p = webUtils.getPathForFile(file);
      return p ? ipcRenderer.sendSync("pdfe:sync", "toPage", p) : null;
    } catch { return null; }
  },
  onOpenFile,
  openExternal: (url) => call("pdfe:open-external", String(url)),
  seal,
  // the text of a scanned page: { engine, width, height, text, boxes } (pixels, a box per char). Rejects with a
  // message that starts "unavailable: ", "models: " or "failed: " (only the message crosses contextBridge)
  ocrPage: async (png, words = []) => {
    try { return await call("pdfe:ocr", png, words); }
    catch (e) {
      const m = String(e.message).replace(/^EOCR: /, "");
      throw new Error(/^(unavailable|models|failed): /.test(m) ? m : `failed: ${m}`);
    }
  },
  ocrProgress: () => call("pdfe:ocr-progress"), // { read, found }: lines of the page being read
  setLanguage: async (lang) => { await call("pdfe:lang", String(lang)); },
  // scan with the camera (S4): the paper's corners in a photo ({ width, height, quad: [[x, y] × 4] | null }) and the photo
  // flattened to them (a JPEG); only where the OCR addon has findPaper / flatten
  ...(info.scan === true ? {
    scanFind: async (bytes) => call("pdfe:scan", "find", await toWire(bytes)),
    scanFlatten: async (bytes, quad, o) => call("pdfe:scan", "flatten", await toWire(bytes),
      Array.isArray(quad) ? quad.map((p) => (Array.isArray(p) ? p.map(Number) : p)) : quad,
      { look: o?.look, clean: o?.clean === true, bright: o?.bright, contrast: o?.contrast, maxSide: Number.isInteger(o?.maxSide) ? o.maxSide : 2400 }),
    scanLooks: info.scanLooks === true, // the addon has flattenLook: four looks and the two sliders
  } : {}),
  // the default PDF app guide: only where it exists (main decides by platform, build and install location)
  ...(typeof info.defaultApp === "string" && info.defaultApp ? {
    defaultApp: {
      kind: info.defaultApp,
      check: async () => {
        try { const r = await call("pdfe:default-app", "check"); return { state: r?.state === "yes" || r?.state === "no" ? r.state : "unknown" }; }
        catch { return { state: "unknown" }; }
      },
      set: async () => { await call("pdfe:default-app", "set"); },
      openSettings: async () => { await call("pdfe:default-app", "openSettings"); },
    },
  } : {}),
};

contextBridge.exposeInMainWorld("claude", {
  use: async (name) => (name === "desktop" ? desktop : null),
});
