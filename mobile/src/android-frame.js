// Sealworks for Android: the native frame's adapter for the shared mirror scripts (web/native-frame/README.md).
// Loaded right after android-desktop.js. It starts the mirror only when the shim reports a native frame
// (desktop.nativeFrame: the activity hosts the page in Compose, as every 2.0 build does unless built with
// -PsealworksFrame=false); otherwise the page keeps its own
// chrome and nothing here runs. The frame draws the page's bars (phase 2a), its sheet and floating controls (2b), and
// its menus, dialogs and toasts (2c), with the signature pad and the page sorter (2d). It loads core.js, panel.js (which
// gives the others their refs) and overlays.js. The sealer (#dlg-sealer) stays the page's own dialog: the mirror can't
// yet mark its passwords as such.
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
  // native → page: a native control acts on the page's (panel.js) only where the page would take it: a control in a
  // dialog while that dialog is open (a second tap on a closing sheet's button never reaches it again), any other
  // while no dialog is open. A commit doesn't wait: it finishes what was typed before a dialog opened
  window.__frameAct = (ref, op, v) => {
    if (!/^[0-9]+$/.test(String(ref))) return false;
    if (op !== "commit") {
      const d = document.querySelector(`[data-nref="${ref}"]`)?.closest("dialog");
      if (d ? !d.open : document.querySelector("dialog[open]")) return false;
    }
    return window.__shellAct?.(ref, op, v);
  };
  // Back on a dialog's sheet is the page's Back while that dialog is open: a menu in it first, the sealer's views,
  // stopping 여러 개 (the dialog's cancel would close it instead)
  window.__frameBack = (id) => { if (document.getElementById(id)?.open) window.__pdfe?.handleBack?.(); };
  // the dialogs overlays.js mirrors: all of its default but the sealer, whose password fields would be plain text
  // fields (panel.js doesn't say a field is a password, and a keyboard learns what is typed in a text field). No
  // __nativePick: the page's pickers keep going through SealworksFiles (the shim)
  window.__frameConfig ||= { mirror: ["dlg-save", "dlg-move", "dlg-text", "dlg-form", "dlg-many", "dlg-verify", "dlg-hidden", "dlg-about", "dlg-licenses", "dlg-draw", "dlg-pages", "dlg-find", "dlg-kit"] };
  window.__frameConfig.work = true; // progress is drawn natively (Work.kt)
  window.__frameConfig.toggleAct = true; // a find and its button on one line (Panel.kt, toggle)
  const mirrored = new Set(window.__frameConfig.mirror || []);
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
  // (Design 8); __shellAct's click() and value commits still work on inert controls. So are the mirrored dialogs, which
  // overlays.js makes see-through: native draws them as sheets. The .toasts rule places the page's own toasts should
  // overlays.js ever fail to load (it hides them otherwise).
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
    const shell = document.documentElement.classList.contains("native-shell");
    for (const id of mirrored) { const d = document.getElementById(id); if (d && d.inert !== shell) d.inert = shell; }
  };
  new MutationObserver(syncInert).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });
  const watch = () => {
    if (!document.body) return setTimeout(watch, 50);
    new MutationObserver(syncLayer).observe(document.body, { childList: true, subtree: true, attributes: true, attributeFilter: ["open"] });
    syncLayer(); syncInert();
  };
  watch();
  for (const f of ["native-frame/core.js", "native-frame/panel.js", "native-frame/overlays.js"]) {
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
