// Sealworks for Android: the native frame's adapter for the shared mirror scripts (web/native-frame/README.md).
// Loaded right after android-desktop.js. It starts the mirror only when the shim reports a native frame
// (desktop.nativeFrame: a debug build whose activity hosts the page in Compose); otherwise the page keeps its own
// chrome and nothing here runs. The frame draws the page's bars natively (phase 2a) and loads core.js and panel.js
// (panel.js gives core.js its refs) and not overlays.js: menus, dialogs and toasts stay the page's own.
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
  // native draws the bars while html.native-chrome is set (the frame sets it from the state, so a page whose scripts
  // never post keeps its own bars, as does the page's wide layout). The page's safe areas are what the frame covers:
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
html.native-shell.native-chrome .toasts { bottom: calc(16px + var(--native-bottom, 0px)) !important; }
`;
  (document.head || document.documentElement).append(css);
  document.documentElement.classList.add("native-shell");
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
