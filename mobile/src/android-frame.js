// Sealworks for Android: the native frame's adapter for the shared mirror scripts (web/native-frame/README.md).
// Loaded right after android-desktop.js. It starts the mirror only when the shim reports a native frame
// (desktop.nativeFrame: a debug build whose activity hosts the page in Compose); otherwise the page keeps its own
// chrome and nothing here runs. Phase 1 draws only the editor's mode bar natively, so it loads core.js and panel.js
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
  css.textContent = `
html.native-shell #mode-bar { display: none !important; }
html.native-shell.native-modebar { --sab: 0px !important; }
html.native-shell.native-modebar .toasts { bottom: calc(var(--status-h) + 16px) !important; }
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
