import AppKit
import SwiftUI

// The page's thumbnail rail (`#rail`) as the window's sidebar, like Preview's: a List of page thumbnails with the
// current page selected, drag to reorder, right-click for the page's own page menu. The web rail stays in the DOM,
// laid out off screen, so the page keeps rendering its thumbnails and running its own moves; native only shows them.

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
    var items: [RailItem] = []
}

extension Shell {
    func receiveRail(_ json: String) {
        guard let r = try? JSONDecoder().decode(RailMirror.self, from: Data(json.utf8)), r != rail else { return }
        if r.items.map(\.key) != rail.items.map(\.key) { print("rail: \(r.items.count) pages, hidden=\(r.hidden)"); fflush(stdout) }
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
    func railGo(_ i: Int) { run("window.__shellRail?.('go', \(i)); void 0") }
    func railMove(_ from: Int, before to: Int) {
        print("rail: move \(from) → before \(to)"); fflush(stdout)
        run("window.__shellRail?.('move', \(from), \(to)); void 0")
    }
    func railMenu(_ i: Int) {
        menuAtMouse = true
        run("window.__shellRail?.('menu', \(i)); void 0")
    }

    /// The page's rail column (`--rail-w`), which the native list covers.
    static let railWidth: CGFloat = 156

    /// 썸네일 줄 보기/가리기: the page's own toggle, so its saved preference and fit-to-width follow.
    func setRailShown(_ shown: Bool) {
        guard inEditor, shown == rail.hidden else { return }
        print("rail: \(shown ? "show" : "hide")"); fflush(stdout)
        rail.hidden = !shown // optimistic, so the split view doesn't bounce back while the page catches up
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
        const P = window.__pdfe; if (!P || !P.S) return;
        const S = P.S, ed = S.view === "editor", pages = ed ? S.pages || [] : [];
        for (const p of pages) {
          const k = key(p);
          if (p.thumbDone && !sent.has(k) && p.thumbCanvas?.width) { sent.add(k); post("railthumb", { key: k, src: p.thumbCanvas.toDataURL("image/jpeg", 0.85) }); }
        }
        const st = { hidden: !!S.prefs?.railHidden, label: document.querySelector("#rail")?.getAttribute("aria-label") || "",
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

    /// The web rail keeps its layout (so the page's IntersectionObserver keeps rendering thumbnails) but off screen, at
    /// its full height, so every page's thumbnail counts as visible and gets rendered.
    static let railCSS = """
    html.native-shell #rail { position: fixed !important; left: -12000px !important; top: 0 !important; width: 156px !important;
      height: auto !important; max-height: none !important; overflow: visible !important; visibility: visible !important; padding-top: 0 !important; }
    """
}

/// The sidebar: the page's thumbnails, the current page selected. Clicking one goes there; dragging reorders them
/// (List's own insertion line); right-click opens the page's page menu as a native menu.
struct RailView: View {
    @Bindable var shell: Shell

    var body: some View {
        List(selection: Binding(get: { shell.rail.items.first(where: \.cur)?.key },
                                set: { k in if let it = shell.rail.items.first(where: { $0.key == k }), !it.cur { shell.railGo(it.i) } })) {
            ForEach(shell.rail.items) { it in
                RailRow(shell: shell, item: it).tag(it.key)
            }
            .onMove { from, to in
                guard let f = from.first else { return }
                shell.railMove(f, before: to)
            }
        }
        .listStyle(.sidebar)
        .scrollContentBackground(.hidden)
        .accessibilityLabel(shell.rail.label)
    }
}

private struct RailRow: View {
    let shell: Shell
    let item: RailItem

    var body: some View {
        VStack(spacing: 5) {
            Group {
                if let src = shell.railThumbs[item.key] { Thumb(src: src) } else { Color.white }
            }
            .aspectRatio(item.aspect, contentMode: .fit)
            .frame(width: item.aspect >= 1 ? 100 : 100 * item.aspect, height: item.aspect >= 1 ? 100 / item.aspect : 100)
            .clipShape(.rect(cornerRadius: 2))
            .shadow(color: .black.opacity(0.2), radius: 2, y: 1)
            .overlay(alignment: .topTrailing) {
                if item.dot { SignedBadge() }
            }
            Text("\(item.i + 1)").font(.caption).monospacedDigit().foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 6)
        .contentShape(.rect)
        .overlay(RightClick { shell.railMenu(item.i) })
        .help(item.label)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(item.label)
        // what a right click and a drag do, for VoiceOver and the keyboard
        .accessibilityActions {
            Button(shell.t(.pageMenu)) { shell.railMenu(item.i) }
            if item.i > 0 { Button(shell.t(.moveUp)) { shell.railMove(item.i, before: item.i - 1) } }
            if item.i + 1 < shell.rail.items.count { Button(shell.t(.moveDown)) { shell.railMove(item.i, before: item.i + 2) } }
        }
    }
}

/// Takes only right clicks (and control-clicks): everything else passes through to the List row underneath.
private struct RightClick: NSViewRepresentable {
    let action: () -> Void
    func makeNSView(context: Context) -> V { V() }
    func updateNSView(_ v: V, context: Context) { v.action = action }
    final class V: NSView {
        var action: (() -> Void)?
        override func hitTest(_ p: NSPoint) -> NSView? {
            guard let e = NSApp.currentEvent else { return nil }
            let right = e.type == .rightMouseDown || (e.type == .leftMouseDown && e.modifierFlags.contains(.control))
            return right ? super.hitTest(p) : nil
        }
        override func rightMouseDown(with event: NSEvent) { action?() }
        override func mouseDown(with event: NSEvent) { action?() } // control-click
    }
}
