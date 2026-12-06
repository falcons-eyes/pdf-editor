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

/// A page toast (`toast()`), drawn as a native glass banner. The page still owns it: its timer closes it, its
/// buttons run its actions, so the mirror only follows the hidden `#toasts` box.
struct ToastMirror: Codable, Identifiable, Equatable {
    struct Action: Codable, Equatable { var ref: String; var label: String }
    var id: String
    var text: String
    var err: Bool
    var actions: [Action]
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
    /// Dialogs mirrored natively. Drawing a signature and the page sorter have native views of their own
    /// (`SignaturePad`, `PageGrid`). The page's own file browser (`#dlg-files`) never opens here: the frame runs the
    /// page as the desktop app, so `browse()` asks `desktop.dialog.open`, which is the system's open panel (`pick`).
    static let mirroredDialogs = ["dlg-save", "dlg-move", "dlg-text", "dlg-form", "dlg-many", "dlg-verify", "dlg-sealer",
                                  "dlg-hidden", "dlg-about", "dlg-licenses", "dlg-draw", "dlg-pages"]

    static var overlayCSS: String {
        """
        html.native-shell .menu, html.native-shell .menu-veil, html.native-shell .toasts { visibility: hidden !important; }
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
            if (d?.dialog) d.dialog.open = async (o) => { const x = JSON.parse(JSON.stringify(o || {}));
              x.ok = window.__pdfe?.t?.("fb." + (x.kind || "pdf") + ".ok") || null;
              return (await window.webkit.messageHandlers.pick.postMessage(x)) ?? null; };
          })();
          // a hidden <input type=file> is about to open WebKit's panel: tell the frame what it accepts first
          document.addEventListener("click", (e) => { const i = e.target;
            if (i instanceof HTMLInputElement && i.type === "file") post("fileinput", i.accept || ""); }, true);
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

    // MARK: toasts

    func receiveToasts(_ json: String) {
        guard let list = try? JSONDecoder().decode([ToastMirror].self, from: Data(json.utf8)) else { return }
        // VoiceOver reads a new banner, as it read the page's aria-live box
        for t in list where !toasts.contains(where: { $0.id == t.id }) {
            print("toast: \(t.text) \(t.actions.map(\.label))"); fflush(stdout) // spike log
            AccessibilityNotification.Announcement(t.text).post()
        }
        toasts = list
    }

    func holdToast(_ id: String, _ hold: Bool) {
        webView?.callAsyncJavaScript("window.__shellToast?.(r, h)", arguments: ["r": id, "h": hold], in: nil, in: .page) { _ in }
    }

    // MARK: dialogs

    func receiveDialog(_ json: String) {
        if json == "null" { if dialog != nil { print("dialog: none") }; dialog = nil; return }
        let d: DialogMirror
        do { d = try JSONDecoder().decode(DialogMirror.self, from: Data(json.utf8)) }
        catch { print("dialog: undecodable \(error) \(json.prefix(300))"); fflush(stdout); return }
        if d.id != dialog?.id { print("dialog: \(d.id) \(d.title) body=\(d.body.map(\.t)) foot=\(d.foot.compactMap { $0.label ?? ($0.t == "spacer" ? "|" : nil) })"); fflush(stdout) } // spike log
        dialog = d
    }

    /// The sheet was dismissed natively (Esc, or a cancel that got there first): close the page's dialog too.
    func cancelDialog() {
        guard let id = dialog?.id else { return }
        print("dialog: dismissed \(id)"); fflush(stdout) // spike log
        dialog = nil
        run("document.getElementById(\(jsString(id)))?.close(); void 0") // only this one: the one under it stays
    }

    /// Spike-only test hook (`SPIKE_EVAL=1`): runs a JS function body sent as a distributed notification, so a test
    /// can open a dialog without driving the page's menus (a background app's NSMenu closes at once).
    func debugEval(_ js: String) {
        webView?.callAsyncJavaScript(js, arguments: [:], in: nil, in: .page) { r in
            switch r {
            case .success(let v): print("eval: \(String(describing: v).prefix(400))")
            case .failure(let e): print("eval error: \(e.localizedDescription)")
            }
            fflush(stdout)
        }
    }

    // MARK: the page's pickers

    /// The window to hang a panel on: the window itself, or the sheet showing on it (the save sheet's 바꾸기…), so the
    /// panel slides down from what the user is looking at instead of floating free.
    func present(_ panel: NSOpenPanel, _ done: @escaping @MainActor (Bool) -> Void) {
        var host = webView?.window
        while let s = host?.attachedSheet { host = s }
        guard let host else { return done(panel.runModal() == .OK) }
        panel.beginSheetModal(for: host) { r in MainActor.assumeIsolated { done(r == .OK) } }
    }

    /// An `accept` list (".csv,text/csv,image/*") as content types for the panel.
    static func contentTypes(accept: String) -> [UTType] {
        var out: [UTType] = []
        for raw in accept.split(separator: ",") {
            let a = raw.trimmingCharacters(in: .whitespaces).lowercased()
            let t: UTType? = a.hasPrefix(".") ? UTType(filenameExtension: String(a.dropFirst()))
                : a.hasSuffix("/*") ? (a.hasPrefix("image") ? .image : a.hasPrefix("text") ? .text : a.hasPrefix("audio") ? .audio : a.hasPrefix("video") ? .movie : nil)
                : UTType(mimeType: a)
            if let t, !out.contains(t) { out.append(t) }
        }
        return out
    }

    /// `desktop.dialog.open` from the page: a system open panel, as a sheet. The dev server serves files from the
    /// spike's temp home ("~"), so a folder must be inside it; a picked file from elsewhere is copied into ~/Documents.
    func pick(_ o: [String: Any], done: @escaping @MainActor ([String]?) -> Void) {
        let kind = o["kind"] as? String ?? "pdf"
        let panel = NSOpenPanel()
        panel.canChooseDirectories = kind == "folder"
        panel.canChooseFiles = kind != "folder"
        panel.canCreateDirectories = kind == "folder"
        panel.allowsMultipleSelection = (o["multiple"] as? Bool) ?? false
        if kind == "pdf" { panel.allowedContentTypes = [.pdf] } else if kind == "image" { panel.allowedContentTypes = [.image] }
        if let t = o["title"] as? String { panel.message = t }
        if let ok = o["ok"] as? String { panel.prompt = ok }
        let home = server.home.standardizedFileURL.path
        if let start = o["start"] as? String { panel.directoryURL = URL(fileURLWithPath: start.replacingOccurrences(of: "~", with: home, options: .anchored)) }
        print("pick: \(kind) \(o["title"] as? String ?? "") [\(panel.prompt ?? "")]"); fflush(stdout) // spike log
        present(panel) { ok in done(ok ? self.picked(panel.urls, kind: kind, home: home) : nil) }
    }

    private func picked(_ urls: [URL], kind: String, home: String) -> [String]? {
        var out: [String] = []
        for url in urls {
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
            DispatchQueue.main.async { Shell.shared.pick(o) { replyHandler($0 ?? NSNull(), nil) } }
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
            // the page's footer as it lays it out: what comes before its spacer sits on the left (a drawing's undo,
            // 봉인 도구), the rest on the right; without a spacer everything goes right
            HStack {
                if !d.foot.contains(where: { $0.t == "spacer" }) { Spacer() }
                ForEach(Array(d.foot.enumerated()), id: \.offset) { _, b in
                    switch b.t {
                    case "spacer": Spacer()
                    case "button":
                        if b.primary == true {
                            Button(b.label ?? "") { shell.act(b.ref, "click") }
                                .keyboardShortcut(.defaultAction)
                                .disabled(b.disabled == true)
                        } else {
                            Button(b.label ?? "") { shell.act(b.ref, "click") }
                                .keyboardShortcut(b.cancel == true ? .cancelAction : nil)
                                .disabled(b.disabled == true)
                        }
                    default: NodeView(shell: shell, node: b).font(.callout).foregroundStyle(.secondary)
                    }
                }
            }
            .controlSize(.large)
            .padding(.horizontal, 20).padding(.bottom, 16).padding(.top, 4)
        }
        .frame(width: d.id == "dlg-pages" ? 760 : d.id == "dlg-many" ? 640 : 520)
        // a Form reports no height of its own, so size the sheet by how much there is in it
        .frame(minHeight: 220, idealHeight: Self.height(d), maxHeight: 760)
    }

    static func height(_ d: DialogMirror) -> CGFloat {
        func rows(_ ns: [PanelNode]) -> CGFloat {
            ns.reduce(0) { sum, n in
                switch n.t {
                case "pre": sum + 320
                case "pad": sum + 24 + 440 / max(0.5, (n.num ?? 440) / max(1, n.max ?? 180))
                case "pages": sum + 16 + CGFloat(((n.items?.count ?? 0) + 4) / 5) * 232
                case "buttons" where n.key == "inline": sum + 40
                case "table": sum + 16 + CGFloat(n.items?.count ?? 0) * 30
                case "links": sum + 30
                case "list": sum + CGFloat(n.items?.count ?? 0) * 50
                case "sel": sum + 60
                case "chips": sum + 12 + CGFloat(((n.items?.count ?? 0) + 4) / 5) * 26
                case "image": sum + min(n.max ?? 120, 220) + 24
                case "group": sum + 34 + (n.on == true ? rows(n.items ?? []) : 0)
                case "text": sum + 28 + CGFloat((n.text ?? "").count / 36) * 17 + CGFloat(n.items?.count ?? 0) * 20
                case "toggle", "radio": sum + (n.hint?.isEmpty == false ? 40 + CGFloat((n.hint ?? "").count / 40) * 16 : 40)
                case "row" where (n.items ?? []).allSatisfy({ ["button", "seg", "swatches", "chips"].contains($0.t) }): sum + 42
                case "row": sum + 6 + max(30, rows(n.items ?? []))
                default: sum + 42
                }
            }
        }
        return min(760, 160 + rows(d.body))
    }

    private var submit: () -> Void {
        { if let b = d.foot.first(where: { $0.primary == true }), b.disabled != true { shell.act(b.ref, "click") } }
    }
}

// MARK: - Toasts

/// The page's toasts as Liquid Glass banners, stacked over the document's bottom edge.
struct ToastStack: View {
    let shell: Shell
    @Namespace private var ns

    var body: some View {
        GlassEffectContainer(spacing: 8) {
            VStack(spacing: 8) {
                ForEach(shell.toasts) { t in
                    ToastBanner(shell: shell, toast: t)
                        .glassEffectID(t.id, in: ns)
                        .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            // each banner hugs its text; a long one wraps at this width
            .frame(maxWidth: 600)
        }
        .animation(.smooth(duration: 0.25), value: shell.toasts)
    }
}

private struct ToastBanner: View {
    let shell: Shell
    let toast: ToastMirror

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(toast.err ? AnyShapeStyle(.white) : AnyShapeStyle(tint))
                .symbolRenderingMode(.hierarchical)
            Text(toast.text)
                .font(.callout)
                .foregroundStyle(toast.err ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
                .lineLimit(3)
                .fixedSize(horizontal: false, vertical: true)
            if !toast.actions.isEmpty {
                HStack(spacing: 6) {
                    ForEach(toast.actions, id: \.ref) { a in
                        Button { shell.act(a.ref, "click") } label: {
                            Label(a.label, systemImage: Self.actionSymbol(a.label)).labelStyle(.titleAndIcon)
                        }
                        .buttonStyle(.glass)
                        .controlSize(.small)
                    }
                }
                .padding(.leading, 4)
            }
        }
        .padding(.leading, 14).padding(.trailing, toast.actions.isEmpty ? 16 : 8).padding(.vertical, 8)
        .frame(minHeight: 40)
        .glassEffect(toast.err ? .regular.tint(.red.opacity(0.75)).interactive() : .regular.interactive(), in: .capsule)
        .onHover { shell.holdToast(toast.id, $0) }
        .accessibilityElement(children: .contain)
    }

    private var symbol: String {
        if toast.err { return "exclamationmark.triangle.fill" }
        let done = ["저장했습니다", "Saved", "Sealed and saved", "만들었습니다", "추가했습니다", "added", "done"]
        return done.contains(where: toast.text.localizedCaseInsensitiveContains) ? "checkmark.circle.fill" : "info.circle.fill"
    }
    private var tint: Color { symbol == "checkmark.circle.fill" ? .green : .accentColor }

    static func actionSymbol(_ label: String) -> String {
        if label.contains("Finder") || label.contains("Show in") { return "folder" }
        if label == "열기" || label == "Open" { return "doc" }
        if label.contains("되돌리기") || label == "Undo" { return "arrow.uturn.backward" }
        return "arrow.right"
    }
}
