// Android spike: the frame's adapter for the shared mirror scripts (web/native-frame/README.md) and the CSS that hides
// the phone layout's own chrome. Injected before core.js, panel.js and overlays.js. The page keeps all document logic;
// native only draws and forwards input.
(() => {
  if (window.__nativeShell) return;
  window.__nativeShell = true;
  const N = window.SealworksShell; // addJavascriptInterface
  // page → native (webkit.messageHandlers.X.postMessage on macOS)
  window.__nativePost = (name, v) => N.post(name, typeof v === "string" ? v : JSON.stringify(v));
  // page → native with an answer (a WKScriptMessageHandlerWithReply on macOS): native answers through __nativeResolve
  const waiting = new Map(); let seq = 0;
  window.__nativeAsk = (name, v) => new Promise((ok) => { const id = ++seq; waiting.set(id, ok); N.ask(name, id, JSON.stringify(v ?? null)); });
  window.__nativeResolve = (id, v) => { const ok = waiting.get(id); waiting.delete(id); ok?.(v); };

  // a document picked natively (served by the frame at /__native/blob/<id>) is written into the dev server's temp
  // home, so the dev shim can open it like the Android app opens a shared document
  window.__nativeStage = async (url, name) => {
    const buf = new Uint8Array(await (await fetch(url)).arrayBuffer());
    let s = ""; for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode(...buf.subarray(i, i + 0x8000));
    const path = "~/Documents/" + String(name || "document.pdf").replace(/[\\/]/g, "_");
    const r = await fetch("/__fs", { method: "POST", headers: { "Content-Type": "application/json", "X-PDFE-Dev": "1" }, body: JSON.stringify({ op: "writeFile", path, data: btoa(s) }) });
    const j = await r.json(); if (j.error) throw new Error(j.error);
    return path;
  };

  const css = document.createElement("style");
  css.id = "native-shell-css";
  css.textContent = `
  /* the page's own chrome is drawn natively: title bar, phone mode bar, Library bottom bar */
  html.native-shell #app { grid-template-rows: 0 minmax(0, 1fr) 0 !important; }
  html.native-shell .titlebar { visibility: hidden !important; height: 0 !important; min-height: 0 !important; padding: 0 !important; border: 0 !important; overflow: hidden !important; }
  html.native-shell #mode-bar, html.native-shell #bottombar, html.native-shell .status { display: none !important; }
  /* the WebView runs edge to edge under the native top bar: the page starts below it */
  html.native-shell .pages { padding-top: calc(12px + var(--native-top, 0px)) !important; padding-bottom: calc(96px + var(--native-bottom, 0px)) !important; }
  html.native-shell .home-main { padding-top: calc(16px + var(--native-top, 0px)) !important; padding-bottom: calc(24px + var(--native-bottom, 0px)) !important; }
  /* narrow windows (the Flip's cover screen, 260dp): the Library's one-column grid grows to its widest child's min-content */
  html.native-shell .home-wrap { grid-template-columns: minmax(0, 1fr) !important; }
  html.native-shell .sample-bar { top: calc(8px + var(--native-bar, var(--native-top, 0px))) !important; transition: top .2s ease; }
  /* the side panel (a bottom sheet on phones) is drawn natively: the web one keeps working, laid out off screen */
  html.native-shell .side, html.native-shell .side.open { left: -12000px !important; right: auto !important; width: min(100vw, 480px) !important;
    transform: none !important; visibility: visible !important; transition: none !important; pointer-events: none !important; }
  /* quick actions, undo/redo and the page number float natively */
  html.native-shell #sel-bar, html.native-shell #fab-hist, html.native-shell #page-pill { visibility: hidden !important; pointer-events: none !important; }
  /* Android look: Roboto / the system's Korean font, a Material surface under the page */
  html.native-shell { --font-ui: Roboto, "Noto Sans CJK KR", system-ui, sans-serif !important; --bg: var(--native-under, #f3f3f6) !important; }
  html.native-shell .stage, html.native-shell .home-main { background: var(--native-under, #f3f3f6) !important; }
  `;
  document.head.append(css);
  document.documentElement.classList.add("native-shell");

  // the page's pickers (desktop.dialog.open, through overlays.js): native answers with the picked documents
  // ([{ url, name }], served by the frame) or a dev-home folder ({ folder: "~/Downloads" }); files are staged into the
  // dev server's temp home and handed to the dev shim's own Storage Access Framework stand-in, which gives the page
  // /android/<id>/<name> paths
  window.__nativePick = async (x, open) => {
    const got = await __nativeAsk("pick", x);
    if (!got) return null;
    window.__shimDialogNext = got.folder ? [got.folder] : await Promise.all(got.map((g) => __nativeStage(g.url, g.name)));
    return open(x);
  };
  // spike log: what the dev shim's desktop/shell stand-ins were asked to do (openPath, showItemInFolder, …)
  const shimLog = (window.__shimLog ||= []);
  shimLog.push = (...a) => { for (const x of a) __nativePost("log", "shim: " + JSON.stringify(x)); return Array.prototype.push.apply(shimLog, a); };
})();
