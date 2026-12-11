// Sealworks for Android: the native frame's adapter for the shared mirror scripts (web/native-frame/README.md).
// Loaded right after android-desktop.js. It starts the mirror only when the shim reports a native frame
// (desktop.nativeFrame: a debug build whose activity hosts the page in Compose); otherwise the page keeps its own
// chrome and nothing here runs. The frame draws the page's bars (phase 2a), its sheet and floating controls (2b). It
// loads core.js and panel.js (panel.js gives core.js its refs) and not overlays.js: menus, dialogs and toasts stay the
// page's own.
// Design: docs/superpowers/specs/2026-12-07-android-native-frame-design.md.
window.__androidFrame = async (desktop) => {
  if (window.__frameAndroid || !desktop?.nativeFrame || typeof desktop.framePost !== "function") return false;
  window.__frameAndroid = true;
  // page → native through the SealworksFrame plugin. A failed call is dropped: core.js reports unhandled rejections
  // with a post of its own, which would fail again, and again.
  window.__nativePost = (name, v) => {
    try { Promise.resolve(desktop.framePost(name, typeof v === "string" ? v : JSON.stringify(v))).catch(() => {}); } catch {}
  };
  // a fresh document: native sets its classes again from the next state
  window.__nativePost("frame", "ready");
  const css = document.createElement("style");
  css.id = "native-frame-android";
  // native draws the bars, the sheet and the floating controls while html.native-chrome is set (the frame sets it from
  // the state, so a page whose scripts never post keeps its own, as does the page's wide layout). The page's safe areas
  // are what the frame covers:
  // the native bars, or the system bars alone while it draws none (the window is edge to edge either way). What pads by
  // --sat/--sab (dialogs, the sheet, menus, the sign-here layout) clears them without changes to the page.
  css.textContent = `
html.native-shell { --sat: var(--native-top, 0px) !important; --sab: var(--native-bottom, 0px) !important; }
html.native-shell.native-chrome #app { grid-template-rows: 0 minmax(0, 1fr) 0 !important; }
html.native-shell.native-chrome #app > .home, html.native-shell.native-chrome #app > .main { grid-row: 2 !important; }
html.native-shell.native-chrome .titlebar,
html.native-shell.native-chrome #mode-bar,
html.native-shell.native-chrome #bottombar,
html.native-shell.native-chrome .status { display: none !important; }
html.native-shell.native-chrome .pages { padding-top: calc(12px + var(--native-top, 0px)) !important; }
html.native-shell.native-chrome .home-main { padding-top: calc(16px + var(--native-top, 0px)) !important; }
html.native-shell.native-chrome .home-wrap { grid-template-columns: minmax(0, 1fr); }
html.native-shell.native-chrome .sample-bar { top: calc(8px + var(--native-bar, var(--native-top, 0px))) !important; }
html.native-shell.native-chrome .toasts { bottom: calc(16px + max(var(--native-bottom, 0px), var(--native-sheet, 0px) + var(--native-float, 0px))) !important; }
html.native-shell.native-chrome .pages { padding-bottom: calc(96px + var(--native-sheet, 0px)) !important; }
html.native-shell.native-chrome .side, html.native-shell.native-chrome .side.open { left: -12000px !important; right: auto !important;
  width: min(100vw, 480px) !important; transform: none !important; visibility: visible !important; transition: none !important; pointer-events: none !important; }
html.native-shell.native-chrome #sel-bar, html.native-shell.native-chrome #fab-hist, html.native-shell.native-chrome #page-pill { visibility: hidden !important; pointer-events: none !important; }
`;
  // The page's own sheet stays laid out off screen rather than hidden: panel.js reads what it shows by its client
  // rects, and native acts on its controls. Its pages clear the native sheet (--native-sheet), its toasts the sheet and
  // what floats above it (--native-float). The hidden sheets are inert meanwhile, so TalkBack doesn't reach them
  // (Design 8); __shellAct's click() and value commits still work on inert controls.
  (document.head || document.documentElement).append(css);
  document.documentElement.classList.add("native-shell");
  // a web dialog or page menu draws inside the WebView, under the native sheet and floating controls: tell native
  // while one is open, so they step aside
  let layer = "";
  const syncLayer = () => {
    const v = JSON.stringify({ dialog: !!document.querySelector("dialog[open]"), menu: !!document.querySelector("body > .menu") });
    if (v !== layer) { layer = v; window.__nativePost("layer", v); }
  };
  const syncInert = () => {
    const on = document.documentElement.classList.contains("native-chrome");
    for (const side of document.querySelectorAll("#ed-side, #home-side")) if (side.inert !== on) side.inert = on;
  };
  new MutationObserver(syncInert).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
  const watch = () => {
    if (!document.body) return setTimeout(watch, 50);
    new MutationObserver(syncLayer).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["open"] });
    syncLayer(); syncInert();
  };
  watch();
  for (const f of ["native-frame/core.js", "native-frame/panel.js"]) {
    await new Promise((ok, fail) => {
      const s = document.createElement("script");
      s.src = f;
      s.onload = ok;
      s.onerror = () => fail(new Error(`android-frame: ${f} did not load`));
      document.head.append(s);
    });
  }
  return true;
};
window.claude?.use?.("desktop").then(window.__androidFrame, () => {});
