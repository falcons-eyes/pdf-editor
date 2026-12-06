import AppKit
import SwiftUI
import UniformTypeIdentifiers
import WebKit

/// A page menu (`openMenu`), read when it opens: the page's own menu stays in the DOM, invisible, and a real NSMenu
/// is shown in its place. Picking an item clicks the hidden one, so the page runs exactly what it would have.
struct MenuMirror: Codable {
    var ref: String
    var label: String
    var items: [PanelNode]
    var x: Double, y: Double
}

/// A page dialog drawn as a native sheet (only the ones in `Shell.mirroredDialogs`). Same idea as the inspector.
/// Not Equatable on purpose: @Observable skips change notifications for values that compare equal.
struct DialogMirror: Codable, Identifiable {
    var id: String
    var title: String
    var body: [PanelNode]
    var foot: [PanelNode]
}

extension Shell {
    /// Dialogs mirrored natively. Others (drawing a signature, the page sorter, …) stay web: they are canvases or
    /// long custom layouts that a generic mirror can't draw well.
    static let mirroredDialogs = ["dlg-save"]

    static var overlayCSS: String {
        """
        html.native-shell .menu, html.native-shell .menu-veil { visibility: hidden !important; }
        \(mirroredDialogs.map { "html.native-shell #\($0)" }.joined(separator: ", ")) { opacity: 0 !important; pointer-events: none !important; }
        \(mirroredDialogs.map { "html.native-shell #\($0)::backdrop" }.joined(separator: ", ")) { background: transparent !important; backdrop-filter: none !important; }
        """
    }

