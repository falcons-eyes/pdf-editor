import SwiftUI

// iPad: the page's thumbnail rail (`#rail`) as a floating glass sidebar on the leading edge, as in the macOS spike
// (spikes/mac-native-shell, Rail.swift): a List of page thumbnails with the current page selected, drag to reorder,
// the page's own page menu as a UIMenu. The web rail stays in the DOM, laid out off screen at its full height, so the
// page keeps rendering every thumbnail and running its own moves; native only shows them. The page itself hides its
// rail below 1080 px (and drops it from its compact layout), which an iPad in portrait always is.

/// One page in the rail. `key` changes when the page reloads its pages (a move, a rotation), so pictures are re-sent.
struct RailItem: Codable, Equatable, Identifiable {
    var key: Int
    var i: Int
    var aspect: Double
    var cur: Bool
    var dot: Bool
    var label: String
    var id: Int { key }
}

struct RailMirror: Codable, Equatable {
    var hidden = false
    var label = ""
    var menuLabel = ""
    var items: [RailItem] = []
}

extension Shell {
    func receiveRail(_ json: String) {
        guard let r = try? JSONDecoder().decode(RailMirror.self, from: Data(json.utf8)), r != rail else { return }
        if r.items.map(\.key) != rail.items.map(\.key) { log("rail: \(r.items.count) pages, hidden=\(r.hidden)") }
        rail = r
        let live = Set(r.items.map(\.key))
        if !live.isEmpty { railThumbs = railThumbs.filter { live.contains($0.key) } }
    }

    func receiveRailThumb(_ json: String) {
        struct T: Decodable { var key: Int; var src: String }
        guard let t = try? JSONDecoder().decode(T.self, from: Data(json.utf8)) else { return }
        railThumbs[t.key] = t.src
    }

    /// The page's own actions on its rail thumbnail: go there, move it, open its menu.
    func railGo(_ i: Int) {
        log("rail: go \(i)")
        run("window.__shellRail?.('go', \(i)); void 0")
    }
    func railMove(_ from: Int, before to: Int) {
        log("rail: move \(from) → before \(to)")
        run("window.__shellRail?.('move', \(from), \(to)); void 0")
    }
    /// The page opens its page menu at the off-screen thumbnail; the menu pops at `at` (window coordinates) instead.
    func railMenu(_ i: Int, at: CGPoint) {
        menus.at = at
        log("rail: menu \(i) at \(Int(at.x)),\(Int(at.y))")
        run("window.__shellRail?.('menu', \(i)); void 0")
        DispatchQueue.main.asyncAfter(deadline: .now() + 1) { self.menus.at = nil } // no menu came: don't move the next one
    }

    var railShown: Bool { inEditor && !rail.hidden && !rail.items.isEmpty }

    /// 쪽 목록 보기/가리기: the page's own toggle (its button is hidden in the compact layout but still works), so its
    /// saved preference follows.
    func setRailShown(_ shown: Bool) {
        guard inEditor, shown == rail.hidden else { return }
        log("rail: \(shown ? "show" : "hide")")
        rail.hidden = !shown // optimistic, so the sidebar doesn't bounce back while the page catches up
        press("#btn-rail")
    }

