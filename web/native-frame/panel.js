// Native frame, side panel: the open side panel (the phone layout's bottom sheet, SHEET.side: the editor's #ed-side or
// the Library's #home-side; else the editor's #ed-side, as on desktop) → nodes, and __shellAct / __shellKit for the
// frame's controls. Shared by the frames; see README.md. Needs the adapter's window.__nativePost first.
(() => {
  if (window.__framePanel) return;
  window.__framePanel = true;
  let seq = 0, last = "", timer = 0;
  const R = (el) => el ? (el.dataset.nref || (el.dataset.nref = String(++seq))) : null;
  // the keyboard a field wants (3b): its inputmode, or an <input> type other than text (number, email, tel, url)
  const KB = (i) => i ? (i.getAttribute("inputmode") || (i.tagName === "INPUT" && i.type && i.type !== "text" ? i.type : null)) : null;
  const T = (el) => el ? (el.innerText || el.textContent || "").trim().replace(/\s+/g, " ") : "";
  const vis = (el) => el.getClientRects().length > 0;
  const thumbs = new Map();
  const thumb = (img) => {
    if (!img || !img.src) return null;
    if (thumbs.has(img.src)) return thumbs.get(img.src);
    if (!img.complete || !img.naturalWidth) { img.addEventListener("load", schedule, { once: true }); return null; }
    try {
      const k = Math.min(1, 160 / Math.max(img.naturalWidth, img.naturalHeight));
      const c = document.createElement("canvas");
      c.width = Math.max(1, Math.round(img.naturalWidth * k)); c.height = Math.max(1, Math.round(img.naturalHeight * k));
      c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
      const u = c.toDataURL("image/png"); thumbs.set(img.src, u); return u;
    } catch { return null; }
  };
  const btn = (b) => ({ t: "button", ref: R(b), label: T(b) || b.getAttribute("aria-label") || b.title || "", key: b.id || null,
    danger: b.classList.contains("danger") || null, primary: b.classList.contains("primary") || null,
    disabled: b.disabled || null, on: b.getAttribute("aria-pressed") === "true" || null, cancel: b.hasAttribute("data-close") || null });
  const INTERACTIVE = "button, input, select, textarea, img, canvas, pre";
  const sw = (b) => ({ t: "sw", ref: R(b), label: T(b) || b.getAttribute("aria-label") || b.title || "", on: b.getAttribute("aria-pressed") === "true",
    disabled: b.disabled || null, color: b.querySelector("i") ? getComputedStyle(b.querySelector("i")).backgroundColor : getComputedStyle(b).getPropertyValue("--c") || null });
  // a link's own words, without the screen-reader-only "(opens in the browser)"
  const link = (a) => ({ t: "link", ref: R(a), label: [...a.childNodes].filter((n) => !n.classList?.contains("sr-only")).map((n) => n.textContent).join("").trim().replace(/\s+/g, " ") });
  // an inline icon, as an image the frame can draw
  const svgSrc = (svg) => { try { const c = svg.cloneNode(true); c.setAttribute("xmlns", "http://www.w3.org/2000/svg"); c.setAttribute("color", getComputedStyle(svg).color);
    // outside the page there is no currentColor and no CSS variables (some of which are system colour keywords
    // here): write in each shape's computed fill and stroke
    const src = [...svg.querySelectorAll("*")], dst = [...c.querySelectorAll("*")];
    src.forEach((e, i) => { const k = getComputedStyle(e); for (const a of ["fill", "stroke"]) if (dst[i].hasAttribute(a) && /var\(|currentColor/.test(dst[i].getAttribute(a))) dst[i].setAttribute(a, k[a]); });
    const x = new XMLSerializer().serializeToString(c).replaceAll("currentColor", getComputedStyle(svg).color);
    return "data:image/svg+xml;base64," + btoa(unescape(encodeURIComponent(x))); } catch { return null; } };
  const kidsOf = (el, skip) => { const out = []; for (const k of el.children) if (k !== skip && vis(k)) { const n = node(k); if (n === undefined) walk(k, out); else if (Array.isArray(n)) out.push(...n); else if (n) out.push(n); } return out; };
  function node(el) {
    const c = el.classList, tag = el.tagName;
    // dialogs (Overlays.swift): a labelled row, segmented buttons, chips, a live preview, long text, links
    if (c.contains("grow") && !el.children.length) return { t: "spacer" };
    if (c.contains("sr-only")) return null; // for screen readers only; the native controls carry their own labels
    // 쪽 정리's top: add buttons, then "sheets per page" as a labelled row
    if (c.contains("pg-add")) { const per = el.querySelector(".pg-per");
      return [{ t: "buttons", key: "inline", items: [...el.querySelectorAll(":scope > button")].filter(vis).map(btn) },
        ...(per ? [{ t: "row", label: T(per.querySelector(".lbl")), items: kidsOf(per, per.querySelector(".lbl")) }] : []),
        ...[...el.querySelectorAll(":scope > .hint")].filter(vis).map((h) => ({ t: "text", text: T(h), hint: "1" })).filter((n) => n.text)]; }
    // drawing a signature: the pad's picture, size, hint and the ink it will draw with (native draws on top)
    if (c.contains("pad-wrap")) { const cv = el.querySelector("canvas"), hint = el.querySelector(".pad-hint");
      const ink = document.querySelector("#pad-colors [aria-pressed=true] i"), w = document.querySelector("#pad-width [aria-pressed=true]");
      let src = null; try { src = cv.width ? cv.toDataURL("image/png") : null; } catch {}
      return { t: "pad", ref: R(cv), src, num: cv.clientWidth, max: cv.clientHeight, hint: hint && !hint.hidden ? T(hint) : null,
        color: ink ? getComputedStyle(ink).backgroundColor : null, step: w ? +w.dataset.w : 2.6 }; }
    // 쪽 정리: one card per page (thumbnail, number, a dot for pages with items) and its move/rotate/delete buttons
    // work under way (the page's workView): a node of its own for a frame that draws one (__frameConfig.work), else its words
    if (c.contains("working")) {
      const text = T(el.querySelector(".work-say")), more = [...el.querySelectorAll(".work-more span")].map(T).join(" · ") || null, bar = el.querySelector(".work-bar"), cv = el.querySelector(".work-page canvas");
      if (!window.__frameConfig?.work) return { t: "text", text: [text, more].filter(Boolean).join(" · ") };
      if (cv && !cv._src) try { cv._src = cv.toDataURL("image/jpeg", 0.8); } catch {}
      return { t: "work", text, hint: more, src: cv?._src || null, num: bar.hidden ? null : +bar.getAttribute("aria-valuenow") / 100 };
    }
    if (c.contains("pg-list")) return { t: "pages", items: [...el.querySelectorAll(":scope > .pg-card")].map((li) => {
      const th = li.querySelector(".pg-thumb"), cv = th.querySelector("canvas"), box = th.querySelector(".pg-box");
      let src = null; try { src = cv && cv.width ? cv.toDataURL("image/jpeg", 0.8) : null; } catch {}
      const ar = (box?.style.aspectRatio || "").split("/").map(Number);
      return { t: "page", ref: R(th), src, label: T(th.querySelector(".pg-num")), alt: th.getAttribute("aria-label"),
        on: !!th.querySelector(".dot") || null, num: ar.length === 2 && ar[1] ? ar[0] / ar[1] : 0.707,
        items: [...li.querySelectorAll(".pg-acts button")].map((b) => ({ ...btn(b), key: b.dataset.act })) };
    }) };
    if (c.contains("opt-row") || c.contains("alt-row")) {
      const first = el.firstElementChild;
      const lbls = [...el.children].filter((k) => k.classList.contains("lbl") && k.tagName !== "LABEL");
      if (lbls.length > 1 && lbls[0] === first) return lbls.map((l) => { const items = [];
        for (let k = l.nextElementSibling; k && !lbls.includes(k); k = k.nextElementSibling) if (vis(k)) { const n = node(k); if (n === undefined) walk(k, items); else if (n) items.push(n); }
        return { t: "row", label: T(l), items }; });
      if (first && first.tagName !== "LABEL" && (first.classList.contains("lbl") || c.contains("alt-row"))) return { t: "row", label: T(first), items: kidsOf(el, first) };
    }
    if (c.contains("seg")) { const items = [...el.querySelectorAll("button")].filter(vis).map(btn); return items.length ? { t: "seg", items } : null; }
    if (c.contains("chips")) { const items = [...el.querySelectorAll("button")].filter(vis).map(btn); return items.length ? { t: "chips", items } : null; }
    if (c.contains("swatches")) return { t: "swatches", label: "", items: [...el.querySelectorAll("button")].filter(vis).map(sw) };
    if (tag === "CANVAS") { try { return el.width && el.clientWidth ? { t: "image", src: el.toDataURL("image/png"), num: el.clientWidth, max: el.clientHeight } : null; } catch { return null; } }
    if (tag === "PRE") return { t: "pre", text: el.textContent };
    if ((tag === "UL" || tag === "OL") && !el.querySelector(INTERACTIVE)) return { t: "list", items: [...el.children].filter(vis).map((li) => {
      const kids = [...li.children].filter(vis);
      return { t: "li", title: T(kids[0] || li), text: kids.slice(1).map(T).join(" ") || null, hint: li.classList.contains("maybe") ? "1" : null };
    }) };
    if (tag === "TABLE") return { t: "table", items: [...el.rows].filter(vis).map((tr) => ({ t: "tr", items: [...tr.cells].map((td) => {
      const i = td.querySelector("input, textarea"), b = td.querySelector("button");
      if (i) return { t: "input", ref: R(i), value: i.value, label: "", text: i.placeholder || i.getAttribute("aria-label") || null, kb: KB(i) };
      if (b) return btn(b);
      return { t: "text", text: td.querySelector(":scope > .sr-only:only-child") ? "" : T(td), hint: td.tagName === "TH" ? "1" : null };
    }) })) };
    if (tag === "A") return link(el);
    if (/^H[1-6]$/.test(tag)) return { t: "subhead", text: T(el) };
    if (tag === "LABEL" && el.querySelector("input[type=radio]")) { const r = el.querySelector("input[type=radio]");
      return { t: "radio", ref: R(r), text: T(el), label: T(el.querySelector("b")) || null, hint: T(el.querySelector("small")) || null, on: r.checked, disabled: r.disabled || null }; }
    if (c.contains("sec-head")) return { t: "head", title: T(el.querySelector(".sec-title")) || T(el), hint: T(el.querySelector(".hint")) || null };
    if (c.contains("sel-head")) {
      const inp = el.querySelector("input"), nm = el.querySelector(".nm");
      return { t: "sel", src: thumb(el.querySelector("img")) || (el.querySelector(":scope > svg") ? svgSrc(el.querySelector(":scope > svg")) : null), ref: R(inp), value: inp ? inp.value : T(nm?.querySelector("strong")), meta: T(nm?.querySelector("span:last-child")) };
    }
    if (c.contains("fields")) return { t: "fields", items: [...el.querySelectorAll(".field")].filter(vis).map((f) => {
      const i = f.querySelector("input"); return { t: "field", ref: R(i), label: T(f.querySelector("label")), value: i?.value ?? "", unit: T(f.querySelector(".unit")), kb: KB(i) }; }) };
    if (c.contains("lib")) return { t: "assets", items: [...el.querySelectorAll(".tile")].map((tile) => ({ t: "asset",
      ref: R(tile.querySelector(".tile-main")), src: thumb(tile.querySelector("img")), label: T(tile.querySelector(".meta span")),
      meta: T(tile.querySelector(".tag")), alt: R(tile.querySelector(".tile-acts .x")), altLabel: tile.querySelector(".tile-acts .x")?.title || null, sample: !!tile.querySelector(".tag.sample") || null })) };
    if (c.contains("shortcuts")) { const s = [...el.children].map(T), items = []; for (let i = 0; i < s.length; i += 2) items.push({ t: "key", label: s[i], text: s[i + 1] }); return { t: "keys", items }; }
    if (c.contains("row")) {
      const range = el.querySelector("input[type=range]");
      if (range) return { t: "slider", ref: R(range), label: T(el.querySelector(".lbl")), min: +range.min, max: +range.max, step: +range.step || 1, num: +range.value, value: T(el.querySelector(".val")) };
      if (el.querySelector(".swatches")) return { t: "swatches", label: T(el.querySelector(".lbl")), items: [...el.querySelectorAll(".swatches button")].map(sw) };
      const cb = el.querySelector("input[type=checkbox]");
      if (cb) return { t: "toggle", ref: R(cb), label: T(el.querySelector(".lbl")), text: T(cb.closest("label")) || T(el), on: cb.checked };
    }
    if (tag === "DETAILS") {
      const s = el.querySelector(":scope > summary"), items = [];
      for (const k of el.children) if (k !== s && vis(k)) { const n = node(k); if (n === undefined) walk(k, items); else if (n) items.push(n); }
      return { t: "group", ref: R(s), title: T(s?.firstElementChild) || T(s), hint: T(s?.querySelector(".save-more-on")) || null, on: el.open, items };
    }
    if (c.contains("name-row")) { const i = el.querySelector("input"); return { t: "input", ref: R(i), value: i.value, label: T(i.labels?.[0]), text: i.placeholder || null, unit: T(el.querySelector(".ext")) || null, kb: KB(i) }; }
    if (c.contains("dir-row")) { const b = el.querySelector("button"); return { t: "dir", text: T(el.querySelector(".dir-box")), ref: R(b), label: T(b) }; }
    // a find in the review: its checkbox and 보기 on one line, for a frame that draws them so
    if (window.__frameConfig?.toggleAct && tag === "LI" && el.closest(".find-list")) {
      const cb = el.querySelector("input[type=checkbox]"), b = el.querySelector("button");
      if (cb && b) return { t: "toggle", ref: R(cb), label: T(el.querySelector("b")), hint: [el.querySelector(".mono"), ...el.querySelectorAll(".badge")].map(T).filter(Boolean).join(" · ") || null, on: cb.checked, disabled: cb.disabled || null, alt: R(b), altLabel: T(b), meta: b.getAttribute("aria-label") };
    }
    // drawn with its input, unless the input is inside it (find and cover's review rows name their own checkbox)
    if (tag === "LABEL" && el.htmlFor && document.getElementById(el.htmlFor) && !el.contains(document.getElementById(el.htmlFor))) return null;
    // a checkbox's label: its bold part, and under it the small print or (find and cover's review) what was found
    if (tag === "LABEL" && el.querySelector("input[type=checkbox]")) { const cb = el.querySelector("input[type=checkbox]");
      return { t: "toggle", ref: R(cb), text: T(el), label: T(el.querySelector("b")) || null, hint: T(el.querySelector("small")) || T(el.querySelector(".mono")) || null, on: cb.checked, disabled: cb.disabled || null }; }
    if (tag === "BUTTON") return btn(el);
    if (tag === "TEXTAREA" || (tag === "INPUT" && !["checkbox", "radio", "range", "hidden", "file"].includes(el.type)))
      return { t: "input", ref: R(el), value: el.value, label: T(el.labels?.[0]) || el.getAttribute("aria-label") || "", text: el.placeholder || null, multi: tag === "TEXTAREA" || null, kb: KB(el) };
    if (tag === "SELECT") return { t: "select", ref: R(el), value: el.value, label: el.getAttribute("aria-label") || "",
      options: [...el.options].map((o) => ({ t: "opt", value: o.value, label: o.textContent })) };
    // a section of plain text and links (the Library's 서식, 저장 공간, about): still a head and its lines, not one paragraph
    if (el.querySelector(":scope > .sec-head")) return undefined;
    const kids = [...el.children].filter(vis);
    if (kids.length && kids.every((k) => k.tagName === "BUTTON")) return { t: "buttons", items: kids.map(btn) };
    if (!el.querySelector(INTERACTIVE)) {
      const s = T(el); if (!s) return null;
      const links = [...el.querySelectorAll("a")].filter(vis).map(link);
      const bare = (x) => x.replace(/\(.*?\)|[·|,\s]/g, "");
      if (links.length && bare(s) === bare(links.map((l) => l.label).join(""))) return { t: "links", items: links }; // a line of links only
      const err = c.contains("err") || el.getAttribute("role") === "alert";
      return { t: "text", text: s, hint: err ? "err" : c.contains("hint") || el.closest(".hint") ? "1" : null, items: links.length ? links : null };
    }
    return undefined; // a container: look inside
  }
  function walk(root, out) {
    for (const el of root.children) {
      if (!vis(el)) continue;
      const n = node(el);
      if (n === undefined) walk(el, out); else if (Array.isArray(n)) out.push(...n); else if (n) out.push(n);
    }
  }
  // Android: the page's phone layout shows one side panel at a time as a bottom sheet (SHEET.side: the editor's
  // #ed-side, or the Library's #home-side); mirror the open one, else the editor's, with its title and stop
  function snap() {
    timer = 0;
    const open = window.__pdfe?.SHEET?.side || null;
    const side = open || document.querySelector("#ed-side");
    const body = side?.querySelector(".side-body"); if (!body) return;
    const out = []; walk(body, out);
    const j = JSON.stringify({ side: side.id, open: !!open, mode: side.dataset.mode || "lib",
      title: T(side.querySelector(".sheet-title")), nodes: out });
    if (j !== last) { last = j; __nativePost("panel", j); }
  }
  function schedule() { if (!timer) timer = setTimeout(snap, 40); }
  const start = () => {
    const sides = [...document.querySelectorAll("#ed-side, #home-side")]; if (sides.length < 2) return setTimeout(start, 200);
    const mo = new MutationObserver((ms) => { if (ms.some((m) => m.attributeName !== "data-nref")) schedule(); });
    for (const side of sides) mo.observe(side, { subtree: true, childList: true, attributes: true, characterData: true });
    setInterval(snap, 400); schedule();
  };
  start();
  // the same reader, for the frame's other mirrors (dialogs, menus: Overlays.swift)
  window.__shellKit = { R, T, vis, btn, walk: (root) => { const out = []; if (root) walk(root, out); return out; } };
  // native → page
  window.__shellAct = (ref, op, v) => {
    const el = document.querySelector(`[data-nref="${ref}"]`); if (!el) return;
    const fire = (type) => el.dispatchEvent(new Event(type, { bubbles: true }));
    if (op === "click") el.click();
    else if (op === "begin") el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    else if (op === "input") { el.value = v; fire("input"); }
    else if (op === "commit") { el.value = v; fire("input"); fire("change"); }
    else if (op === "check") { el.checked = !!v; fire("input"); fire("change"); }
    else if (op === "open") { const d = el.closest("details"); if (d) d.open = !!v; } // a synthetic click on <summary> doesn't toggle here
    schedule();
  };
})();
