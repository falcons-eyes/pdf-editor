// Android native frame: the bridge, the injected CSS, and the page-state poll (Shell.swift's injectedScript on macOS).
// Injected before panel.js and overlays.js. The page keeps all document logic; native only draws and forwards input.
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
  html.native-shell .menu, html.native-shell .menu-veil, html.native-shell .toasts { visibility: hidden !important; }
  html.native-shell :is(#dlg-save, #dlg-move, #dlg-text, #dlg-form, #dlg-many, #dlg-verify, #dlg-sealer, #dlg-hidden, #dlg-about, #dlg-licenses, #dlg-draw, #dlg-pages, #dlg-find, #dlg-kit) { opacity: 0 !important; pointer-events: none !important; }
  html.native-shell :is(#dlg-save, #dlg-move, #dlg-text, #dlg-form, #dlg-many, #dlg-verify, #dlg-sealer, #dlg-hidden, #dlg-about, #dlg-licenses, #dlg-draw, #dlg-pages, #dlg-find, #dlg-kit)::backdrop { background: transparent !important; backdrop-filter: none !important; }
  /* Android look: Roboto / the system's Korean font, a Material surface under the page */
  html.native-shell { --font-ui: Roboto, "Noto Sans CJK KR", system-ui, sans-serif !important; --bg: var(--native-under, #f3f3f6) !important; }
  html.native-shell .stage, html.native-shell .home-main { background: var(--native-under, #f3f3f6) !important; }
  `;
  document.head.append(css);
  document.documentElement.classList.add("native-shell");

  const q = (s) => document.querySelector(s);
  const T = (el) => el ? (el.innerText || el.textContent || "").trim().replace(/\s+/g, " ") : "";
  let last = "";
  const snap = () => {
    const P = window.__pdfe; if (!P || !P.S) return;
    const S = P.S, t = P.t;
    const sb = q("#sel-bar");
    const st = {
      view: S.view || "home",
      title: q("#doc-title")?.textContent || "Sealworks",
      subtitle: q("#doc-sub")?.textContent || "",
      mode: S.mode || "sign",
      modes: ["sign", "cover", "pages", "check"].map((id) => ({ id, label: t("mode." + id) })),
      doneLabel: t("done.btn"), doneDisabled: !!q("#btn-done")?.disabled, doneHidden: !!q("#btn-done")?.hidden,
      openLabel: t("open.new"), homeLabel: t("lib.name"), backLabel: q("#btn-back")?.getAttribute("aria-label") || t("lib.name"),
      moreLabel: q("#btn-more")?.getAttribute("aria-label") || "",
      undoLabel: t("ed.undo"), redoLabel: t("ed.redo"),
      canUndo: !q("#btn-undo")?.disabled, canRedo: !q("#btn-redo")?.disabled,
      zoom: q("#zoom-val")?.textContent || "", zoomIn: t("ed.zoomIn"), zoomOut: t("ed.zoomOut"),
      pill: q("#page-pill")?.textContent || "",
      // the selected item's quick actions (#sel-bar): shown while the sheet is closed
      selBar: sb && !sb.hidden && !sb.classList.contains("away") ? [...sb.querySelectorAll(".btn")].filter((b) => !b.hidden).map((b) => ({ id: b.id, label: T(b), danger: b.classList.contains("danger") })) : [],
      // the Library's bottom bar (#bottombar)
      libLabel: T(q("#bb-lib")), libOpen: q("#bb-lib")?.getAttribute("aria-expanded") === "true",
      verifyLabel: q("#bb-verify")?.getAttribute("aria-label") || "", verifyShown: !!q("#bb-verify") && getComputedStyle(q("#bb-verify")).display !== "none",
      stPage: T(q("#st-page")), stItems: T(q("#st-items")),
      langs: [...document.querySelectorAll("#lang-sw button")].map((b) => ({ id: b.lang, label: b.textContent, on: b.getAttribute("aria-pressed") === "true" })),
      aboutLabel: T(q("#btn-about")), privateLabel: T(q(".status .private span")),
      dark: matchMedia("(prefers-color-scheme: dark)").matches,
    };
    const j = JSON.stringify(st);
    if (j !== last) { last = j; __nativePost("state", j); }
  };
  setInterval(snap, 120);
  // the document's and the Library's scrolling (.stage, .home-main): the frame tucks its top bar and floating
  // controls away while reading down and brings them back on the way up
  let lastY = new WeakMap(), sent = 0;
  document.addEventListener("scroll", (e) => {
    const el = e.target === document ? document.scrollingElement : e.target;
    if (!el || !(el.classList?.contains("stage") || el.classList?.contains("home-main") || el === document.scrollingElement)) return;
    const y = el.scrollTop, dy = y - (lastY.get(el) ?? y); lastY.set(el, y);
    const now = performance.now(); if (Math.abs(dy) < 6 || now - sent < 60) return;
    sent = now; __nativePost("scroll", { y: Math.round(y), dy: Math.round(dy) });
  }, { capture: true, passive: true });
  // spike log: forward the page's errors to logcat
  addEventListener("error", (e) => __nativePost("log", "page error: " + e.message + " @" + e.lineno));
  addEventListener("unhandledrejection", (e) => __nativePost("log", "page rejection: " + (e.reason?.message || e.reason)));
})();