    static let railScript = """
    (() => {
      const keys = new WeakMap(); let n = 0; const sent = new Set(); let last = "";
      const key = (p) => { if (!keys.has(p)) keys.set(p, ++n); return keys.get(p); };
      // the page scrolls its rail to the current page; laid out off screen, that must never scroll anything else
      const siv = Element.prototype.scrollIntoView;
      Element.prototype.scrollIntoView = function (...a) { if (this.closest?.("#rail")) return; return siv.apply(this, a); };
      const post = (h, o) => window.webkit.messageHandlers[h].postMessage(JSON.stringify(o));
      const snap = () => {
        const P = window.__pdfe; if (!P || !P.S || !document.documentElement.classList.contains("native-rail")) return;
        const S = P.S, ed = S.view === "editor", pages = ed ? S.pages || [] : [];
        for (const p of pages) {
          const k = key(p);
          if (p.thumbDone && !sent.has(k) && p.thumbCanvas?.width) { sent.add(k); post("railthumb", { key: k, src: p.thumbCanvas.toDataURL("image/jpeg", 0.85) }); }
        }
        const b = document.querySelector("#btn-rail");
        const st = { hidden: !!S.prefs?.railHidden, label: document.querySelector("#rail")?.getAttribute("aria-label") || "",
          menuLabel: b?.getAttribute("aria-label") || b?.title || "",
          items: pages.map((p) => ({ key: key(p), i: p.i, aspect: p.w / p.h, cur: p.i === S.cur, dot: !!p.thumb?.querySelector(".dot"),
            label: p.thumb?.getAttribute("aria-label") || String(p.i + 1) })) };
        const j = JSON.stringify(st);
        if (j !== last) { last = j; window.webkit.messageHandlers.rail.postMessage(j); }
      };
      setInterval(snap, 150);
      const th = (i) => window.__pdfe?.S?.pages?.[i]?.thumb;
      window.__shellRail = (op, i, to) => {
        const a = th(i); if (!a) return false;
        if (op === "go") { a.click(); return true; }
        if (op === "menu") {
          const r = a.getBoundingClientRect();
          a.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 4, clientY: r.top + 4 }));
          return true;
        }
        if (op === "move") {
          // the rail's own drag and drop: before page `to`, or after the last page
          const n = window.__pdfe.S.pages.length, before = to < n, b = th(before ? to : n - 1);
          if (!b || a === b && before) return false;
          const dt = new DataTransfer(), r = b.getBoundingClientRect(), o = { bubbles: true, cancelable: true, dataTransfer: dt };
          a.dispatchEvent(new DragEvent("dragstart", o));
          b.dispatchEvent(new DragEvent("dragover", { ...o, clientX: r.left + r.width / 2, clientY: before ? r.top + 2 : r.bottom - 2 }));
          b.dispatchEvent(new DragEvent("drop", o));
          a.dispatchEvent(new DragEvent("dragend", o));
          return true;
        }
        return false;
      };
    })();
    """

    /// iPad (`native-rail`): the web rail keeps a layout (so the page's IntersectionObserver, rooted at #rail, keeps
    /// rendering thumbnails) but off screen, at its full height, so every page's thumbnail counts as visible.
    static let railCSS = """
    html.native-rail #rail, html.native-rail .main.no-rail #rail { display: block !important; position: fixed !important; left: -12000px !important;
      top: 0 !important; width: 156px !important; height: auto !important; max-height: none !important; overflow: visible !important;
      visibility: visible !important; padding-top: 0 !important; }
    /* a fixed rail leaves the grid, and auto placement would put the stage in the rail's 0-wide column */
    html.native-rail #main > #stage { grid-column: 2; }
    /* the page's one-column layout (an iPad in portrait, beside the inspector) has no column 2: the stage would get an
       implicit auto one, as wide as the pages in it. Fitting the zoom to that width (a rotation, a zoom out) then keeps
       the small pages and pushes them aside. Give it the room left of nothing instead. */
    @media (max-width: 879px), (pointer: coarse) and (max-height: 520px) {
      html.native-rail .main, html.native-rail .main.no-side, html.native-rail .main.no-rail { grid-template-columns: 0 minmax(0, 1fr) !important; }
    }
    """
}

/// The floating sidebar: the page's thumbnails, the current page selected. Tapping one goes there; dragging one
/// reorders them (List's own drag); the current page's ⋯ opens the page's page menu.
struct RailView: View {
    @Bindable var shell: Shell
    static let width: CGFloat = 132

