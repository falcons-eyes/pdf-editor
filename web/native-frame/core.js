// Native frame, core: the page's state for the frame's own bars (title, modes, 완료, undo/redo, zoom, the Library bar,
// the status line), the document's scrolling, and the page's errors. Shared by the macOS and Android frames (and iOS
// later); see README.md. Needs the frame's adapter first: window.__nativePost(name, value).
// The state is read when the page changes (its DOM, the window's size, the colour scheme), at most once per 32ms, the
// first change of a burst at once; a read once a second catches what no DOM change shows.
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
    // the page's own steps fill the screen (easy flow, #flow): "flow", so the frame draws none of its bars. The first
    // post still says where the page is: a frame brings a document back on "home" (Android, 3c)
    const flow = !!P.flowOn?.() && !!last;
    const st = {
      view: flow ? "flow" : S.view || "home",
      title: q("#doc-title")?.textContent || "Sealworks",
      subtitle: q("#doc-sub")?.textContent || "",
      mode: S.mode || "sign",
      modes: ["sign", "cover", "pages", "check"].map((id) => ({ id, label: t("mode." + id) })), modeLabel: t("mode.label"),
      doneLabel: t("done.btn"), doneDisabled: !!q("#btn-done")?.disabled, doneHidden: !!q("#btn-done")?.hidden,
      // 완료 is one press of #btn-done: the page opens what comes next itself (its save dialog, or on older pages its
      // own menu, which overlays.js mirrors), so the frames need no list of what 완료 offers
      openLabel: t("open.new"), homeLabel: t("lib.name"), backLabel: q("#btn-back")?.getAttribute("aria-label") || t("lib.name"),
      moreLabel: q("#btn-more")?.getAttribute("aria-label") || "",
      undoLabel: t("ed.undo"), redoLabel: t("ed.redo"),
      canUndo: !q("#btn-undo")?.disabled, canRedo: !q("#btn-redo")?.disabled,
      zoom: q("#zoom-val")?.textContent || "", zoomIn: t("ed.zoomIn"), zoomOut: t("ed.zoomOut"),
      pill: q("#page-pill")?.textContent || "", railTip: t("ed.rail"),
      // the page's own layout: the phone layout (compact) and its side sheet
      compact: !!P.isCompact?.(), sideOpen: !!side?.classList.contains("open"), sideTitle: q("#ed-sheet-title")?.textContent || "",
      closeLabel: side?.querySelector(".sheet-close")?.getAttribute("aria-label") || "",
      // the native sheet's handle, for TalkBack (3b): what a tap does
      expandLabel: t("sheet.expand"), shrinkLabel: t("sheet.shrink"),
      // sign here mode (#kiosk): the page takes the whole screen, so the frame puts its own bars away
      kiosk: document.documentElement.classList.contains("ks-on"),
      // a dialog the page shows itself (not one the frame mirrors): a frame keeps its floating buttons off it
      modal: [...document.querySelectorAll("dialog[open]")].some((d) => !window.__shellMirror?.has(d.id)),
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
      // the open document's Library record (the page keeps S.rec in the Library too, so only in the editor): a frame
      // brings it back through __shellOpen after the app was dropped (Android, 3c)
      doc: S.view === "editor" ? (S.rec?.id || null) : null,
    };
    const j = JSON.stringify(st);
    if (j !== last) { last = j; __nativePost("state", j); }
  };
  // one read per 32ms at most: the first change of a burst reads at once, the rest wait for what is left of the 32ms
  let lastRead = -1e9, timer = 0;
  const soon = () => {
    if (timer) return;
    const wait = lastRead + 32 - performance.now();
    if (wait <= 0) { lastRead = performance.now(); snap(); return; }
    timer = setTimeout(() => { timer = 0; lastRead = performance.now(); snap(); }, wait);
  };
  // the document's pages and thumbnails render all the time, and toasts come and go (overlays.js mirrors them): none
  // of them is in the state. panel.js's refs (data-nref) and the frame's insets (style on <html>) are the frames' own
  const ours = (r) => (r.type === "attributes" && (r.attributeName === "data-nref" || (r.attributeName === "style" && r.target === document.documentElement)))
    || (r.target.nodeType === 1 ? r.target : r.target.parentElement)?.closest?.(".pages, #thumbs, #toasts");
  // the document itself, not <html>: injected at document start there may be no <html> yet
  new MutationObserver((rs) => { if (rs.some((r) => !ours(r))) soon(); })
    .observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  addEventListener("resize", soon);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", soon);
  // injected at document start, the page isn't there yet: try every 50ms until it is, then read once
  const boot = setInterval(() => { if (window.__pdfe?.S && window.__shellKit) { clearInterval(boot); soon(); } }, 50);
  setInterval(snap, 1000);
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
  // a Library record opened in a mode, as the frame brings a document back after the app was dropped: true once it is
  // open; false, with nothing changed, when the Library holds no such record (it waits up to 5s for the Library to load)
  // or the page has left the Library meanwhile (the user, or a file sent to the app, got somewhere first)
  window.__shellOpen = async (id, mode) => {
    const P = window.__pdfe;
    for (const end = Date.now() + 5000; ;) {
      if (P?.S && P.S.view !== "home") return false;
      const rec = P?.S?.docs?.find((d) => d.id === id);
      if (rec) {
        await P.openRecord(rec);
        if (P.S.view !== "editor" || P.S.rec?.id !== id) return false;
        if (P.MODES?.includes(mode)) P.setMode(mode);
        return true;
      }
      if (Date.now() > end) return false;
      await new Promise((r) => setTimeout(r, 100));
    }
  };
  // the page's errors, for the frame's log
  addEventListener("error", (e) => __nativePost("log", "page error: " + e.message + " @" + e.lineno));
  addEventListener("unhandledrejection", (e) => __nativePost("log", "page rejection: " + (e.reason?.message || e.reason)));
})();
