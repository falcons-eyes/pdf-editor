// Copied from spikes/mac-native-shell (Overlays.swift, overlayScript): menus, dialogs, toasts, pad, page drop, pickers.
(() => {
  const MIRROR = new Set(["dlg-save", "dlg-move", "dlg-text", "dlg-form", "dlg-many", "dlg-verify", "dlg-sealer", "dlg-hidden", "dlg-about", "dlg-licenses", "dlg-draw", "dlg-pages", "dlg-find", "dlg-kit"]);
  const kit = () => window.__shellKit;
  const post = (name, v) => __nativePost(name, v);
  // menus: read the moment openMenu puts one in the page (a menu opened and picked in the same turn,
  // like the frame's own 완료 path, is gone by then and never shows)
  const mi = (b) => ({ t: "item", ref: kit().R(b), label: kit().T(b.querySelector("span")) || kit().T(b),
    disabled: b.getAttribute("aria-disabled") === "true" || null, danger: b.classList.contains("danger") || null,
    on: b.getAttribute("aria-checked") === "true" || null });
  function readMenu(box) {
    if (!box.isConnected) return;
    const items = [];
    for (const k of box.children) {
      const role = k.getAttribute("role") || "";
      if (role === "separator") items.push({ t: "sep" });
      else if (role === "group") { items.push({ t: "head", title: kit().T(k.querySelector(".cap")) }); for (const b of k.querySelectorAll("[role^=menuitem]")) items.push(mi(b)); }
      else if (role.startsWith("menuitem")) items.push(mi(k));
    }
    const anchor = document.querySelector('[aria-haspopup="menu"][aria-expanded="true"]');
    const r = (anchor || box).getBoundingClientRect();
    post("menu", JSON.stringify({ ref: kit().R(box), label: box.getAttribute("aria-label") || "", items,
      x: anchor ? r.left : r.left + 8, y: anchor ? r.bottom + 4 : r.top - 8 }));
  }
  new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.classList?.contains("menu")) readMenu(n); })
    .observe(document.body, { childList: true });
  window.__shellMenu = (boxRef, itemRef) => {
    const box = document.querySelector(`[data-nref="${boxRef}"]`); if (!box) return;
    const it = itemRef && box.querySelector(`[data-nref="${itemRef}"]`);
    // a plain click event: the page ignores pointer clicks that didn't start on its menu
    if (it) it.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    else box.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  };
  // toasts: the box moves into the top-most open dialog and back, so watch the box itself
  const box = document.getElementById("toasts");
  let lastT = "";
  function readToasts() {
    const j = JSON.stringify([...box.querySelectorAll(".toast")].map((t) => ({ id: kit().R(t),
      text: kit().T(t.querySelector("span")), err: t.classList.contains("err"),
      actions: [...t.querySelectorAll("button")].map((b) => ({ ref: kit().R(b), label: kit().T(b) })) })));
    if (j !== lastT) { lastT = j; post("toast", j); }
  }
  if (box) new MutationObserver(() => kit() && readToasts()).observe(box, { childList: true, subtree: true, characterData: true });
  // the native banner is hovered: hold the page's timer, as its own toast does under the pointer
  window.__shellToast = (ref, hold) => document.querySelector(`[data-nref="${ref}"]`)
    ?.dispatchEvent(new PointerEvent(hold ? "pointerenter" : "pointerleave"));
  // spike log: what the dev shim's desktop/shell stand-ins were asked to do (openPath, showItemInFolder, …)
  const shimLog = (window.__shimLog ||= []);
  shimLog.push = (...a) => { for (const x of a) post("log", "shim: " + JSON.stringify(x)); return Array.prototype.push.apply(shimLog, a); };
  // dialogs: the top-most open one, in the order they opened (document order says nothing, and the page gives
  // every dialog its own bound showModal, so the order is read from the `open` attribute as it appears). A web
  // dialog opened over a mirrored one (the page's own file browser) hides the sheet until it closes.
  const stack = [];
  let last = "", timer = 0;
  function snap() {
    timer = 0;
    const top = stack.filter((x) => x.open).pop();
    const d = top && MIRROR.has(top.id) ? top : null;
    let j = "null";
    if (d && kit()) j = JSON.stringify({ id: d.id, title: kit().T(d.querySelector(".dlg-head h2")),
      body: kit().walk(d.querySelector(".dlg-body")),
      foot: kit().walk(d.querySelector(".dlg-foot")) });
    if (j !== last) { last = j; post("dialog", j); }
  }
  const schedule = () => { if (!timer) timer = setTimeout(snap, 30); };
  new MutationObserver((ms) => {
    for (const m of ms) if (m.attributeName === "open" && m.target.tagName === "DIALOG" && m.target.open) {
      const i = stack.indexOf(m.target); if (i >= 0) stack.splice(i, 1); stack.push(m.target);
    }
    if (ms.some((m) => m.attributeName !== "data-nref")) schedule();
  }).observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
  setInterval(() => { if (last !== "null") snap(); }, 300); // typed values change no attribute
  // drawing a signature: the native pad hands each point to the page's canvas as a pointer event, so the
  // page smooths, keeps and saves the strokes as it always does; at the end it answers with its own picture
  window.__shellPad = (ref, phase, x, y) => {
    const cv = document.querySelector(`[data-nref="${ref}"]`); if (!cv) return null;
    const r = cv.getBoundingClientRect(), type = { down: "pointerdown", move: "pointermove", up: "pointerup" }[phase];
    cv.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 41, pointerType: "mouse", isPrimary: true,
      clientX: r.left + x, clientY: r.top + y, buttons: phase === "up" ? 0 : 1 }));
    if (phase === "up") { schedule(); return cv.toDataURL("image/png"); }
    return null;
  };
  // 쪽 정리: a native drop becomes the page's own drag and drop (dragstart on the card, dragover on the
  // target's left or right half, drop), so it moves the page through movePageTo like a mouse drag
  window.__shellPageDrop = (fromRef, toRef, before) => {
    const a = document.querySelector(`[data-nref="${fromRef}"]`)?.closest(".pg-card"), b = document.querySelector(`[data-nref="${toRef}"]`)?.closest(".pg-card");
    if (!a || !b || a === b) return false;
    const dt = new DataTransfer(), r = b.getBoundingClientRect(), o = { bubbles: true, cancelable: true, dataTransfer: dt };
    a.dispatchEvent(new DragEvent("dragstart", o));
    b.dispatchEvent(new DragEvent("dragover", { ...o, clientX: before ? r.left + 2 : r.right - 2, clientY: r.top + r.height / 2 }));
    const ok = !!b.closest(".pg-list").querySelector(".drop-before, .drop-after");
    b.dispatchEvent(new DragEvent("drop", o));
    a.dispatchEvent(new DragEvent("dragend", o));
    return ok;
  };
  // the page's folder and file pickers (desktop.dialog.open) become the system's open panel
  (async () => {
    const d = await window.claude?.use?.("desktop").catch(() => null);
    // with the page's own words for the panel's button (열기, 가져오기, 이 폴더 선택)
    // Android: native answers with the picked documents ([{ url, name }], served by the frame) or a dev-home
    // folder ({ folder: "~/Downloads" }); files are staged into the dev server's temp home and handed to the dev
    // shim's own Storage Access Framework stand-in, which gives the page /android/<id>/<name> paths
    if (d?.dialog) { const orig = d.dialog.open.bind(d.dialog); d.dialog.open = async (o) => { const x = JSON.parse(JSON.stringify(o || {}));
      x.ok = window.__pdfe?.t?.("fb." + (x.kind || "pdf") + ".ok") || null;
      const got = await __nativeAsk("pick", x);
      if (!got) return null;
      window.__shimDialogNext = got.folder ? [got.folder] : await Promise.all(got.map((g) => __nativeStage(g.url, g.name)));
      return orig(o); }; }
  })();
  // a hidden <input type=file> is about to open WebKit's panel: tell the frame what it accepts first
  document.addEventListener("click", (e) => { const i = e.target;
    if (i instanceof HTMLInputElement && i.type === "file") post("fileinput", i.accept || ""); }, true);
})();