    var body: some View {
        ScrollViewReader { proxy in
            List(selection: Binding(get: { shell.rail.items.first(where: \.cur)?.key },
                                    set: { k in if let it = shell.rail.items.first(where: { $0.key == k }), !it.cur { shell.railGo(it.i) } })) {
                ForEach(shell.rail.items) { it in
                    RailRow(shell: shell, item: it).tag(it.key)
                        .listRowBackground(it.cur ? RoundedRectangle(cornerRadius: 14).fill(Color.accentColor.opacity(0.16)) : nil)
                        .listRowInsets(EdgeInsets(top: 2, leading: 8, bottom: 2, trailing: 8))
                        .listRowSeparator(.hidden)
                }
                .onMove { from, to in
                    guard let f = from.first else { return }
                    shell.railMove(f, before: to)
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .contentMargins(.vertical, 10, for: .scrollContent)
            .accessibilityLabel(shell.rail.label)
            .onChange(of: shell.rail.items.first(where: \.cur)?.key) { _, k in
                if let k { withAnimation(Motion.reduced ? nil : .default) { proxy.scrollTo(k) } }
            }
        }
        .frame(width: Self.width)
        .glassEffect(.regular, in: .rect(cornerRadius: 26))
    }
}

private struct RailRow: View {
    let shell: Shell
    let item: RailItem
    @State private var menuAt: CGRect = .zero

    var body: some View {
        VStack(spacing: 4) {
            Group {
                if let src = shell.railThumbs[item.key] { Thumb(src: src) } else { Color.white }
            }
            .aspectRatio(item.aspect, contentMode: .fit)
            .frame(width: item.aspect >= 1 ? 90 : 90 * item.aspect, height: item.aspect >= 1 ? 90 / item.aspect : 90)
            .clipShape(.rect(cornerRadius: 3))
            .shadow(color: .black.opacity(0.18), radius: 2, y: 1)
            .overlay(alignment: .topTrailing) {
                if item.dot { SignedBadge() }
            }
            // VoiceOver: the page's own label for its thumbnail, and going there
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(item.label)
            .accessibilityAddTraits(item.cur ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { if !item.cur { shell.railGo(item.i) } }
            // what a drag does, for VoiceOver and Switch Control
            .accessibilityActions {
                if item.i > 0 { Button(shell.w("앞으로 옮기기", "Move Up")) { shell.railMove(item.i, before: item.i - 1) } }
                if item.i + 1 < shell.rail.items.count { Button(shell.w("뒤로 옮기기", "Move Down")) { shell.railMove(item.i, before: item.i + 2) } }
            }
            HStack(spacing: 2) {
                Text("\(item.i + 1)").font(.caption).monospacedDigit().foregroundStyle(item.cur ? Color.accentColor : .secondary)
                    .accessibilityHidden(true)
                if item.cur {
                    // the page's own page menu (rotate, move, delete, …) for this page, as a UIMenu at this button
                    Button { shell.railMenu(item.i, at: CGPoint(x: menuAt.midX, y: menuAt.maxY)) } label: {
                        Image(systemName: "ellipsis").font(.body.weight(.semibold)).frame(width: 44, height: 32).contentShape(.rect)
                    }
                    .buttonStyle(.borderless)
                    .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { menuAt = $0 }
                    .accessibilityLabel(item.label + shell.w(" 메뉴", " menu"))
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 6)
        .contentShape(.rect)
        .hoverEffect(.highlight)
        // a right click (trackpad, mouse) on any page: its menu, as on the Mac
        .overlay(SecondaryClick { shell.railMenu(item.i, at: $0) })
    }
}

/// Takes only a secondary click (a mouse or trackpad on iPad); touches and plain clicks go to the row under it.
private struct SecondaryClick: UIViewRepresentable {
    let action: (CGPoint) -> Void
    func makeUIView(context: Context) -> V { let v = V(); v.backgroundColor = .clear; return v }
    func updateUIView(_ v: V, context: Context) { v.action = action }
    final class V: UIView {
        var action: ((CGPoint) -> Void)?
        override init(frame: CGRect) {
            super.init(frame: frame)
            let t = UITapGestureRecognizer(target: self, action: #selector(tap(_:)))
            t.buttonMaskRequired = .secondary
            t.allowedTouchTypes = [UITouch.TouchType.indirectPointer.rawValue as NSNumber]
            addGestureRecognizer(t)
        }
        required init?(coder: NSCoder) { fatalError() }
        override func point(inside p: CGPoint, with e: UIEvent?) -> Bool { e?.buttonMask.contains(.secondary) == true && super.point(inside: p, with: e) }
        @objc private func tap(_ g: UITapGestureRecognizer) { action?(g.location(in: nil)) }
    }
}