    static var overlayScript: String {
        #"""
        (() => {
          const MIRROR = new Set(__MIRROR__);
          const kit = () => window.__shellKit;
          const post = (name, v) => window.webkit.messageHandlers[name].postMessage(v);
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
          // dialogs
          let last = "", timer = 0;
          function snap() {
            timer = 0;
            const d = [...document.querySelectorAll("dialog[open]")].find((x) => MIRROR.has(x.id));
            let j = "null";
            if (d && kit()) j = JSON.stringify({ id: d.id, title: kit().T(d.querySelector(".dlg-head h2")),
              body: kit().walk(d.querySelector(".dlg-body")),
              foot: [...d.querySelectorAll(".dlg-foot button")].filter(kit().vis).map(kit().btn) });
            if (j !== last) { last = j; post("dialog", j); }
          }
          const schedule = () => { if (!timer) timer = setTimeout(snap, 30); };
          new MutationObserver((ms) => { if (ms.some((m) => m.attributeName !== "data-nref")) schedule(); })
            .observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true });
          setInterval(() => { if (last !== "null") snap(); }, 300); // typed values change no attribute
          // the page's folder and file pickers (desktop.dialog.open) become the system's open panel
          (async () => {
            const d = await window.claude?.use?.("desktop").catch(() => null);
            if (d?.dialog) d.dialog.open = async (o) => (await window.webkit.messageHandlers.pick.postMessage(JSON.parse(JSON.stringify(o || {})))) ?? null;
          })();
        })();
        """#.replacingOccurrences(of: "__MIRROR__", with: "[" + mirroredDialogs.map { "\"\($0)\"" }.joined(separator: ",") + "]")
    }

    // MARK: menus

    func receiveMenu(_ json: String) {
        guard let m = try? JSONDecoder().decode(MenuMirror.self, from: Data(json.utf8)) else { print("menu: undecodable \(json.prefix(200))"); return }
        print("menu: \(m.items.compactMap(\.label)) at \(Int(m.x)),\(Int(m.y))"); fflush(stdout) // spike log
        // pop after this message returns: NSMenu tracking runs its own loop
        DispatchQueue.main.async { self.popMenu(m) }
    }

    private func popMenu(_ m: MenuMirror) {
        guard let wv = webView else { return }
        // test hook: SPIKE_AUTOPICK="파일로 저장" picks that item once instead of tracking the menu (a background app's
        // menu closes at once, so automation can't pick from it)
        if let want = ProcessInfo.processInfo.environment["SPIKE_AUTOPICK"], !autoPicked, let it = m.items.first(where: { $0.label == want }) {
            autoPicked = true
            print("menu: auto-picked \(want)"); fflush(stdout)
            menuFromToolbar = false
            return menuAction(m.ref, it.ref)
        }
        let menu = NSMenu(title: m.label)
        menu.autoenablesItems = false
        let target = MenuPick.shared
        target.mirror = m
        for (i, n) in m.items.enumerated() {
            switch n.t {
            case "sep": menu.addItem(.separator())
            case "head": menu.addItem(.sectionHeader(title: n.title ?? ""))
            default:
                let it = NSMenuItem(title: n.label ?? "", action: #selector(MenuPick.pick(_:)), keyEquivalent: "")
                it.target = target
                it.tag = i
                it.isEnabled = n.disabled != true
                it.state = n.on == true ? .on : .off
                if let sym = Self.menuSymbol(n.label ?? "") { it.image = NSImage(systemSymbolName: sym, accessibilityDescription: nil) }
                if n.danger == true {
                    it.attributedTitle = NSAttributedString(string: n.label ?? "", attributes: [.foregroundColor: NSColor.systemRed, .font: NSFont.menuFont(ofSize: 0)])
                }
                menu.addItem(it)
            }
        }
        let picked: Bool
        if menuFromToolbar, let content = wv.window?.contentView {
            // 완료 in the toolbar: right-aligned under the button, at the window's right edge
            menuFromToolbar = false
            let x = content.bounds.width - menu.size.width - 10, below = topInset + 2
            picked = menu.popUp(positioning: nil, at: NSPoint(x: x, y: content.isFlipped ? below : content.bounds.height - below), in: content)
        } else {
            let p = NSPoint(x: m.x, y: wv.isFlipped ? m.y : wv.bounds.height - m.y)
            picked = menu.popUp(positioning: nil, at: p, in: wv)
        }
        print("menu: closed, picked=\(picked)"); fflush(stdout) // spike log
        if !picked { menuAction(m.ref, nil) }
    }

    func menuAction(_ menuRef: String, _ itemRef: String?) {
        webView?.callAsyncJavaScript("window.__shellMenu?.(m, i)", arguments: ["m": menuRef, "i": itemRef ?? NSNull()], in: nil, in: .page) { _ in }
    }

    static func menuSymbol(_ label: String) -> String? {
        let map: [(String, String)] = [
            ("파일로 저장", "square.and.arrow.down"), ("Save as file", "square.and.arrow.down"), ("서식으로 저장", "doc.badge.gearshape"),
            ("여러 개", "square.stack"), ("Make many", "square.stack"), ("보내기 전", "checkmark.shield"),
            ("조정", "slider.horizontal.3"), ("Adjust", "slider.horizontal.3"), ("복제", "plus.square.on.square"), ("Duplicate", "plus.square.on.square"),
            ("가운데", "scope"), ("Center", "scope"), ("모든 쪽", "square.stack.3d.up"), ("옮기기", "arrow.right.doc.on.clipboard"),
            ("간인", "seal"), ("지우기", "trash"), ("삭제", "trash"), ("빼기", "minus.circle"), ("Remove", "trash"), ("Delete", "trash"),
            ("회전", "rotate.right"), ("Rotate", "rotate.right"), ("이름", "pencil"), ("Rename", "pencil"), ("열기", "doc"), ("Open", "doc"),
            ("Finder", "folder"), ("정보", "info.circle"), ("About", "info.circle"), ("봉인 확인", "checkmark.seal"), ("봉인", "seal"),
        ]
        return map.first(where: { label.contains($0.0) })?.1
    }

    // MARK: dialogs

    func receiveDialog(_ json: String) {
        if json == "null" { dialog = nil; return }
        guard let d = try? JSONDecoder().decode(DialogMirror.self, from: Data(json.utf8)) else { return }
        dialog = d
    }

    /// The sheet was dismissed natively (Esc, or a cancel that got there first): close the page's dialog too.
    func cancelDialog() {
        guard dialog != nil else { return }
        dialog = nil
        run("for (const d of document.querySelectorAll('dialog[open]')) if (\(Self.mirroredDialogs).includes(d.id)) d.close(); void 0")
    }

    // MARK: the page's pickers

    /// `desktop.dialog.open` from the page: a system open panel. The dev server serves files from the spike's temp
    /// home ("~"), so a folder must be inside it; a picked file from elsewhere is copied into ~/Documents first.
    func pick(_ o: [String: Any]) -> [String]? {
        let kind = o["kind"] as? String ?? "pdf"
        let panel = NSOpenPanel()
        panel.canChooseDirectories = kind == "folder"
        panel.canChooseFiles = kind != "folder"
        panel.canCreateDirectories = kind == "folder"
        panel.allowsMultipleSelection = (o["multiple"] as? Bool) ?? false
        if kind == "pdf" { panel.allowedContentTypes = [.pdf] } else if kind == "image" { panel.allowedContentTypes = [.image] }
        if let t = o["title"] as? String { panel.message = t }
        let home = server.home.standardizedFileURL.path
        if let start = o["start"] as? String { panel.directoryURL = URL(fileURLWithPath: start.replacingOccurrences(of: "~", with: home, options: .anchored)) }
        guard panel.runModal() == .OK else { return nil }
        var out: [String] = []
        for url in panel.urls {
            let p = url.standardizedFileURL.path
            if p == home || p.hasPrefix(home + "/") { out.append("~" + p.dropFirst(home.count)); continue }
            if kind == "folder" {
                let a = NSAlert()
                a.messageText = "이 스파이크는 임시 홈 폴더 안에서만 저장할 수 있습니다."
                a.informativeText = home
                a.runModal()
                return nil
            }
            let dst = server.documents.appendingPathComponent(url.lastPathComponent)
            try? FileManager.default.removeItem(at: dst)
            guard (try? FileManager.default.copyItem(at: url, to: dst)) != nil else { continue }
            out.append("~/Documents/" + url.lastPathComponent)
        }
        return out.isEmpty ? nil : out
    }
}

@MainActor final class MenuPick: NSObject {
    static let shared = MenuPick()
    var mirror: MenuMirror?
    @objc func pick(_ sender: NSMenuItem) {
        guard let m = mirror, m.items.indices.contains(sender.tag) else { return }
        Shell.shared.menuAction(m.ref, m.items[sender.tag].ref)
    }
}

/// `desktop.dialog.open` answers with a value, so it needs a reply handler.
final class PickHandler: NSObject, WKScriptMessageHandlerWithReply {
    func userContentController(_ ucc: WKUserContentController, didReceive message: WKScriptMessage, replyHandler: @escaping @MainActor @Sendable (Any?, String?) -> Void) {
        let o = message.body as? [String: Any] ?? [:]
        MainActor.assumeIsolated {
            // after this message returns, so the modal panel doesn't run inside WebKit's callback
            DispatchQueue.main.async { replyHandler(Shell.shared.pick(o) ?? NSNull(), nil) }
        }
    }
}

// MARK: - The sheet

struct DialogSheet: View {
    let shell: Shell
    let first: DialogMirror
    /// read here, not passed in: the sheet's item only changes identity per dialog, so its content must observe the
    /// shell itself to follow the page
    private var d: DialogMirror { shell.dialog ?? first }

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    ForEach(Array(d.body.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
                } header: {
                    Text(d.title).font(.title3.weight(.semibold)).foregroundStyle(.primary)
                }
            }
            .formStyle(.grouped)
            .environment(\.dialogSubmit, submit)
            HStack {
                Spacer()
                ForEach(Array(d.foot.enumerated()), id: \.offset) { _, b in
                    if b.primary == true {
                        Button(b.label ?? "") { shell.act(b.ref, "click") }
                            .keyboardShortcut(.defaultAction)
                            .disabled(b.disabled == true)
                    } else {
                        Button(b.label ?? "") { shell.act(b.ref, "click") }
                            .keyboardShortcut(b.cancel == true ? .cancelAction : nil)
                            .disabled(b.disabled == true)
                    }
                }
            }
            .controlSize(.large)
            .padding(.horizontal, 20).padding(.bottom, 16).padding(.top, 4)
        }
        .frame(width: 500)
        .frame(minHeight: 320, idealHeight: 560, maxHeight: 760)
    }

    private var submit: () -> Void {
        { if let b = d.foot.first(where: { $0.primary == true }), b.disabled != true { shell.act(b.ref, "click") } }
    }
}
