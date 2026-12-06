import AppKit
import SwiftUI

/// One control or line of the page's side panel, as the mirror script read it from the DOM.
/// The page builds its panel differently for every kind of item (stamp, cover box, 간인, sign slot, …); instead of
/// re-writing each one in Swift, the frame reads whatever the page rendered and draws native controls for it.
/// Every action goes back to the hidden web element (`ref`), so the page's own logic, undo and validation still run.
struct PanelNode: Codable {
    var t: String
    var ref: String?
    var title: String?, hint: String?, text: String?
    var label: String?, value: String?, unit: String?, meta: String?
    var min: Double?, max: Double?, step: Double?, num: Double?
    var on: Bool?, disabled: Bool?, danger: Bool?, primary: Bool?, sample: Bool?, cancel: Bool?, multi: Bool?
    var src: String?, color: String?, key: String?, alt: String?
    var items: [PanelNode]?
    var options: [PanelNode]?
}

extension Shell {
    /// Page → native: the side panel as a flat list of nodes, sent when it changes (MutationObserver + a slow poll for
    /// values typed into inputs, which change no attribute).
    static let panelScript = #"""
    (() => {
      let seq = 0, last = "", timer = 0;
      const R = (el) => el ? (el.dataset.nref || (el.dataset.nref = String(++seq))) : null;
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
          if (i) return { t: "input", ref: R(i), value: i.value, label: "", text: i.placeholder || i.getAttribute("aria-label") || null };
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
          const i = f.querySelector("input"); return { t: "field", ref: R(i), label: T(f.querySelector("label")), value: i?.value ?? "", unit: T(f.querySelector(".unit")) }; }) };
        if (c.contains("lib")) return { t: "assets", items: [...el.querySelectorAll(".tile")].map((tile) => ({ t: "asset",
          ref: R(tile.querySelector(".tile-main")), src: thumb(tile.querySelector("img")), label: T(tile.querySelector(".meta span")),
          meta: T(tile.querySelector(".tag")), alt: R(tile.querySelector(".tile-acts .x")), sample: !!tile.querySelector(".tag.sample") || null })) };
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
        if (c.contains("name-row")) { const i = el.querySelector("input"); return { t: "input", ref: R(i), value: i.value, label: T(i.labels?.[0]), text: i.placeholder || null, unit: T(el.querySelector(".ext")) || null }; }
        if (c.contains("dir-row")) { const b = el.querySelector("button"); return { t: "dir", text: T(el.querySelector(".dir-box")), ref: R(b), label: T(b) }; }
        if (tag === "LABEL" && el.htmlFor && document.getElementById(el.htmlFor)) return null; // drawn with its input
        if (tag === "LABEL" && el.querySelector("input[type=checkbox]")) { const cb = el.querySelector("input[type=checkbox]");
          return { t: "toggle", ref: R(cb), text: T(el), label: T(el.querySelector("b")) || null, hint: T(el.querySelector("small")) || null, on: cb.checked, disabled: cb.disabled || null }; }
        if (tag === "BUTTON") return btn(el);
        if (tag === "TEXTAREA" || (tag === "INPUT" && !["checkbox", "radio", "range", "hidden", "file"].includes(el.type)))
          return { t: "input", ref: R(el), value: el.value, label: T(el.labels?.[0]) || el.getAttribute("aria-label") || "", text: el.placeholder || null, multi: tag === "TEXTAREA" || null };
        if (tag === "SELECT") return { t: "select", ref: R(el), value: el.value, label: el.getAttribute("aria-label") || "",
          options: [...el.options].map((o) => ({ t: "opt", value: o.value, label: o.textContent })) };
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
      function snap() {
        timer = 0;
        const body = document.querySelector("#ed-side .side-body"); if (!body) return;
        const out = []; walk(body, out);
        const j = JSON.stringify(out);
        if (j !== last) { last = j; window.webkit.messageHandlers.panel.postMessage(j); }
      }
      function schedule() { if (!timer) timer = setTimeout(snap, 40); }
      const start = () => {
        const side = document.querySelector("#ed-side"); if (!side) return setTimeout(start, 200);
        new MutationObserver((ms) => { if (ms.some((m) => m.attributeName !== "data-nref")) schedule(); })
          .observe(side, { subtree: true, childList: true, attributes: true, characterData: true });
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
    """#

    func act(_ ref: String?, _ op: String, _ value: Any? = nil) {
        guard let ref else { return }
        webView?.callAsyncJavaScript("window.__shellAct?.(r, o, v)", arguments: ["r": ref, "o": op, "v": value ?? NSNull()], in: nil, in: .page) { _ in }
    }

    func receivePanel(_ json: String) {
        guard let data = json.data(using: .utf8), let nodes = try? JSONDecoder().decode([PanelNode].self, from: data) else { return }
        panel = nodes
    }
}

// MARK: - Native inspector

struct InspectorView: View {
    @Bindable var shell: Shell

    private struct Group: Identifiable { let id: Int; var head: PanelNode?; var nodes: [PanelNode] }

    private var groups: [Group] {
        var out: [Group] = []
        for n in shell.panel {
            if n.t == "head" || out.isEmpty { out.append(Group(id: out.count, head: n.t == "head" ? n : nil, nodes: [])) }
            if n.t != "head" { out[out.count - 1].nodes.append(n) }
        }
        return out
    }

    var body: some View {
        Form {
            ForEach(groups) { g in
                Section {
                    ForEach(Array(g.nodes.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
                } header: {
                    if let h = g.head {
                        HStack {
                            Text(h.title ?? "")
                            Spacer()
                            if let hint = h.hint { Text(hint).foregroundStyle(.secondary).fontWeight(.regular) }
                        }
                    }
                }
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
    }
}

struct NodeView: View {
    let shell: Shell
    let node: PanelNode

    var body: some View {
        switch node.t {
        case "sel":
            HStack(spacing: 12) {
                Thumb(src: node.src).frame(width: 44, height: 44)
                VStack(alignment: .leading, spacing: 2) {
                    if node.ref != nil { CommitField(shell: shell, ref: node.ref, value: node.value ?? "", prompt: "").font(.headline) }
                    else { Text(node.value ?? "").font(.headline) }
                    Text(node.meta ?? "").font(.caption).foregroundStyle(.secondary)
                }
            }
        case "fields":
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 8) {
                let items = node.items ?? []
                ForEach(Array(stride(from: 0, to: items.count, by: 2)), id: \.self) { i in
                    GridRow {
                        FieldView(shell: shell, f: items[i])
                        if i + 1 < items.count { FieldView(shell: shell, f: items[i + 1]) }
                    }
                }
            }
        case "slider":
            SliderRow(shell: shell, node: node).id(node.ref)
        case "swatches" where (node.label ?? "").isEmpty:
            SwatchRow(shell: shell, items: node.items ?? [])
        case "swatches":
            LabeledContent(node.label ?? "") {
                HStack(spacing: 6) {
                    ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, s in
                        Button { shell.act(s.ref, "click") } label: {
                            HStack(spacing: 4) {
                                if let c = s.color.flatMap(Self.cssColor) { Circle().fill(c).frame(width: 9, height: 9) }
                                Text(s.label ?? "")
                            }
                        }
                        .buttonStyle(.bordered)
                        .tint(s.on == true ? .accentColor : nil)
                        .overlay(Capsule().strokeBorder(Color.accentColor, lineWidth: s.on == true ? 1.5 : 0))
                        .disabled(s.disabled == true)
                        .controlSize(.small)
                    }
                }
            }
        case "toggle":
            Toggle(isOn: Binding(get: { node.on == true }, set: { shell.act(node.ref, "check", $0) })) {
                if let l = node.label, !l.isEmpty { Text(l) } else { Text(node.text ?? "") }
                if let h = node.hint, !h.isEmpty { Text(h) } // the system draws it as the toggle's secondary line
            }
            .disabled(node.disabled == true)
        case "group":
            // a disclosure row (DisclosureGroup's own binding didn't fire from an accessibility press, so a plain button)
            Button { shell.act(node.ref, "open", !(node.on == true)) } label: {
                HStack {
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.bold)).foregroundStyle(.secondary)
                        .rotationEffect(.degrees(node.on == true ? 90 : 0))
                    Text(node.title ?? "")
                    Spacer()
                    if let h = node.hint, !h.isEmpty { Text(h).foregroundStyle(.secondary) }
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityAddTraits(node.on == true ? [.isSelected] : [])
            if node.on == true {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
            }
        case "dir":
            LabeledContent {
                Button(node.label ?? "") { shell.act(node.ref, "click") }
            } label: {
                Label(node.text ?? "", systemImage: "folder").lineLimit(1).truncationMode(.middle)
            }
        case "button":
            ActionButton(shell: shell, b: node)
        case "buttons":
            let items = node.items ?? []
            if node.key == "inline" {
                HStack(spacing: 8) {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, b in
                        Button { shell.act(b.ref, "click") } label: {
                            if let sym = ActionButton.symbol(b) { Label(b.label ?? "", systemImage: sym) } else { Text(b.label ?? "") }
                        }
                        .disabled(b.disabled == true)
                    }
                    Spacer(minLength: 0)
                }
            } else if items.count == 2, items.allSatisfy({ ($0.label ?? "").count <= 6 }) {
                HStack { ForEach(Array(items.enumerated()), id: \.offset) { _, b in ActionButton(shell: shell, b: b) } }
            } else {
                VStack(spacing: 6) { ForEach(Array(items.enumerated()), id: \.offset) { _, b in ActionButton(shell: shell, b: b) } }
            }
        case "assets":
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, a in AssetTile(shell: shell, a: a) }
            }
        case "keys":
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 5) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, k in
                    GridRow {
                        Text(k.label ?? "").font(.caption.monospaced()).padding(.horizontal, 5).padding(.vertical, 1)
                            .background(.quaternary, in: .rect(cornerRadius: 4))
                        Text(k.text ?? "").font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        case "input":
            if let l = node.label, !l.isEmpty {
                LabeledContent(l) {
                    HStack(spacing: 4) {
                        CommitField(shell: shell, ref: node.ref, value: node.value ?? "", prompt: node.text ?? "", multi: node.multi == true).textFieldStyle(.roundedBorder)
                        if let u = node.unit { Text(u).foregroundStyle(.secondary) }
                    }
                }
            } else {
                CommitField(shell: shell, ref: node.ref, value: node.value ?? "", prompt: node.text ?? "", multi: node.multi == true).textFieldStyle(.roundedBorder)
            }
        case "row":
            let items = node.items ?? []
            LabeledContent {
                if items.count > 1, items.allSatisfy({ $0.t == "button" }) {
                    HStack(spacing: 6) { ForEach(Array(items.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) } }
                } else {
                    VStack(alignment: .trailing, spacing: 6) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
                    }
                }
            } label: { Text(node.label ?? "") }
        case "pad":
            SignaturePad(shell: shell, node: node)
        case "pages":
            PageGrid(shell: shell, items: node.items ?? [])
        case "seg":
            let items = node.items ?? []
            Picker("", selection: Binding(get: { items.firstIndex(where: { $0.on == true }) ?? -1 },
                                          set: { if items.indices.contains($0) { shell.act(items[$0].ref, "click") } })) {
                ForEach(Array(items.enumerated()), id: \.offset) { i, b in Text(b.label ?? "").tag(i) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
        case "chips":
            FlowLayout(spacing: 6) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, b in
                    Button(b.label ?? "") { shell.act(b.ref, "click") }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .tint(b.on == true ? .accentColor : nil)
                        .disabled(b.disabled == true)
                }
            }
        case "image":
            HStack {
                Spacer(minLength: 0)
                Thumb(src: node.src)
                    .frame(maxWidth: min(node.num ?? 300, 440), maxHeight: min(node.max ?? 120, 220))
                Spacer(minLength: 0)
            }
            .padding(8)
            .background(.background.secondary, in: .rect(cornerRadius: 8))
        case "pre":
            ScrollView {
                Text(node.text ?? "").font(.caption.monospaced()).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(height: 300)
        case "list":
            ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, li in
                VStack(alignment: .leading, spacing: 3) {
                    Text(li.title ?? "").fontWeight(.medium)
                    if let t = li.text { Text(t).font(.callout).foregroundStyle(.secondary).italic() }
                }
                .opacity(li.hint != nil ? 0.7 : 1) // the page's "maybe" findings are lighter too
            }
        case "links":
            FlowLayout(spacing: 12, leading: true) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, l in
                    Button(l.label ?? "") { shell.act(l.ref, "click") }.buttonStyle(.link)
                }
            }
        case "link":
            Button(node.label ?? "") { shell.act(node.ref, "click") }.buttonStyle(.link)
        case "subhead":
            Text(node.text ?? "").font(.headline)
        case "radio":
            Button { shell.act(node.ref, "check", true) } label: {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: node.on == true ? "largecircle.fill.circle" : "circle")
                        .foregroundStyle(node.on == true ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(node.label ?? node.text ?? "")
                        if let h = node.hint, !h.isEmpty { Text(h).font(.callout).foregroundStyle(.secondary) }
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(node.disabled == true)
            .accessibilityAddTraits(node.on == true ? [.isSelected] : [])
        case "spacer":
            EmptyView()
        case "table":
            // the page's small grid (여러 개 만들기: column names, then one line per file)
            Grid(alignment: .leading, horizontalSpacing: 8, verticalSpacing: 6) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, tr in
                    GridRow {
                        ForEach(Array((tr.items ?? []).enumerated()), id: \.offset) { _, c in
                            switch c.t {
                            case "input":
                                CommitField(shell: shell, ref: c.ref, value: c.value ?? "", prompt: c.text ?? "").textFieldStyle(.roundedBorder)
                            case "button":
                                Button { shell.act(c.ref, "click") } label: { Image(systemName: Self.tableSymbol(c.label ?? "")) }
                                    .buttonStyle(.borderless)
                                    .help(c.label ?? "")
                                    .accessibilityLabel(c.label ?? "")
                                    .disabled(c.disabled == true)
                            default:
                                Text(c.text ?? "").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        case "select":
            Picker(node.label ?? "", selection: Binding(get: { node.value ?? "" }, set: { shell.act(node.ref, "commit", $0) })) {
                ForEach(Array((node.options ?? []).enumerated()), id: \.offset) { _, o in Text(o.label ?? "").tag(o.value ?? "") }
            }
        default:
            VStack(alignment: .leading, spacing: 4) {
                Text(node.text ?? "")
                    .font(node.hint != nil ? .callout : .body)
                    .foregroundStyle(node.hint == "err" ? AnyShapeStyle(.red) : node.hint != nil ? AnyShapeStyle(.secondary) : AnyShapeStyle(.primary))
                    .fixedSize(horizontal: false, vertical: true)
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, l in
                    Button(l.label ?? "") { shell.act(l.ref, "click") }.buttonStyle(.link)
                }
            }
        }
    }

    static func tableSymbol(_ label: String) -> String {
        if label.contains("추가") || label.contains("Add") { return "plus.circle" }
        if label.contains("지우기") || label.contains("빼기") || label.contains("Remove") || label.contains("Delete") { return "minus.circle" }
        return "ellipsis.circle"
    }

    static func cssColor(_ s: String) -> Color? {
        let nums = s.split(whereSeparator: { !"0123456789.".contains($0) }).compactMap { Double($0) }
        guard nums.count >= 3 else { return nil }
        if nums.count >= 4, nums[3] == 0 { return nil }
        return Color(red: nums[0] / 255, green: nums[1] / 255, blue: nums[2] / 255)
    }
}

private struct FieldView: View {
    let shell: Shell
    let f: PanelNode
    var body: some View {
        HStack(spacing: 6) {
            Text(f.label ?? "").foregroundStyle(.secondary).frame(minWidth: 12, alignment: .leading)
            CommitField(shell: shell, ref: f.ref, value: f.value ?? "", prompt: "")
                .textFieldStyle(.roundedBorder)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
            if let u = f.unit, !u.isEmpty { Text(u).font(.caption).foregroundStyle(.secondary) }
        }
    }
}

/// A text field that hands its value to the page on Return or when focus leaves, like the page's own `change`.
private struct CommitField: View {
    let shell: Shell
    let ref: String?
    let value: String
    let prompt: String
    var multi = false
    @State private var text = ""
    @FocusState private var focused: Bool
    @Environment(\.dialogSubmit) private var submit

    var body: some View {
        TextField("", text: $text, prompt: prompt.isEmpty ? nil : Text(prompt), axis: multi ? .vertical : .horizontal)
            .lineLimit(multi ? 2...5 : 1...1)
            .labelsHidden()
            .focused($focused)
            .onAppear { text = value }
            .onChange(of: value) { _, v in if !focused { text = v } }
            .onChange(of: text) { _, v in if submit != nil, v != value { shell.act(ref, "input", v) } }
            .onSubmit { if let submit { submit() } else { shell.act(ref, "commit", text) } }
            .onChange(of: focused) { _, f in if submit == nil, !f, text != value { shell.act(ref, "commit", text) } }
    }
}

private struct SliderRow: View {
    let shell: Shell
    let node: PanelNode
    @State private var v: Double = 0
    @State private var editing = false

    var body: some View {
        LabeledContent(node.label ?? "") {
            HStack {
                Slider(value: $v, in: (node.min ?? 0)...(node.max ?? 100), step: node.step ?? 1) { e in
                    editing = e
                    shell.act(node.ref, e ? "begin" : "commit", e ? nil : String(Int(v)))
                }
                .onChange(of: v) { _, nv in if editing { shell.act(node.ref, "input", String(Int(nv))) } }
                Text(node.value ?? "").monospacedDigit().foregroundStyle(.secondary).frame(width: 44, alignment: .trailing)
            }
        }
        .onAppear { v = node.num ?? 0 }
        .onChange(of: node.num) { _, n in if !editing { v = n ?? 0 } }
    }
}

private struct ActionButton: View {
    let shell: Shell
    let b: PanelNode
    var body: some View {
        Button(role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") } label: {
            Group {
                if let sym = Self.symbol(b) { Label(b.label ?? "", systemImage: sym) } else { Text(b.label ?? "") }
            }
            .frame(maxWidth: .infinity)
        }
        .buttonStyle(.bordered)
        .controlSize(.large)
        .tint(b.on == true ? .accentColor : (b.danger == true ? .red : nil))
        .disabled(b.disabled == true)
    }

    /// The page's buttons carry SVG icons; the frame picks the nearest SF Symbol from the button's id or label.
    static func symbol(_ b: PanelNode) -> String? {
        let key = (b.key ?? "") + " " + (b.label ?? "")
        let map: [(String, String)] = [
            ("pg-add-pdf", "doc.badge.plus"), ("pg-add-img", "photo.badge.plus"),
            ("mp-cover-box", "rectangle.fill"), ("mp-find", "text.magnifyingglass"), ("mp-kit", "person.text.rectangle"),
            ("mp-pages-open", "square.grid.2x2"), ("mp-pages-add-pdf", "doc.badge.plus"), ("mp-pages-add-img", "photo.badge.plus"),
            ("mp-presend", "checkmark.shield"), ("mp-hidden", "eye"), ("mp-verify", "seal"),
            ("mp-slot-sign", "signature"), ("mp-slot-check", "checkmark.square"), ("mp-slot-photo", "camera"), ("mp-kiosk", "person.2.wave.2"),
            ("f-ganin", "seal"), ("복제", "plus.square.on.square"), ("Duplicate", "plus.square.on.square"),
            ("가운데", "scope"), ("Center", "scope"), ("모든 쪽", "square.stack.3d.up"), ("every page", "square.stack.3d.up"),
            ("옮기기", "arrow.right.doc.on.clipboard"), ("Move", "arrow.right.doc.on.clipboard"), ("간인", "seal"),
            ("지우기", "trash"), ("삭제", "trash"), ("Remove", "trash"), ("Delete", "trash"),
            ("이미지", "photo"), ("Image", "photo"), ("직접 서명", "signature"), ("Draw", "signature"), ("글자", "textformat"), ("Text", "textformat"),
        ]
        return map.first(where: { key.contains($0.0) })?.1 // none rather than a made-up one
    }
}

private struct AssetTile: View {
    let shell: Shell
    let a: PanelNode
    @State private var hover = false
    var body: some View {
        Button { shell.act(a.ref, "click") } label: {
            VStack(alignment: .leading, spacing: 6) {
                Thumb(src: a.src)
                    .frame(maxWidth: .infinity).frame(height: 64)
                    .padding(6)
                    .background(.background.secondary, in: .rect(cornerRadius: 8))
                HStack(spacing: 4) {
                    Text(a.label ?? "").lineLimit(1)
                    Spacer(minLength: 0)
                    Text(a.meta ?? "").font(.caption2).foregroundStyle(.secondary)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(.quaternary, in: .capsule)
                }
                .font(.callout)
            }
            .padding(6)
            .background(hover ? AnyShapeStyle(.selection.opacity(0.25)) : AnyShapeStyle(.clear), in: .rect(cornerRadius: 10))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .contextMenu {
            Button("문서에 놓기") { shell.act(a.ref, "click") }
            if a.alt != nil { Button("보관함에서 빼기", role: .destructive) { shell.act(a.alt, "click") } }
        }
    }
}

struct Thumb: View {
    let src: String?
    var body: some View {
        if let src, let comma = src.firstIndex(of: ","), let data = Data(base64Encoded: String(src[src.index(after: comma)...])),
           let img = NSImage(data: data) {
            Image(nsImage: img).resizable().scaledToFit() // PNG thumbnails and inline SVG icons alike
        } else {
            RoundedRectangle(cornerRadius: 6).fill(.quaternary)
        }
    }
}

extension EnvironmentValues {
    /// Set inside a mirrored dialog: text fields hand every keystroke to the page and Return presses the dialog's
    /// default button, as in the page's own form.
    @Entry var dialogSubmit: (() -> Void)? = nil
}

/// The page's colour swatches without a label of their own (the row around them has it).
private struct SwatchRow: View {
    let shell: Shell
    let items: [PanelNode]
    var body: some View {
        HStack(spacing: 6) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, s in
                Button { shell.act(s.ref, "click") } label: {
                    HStack(spacing: 4) {
                        if let c = s.color.flatMap(NodeView.cssColor) { Circle().fill(c).frame(width: 9, height: 9) }
                        if let l = s.label, !l.isEmpty { Text(l) }
                    }
                }
                .buttonStyle(.bordered)
                .overlay(Capsule().strokeBorder(Color.accentColor, lineWidth: s.on == true ? 1.5 : 0))
                .disabled(s.disabled == true)
                .controlSize(.small)
                .help(s.label ?? "")
            }
        }
    }
}

/// Chips that wrap onto the next line, like the page's `flex-wrap` rows.
struct FlowLayout: Layout {
    var spacing: CGFloat = 6
    var leading = false
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(width: proposal.width ?? .infinity, subviews)
        return CGSize(width: rows.map(\.width).max() ?? 0, height: rows.last.map { $0.y + $0.height } ?? 0)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for row in arrange(width: bounds.width, subviews) {
            var x = leading ? bounds.minX : bounds.maxX - row.width // trailing by default: chips sit on the right of a LabeledContent
            for i in row.items {
                let sz = subviews[i].sizeThatFits(.unspecified)
                subviews[i].place(at: CGPoint(x: x, y: bounds.minY + row.y), proposal: .init(sz))
                x += sz.width + spacing
            }
        }
    }
    private struct Row { var items: [Int] = []; var width: CGFloat = 0; var y: CGFloat = 0; var height: CGFloat = 0 }
    private func arrange(width: CGFloat, _ subviews: Subviews) -> [Row] {
        var rows: [Row] = [Row()]
        for i in subviews.indices {
            let sz = subviews[i].sizeThatFits(.unspecified)
            if !rows[rows.count - 1].items.isEmpty, rows[rows.count - 1].width + spacing + sz.width > width {
                let last = rows[rows.count - 1]
                rows.append(Row(y: last.y + last.height + spacing))
            }
            var r = rows[rows.count - 1]
            r.width += (r.items.isEmpty ? 0 : spacing) + sz.width
            r.height = max(r.height, sz.height)
            r.items.append(i)
            rows[rows.count - 1] = r
        }
        return rows
    }
}
