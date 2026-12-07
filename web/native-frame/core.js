// Native frame, core: the page's state for the frame's own bars (title, modes, 완료, undo/redo, zoom, the Library bar,
// the status line), the document's scrolling, and the page's errors. Shared by the macOS and Android frames (and iOS
// later); see README.md. Needs the frame's adapter first: window.__nativePost(name, value).
(() => {
  if (window.__frameCore) return;
  window.__frameCore = true;
  const q = (s) => document.querySelector(s);
  const T = (el) => el ? (el.innerText || el.textContent || "").trim().replace(/\s+/g, " ") : "";
  // a page button as every frame reads it: Android uses id, label, danger; iOS the ref (for __shellAct) and the rest
  const shown = (b) => !b.hidden && getComputedStyle(b).display !== "none";
  let last = "";
  const snap = () => {
    const P = window.__pdfe, K = window.__shellKit; if (!P || !P.S || !K) return; // K: panel.js, for refs
    const S = P.S, t = P.t;
    const bt = (b) => ({ id: b.id, ref: K.R(b), key: b.id || "", label: T(b) || b.getAttribute("aria-label") || "",
      disabled: !!b.disabled, danger: b.classList.contains("danger"), on: b.getAttribute("aria-expanded") === "true" });
    const sb = q("#sel-bar"), side = q("#ed-side");
    const st = {
      view: S.view || "home",
      title: q("#doc-title")?.textContent || "Sealworks",
      subtitle: q("#doc-sub")?.textContent || "",
      mode: S.mode || "sign",
      modes: ["sign", "cover", "pages", "check"].map((id) => ({ id, label: t("mode." + id) })), modeLabel: t("mode.label"),
      doneLabel: t("done.btn"), doneDisabled: !!q("#btn-done")?.disabled, doneHidden: !!q("#btn-done")?.hidden,
      // mirrors the page's private doneItems(): 내보내기 / 서식으로 저장 / 여러 개 만들기 (the macOS toolbar menu)
      doneItems: [["export.btn", false], ["form.saveAs", !(S.overlays || []).length], ["form.many", false]].map(([k, d]) => ({ label: t(k), disabled: d })),
      openLabel: t("open.new"), homeLabel: t("lib.name"), backLabel: q("#btn-back")?.getAttribute("aria-label") || t("lib.name"),
      moreLabel: q("#btn-more")?.getAttribute("aria-label") || "",
      undoLabel: t("ed.undo"), redoLabel: t("ed.redo"),
      canUndo: !q("#btn-undo")?.disabled, canRedo: !q("#btn-redo")?.disabled,
      zoom: q("#zoom-val")?.textContent || "", zoomIn: t("ed.zoomIn"), zoomOut: t("ed.zoomOut"),
      pill: q("#page-pill")?.textContent || "", railTip: t("ed.rail"),
      // the page's own layout: the phone layout (compact) and its side sheet
      compact: !!P.isCompact?.(), sideOpen: !!side?.classList.contains("open"), sideTitle: q("#ed-sheet-title")?.textContent || "",
      closeLabel: side?.querySelector(".sheet-close")?.getAttribute("aria-label") || "",
      // the selected item's quick actions (#sel-bar): shown while the sheet is closed
      selBar: sb && !sb.hidden && !sb.classList.contains("away") ? [...sb.querySelectorAll(".btn")].filter((b) => !b.hidden).map(bt) : [],
      // the Library's bottom bar (#bottombar): its buttons, and its two named ones
      bottom: [...document.querySelectorAll("#bottombar button")].filter(shown).map(bt),
      libLabel: T(q("#bb-lib")), libOpen: q("#bb-lib")?.getAttribute("aria-expanded") === "true",
      verifyLabel: q("#bb-verify")?.getAttribute("aria-label") || "", verifyShown: !!q("#bb-verify") && getComputedStyle(q("#bb-verify")).display !== "none",
      // the status line (<footer class="status">)
      stPage: T(q("#st-page")), stItems: T(q("#st-items")),
      stInstall: q("#st-install")?.hidden ? "" : (q("#st-install")?.textContent || ""),
      langs: [...document.querySelectorAll("#lang-sw button")].map((b) => ({ id: b.lang, label: b.textContent, on: b.getAttribute("aria-pressed") === "true" })),
      langLabel: q("#lang-sw")?.getAttribute("aria-label") || t("lang.label"),
      aboutLabel: T(q("#btn-about")), privateLabel: T(q(".status .private span")), privateTip: q(".status .private")?.title || "",
      dark: matchMedia("(prefers-color-scheme: dark)").matches,
    };
    const j = JSON.stringify(st);
    if (j !== last) { last = j; __nativePost("state", j); }
  };
  setInterval(snap, 120);
  // the document's and the Library's scrolling (.stage, .home-main): a frame may tuck its bars away while reading
  // down and bring them back on the way up
  const lastY = new WeakMap(); let sent = 0;
  document.addEventListener("scroll", (e) => {
    const el = e.target === document ? document.scrollingElement : e.target;
    if (!el || !(el.classList?.contains("stage") || el.classList?.contains("home-main") || el === document.scrollingElement)) return;
    const y = el.scrollTop, dy = y - (lastY.get(el) ?? y); lastY.set(el, y);
    const now = performance.now(); if (Math.abs(dy) < 6 || now - sent < 60) return;
    sent = now; __nativePost("scroll", { y: Math.round(y), dy: Math.round(dy) });
  }, { capture: true, passive: true });
  // the page's errors, for the frame's log
  addEventListener("error", (e) => __nativePost("log", "page error: " + e.message + " @" + e.lineno));
  addEventListener("unhandledrejection", (e) => __nativePost("log", "page rejection: " + (e.reason?.message || e.reason)));
})();
