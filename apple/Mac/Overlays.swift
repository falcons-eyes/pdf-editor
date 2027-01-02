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
    /// 0 to 1, on a toast for work under way
    var progress: Double?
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
    /// Dialogs mirrored natively: overlays.js's default list plus the default PDF app guide (its numbered steps are
    /// read by the Mac's kit script). Drawing a signature and the page sorter have native views of their own
    /// (`SignaturePad`, `PageGrid`). Every dialog the page can open over the 보관함 must be here: the native home covers
    /// the page's own. The page's file browser (`#dlg-files`) never opens: the page runs as the desktop app, so
    /// `browse()` asks `desktop.dialog.open`, which is the system's open panel.
    static let mirroredDialogs = ["dlg-save", "dlg-move", "dlg-text", "dlg-form", "dlg-many", "dlg-verify", "dlg-sealer",
                                  "dlg-hidden", "dlg-about", "dlg-licenses", "dlg-draw", "dlg-pages", "dlg-find", "dlg-kit",
                                  "dlg-default-app"]

    // MARK: menus

    func receiveMenu(_ json: String) {
        guard let m = try? JSONDecoder().decode(MenuMirror.self, from: Data(json.utf8)) else { print("menu: undecodable \(json.prefix(200))"); return }
        print("menu: \(m.items.compactMap(\.label)) at \(Int(m.x)),\(Int(m.y))"); fflush(stdout)
        // pop after this message returns: NSMenu tracking runs its own loop
        DispatchQueue.main.async { self.popMenu(m) }
    }

    private func popMenu(_ m: MenuMirror) {
        guard let wv = webView else { return }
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
        if menuAtMouse, let win = wv.window, let content = win.contentView {
            // from the native sidebar: where the right click was
            menuAtMouse = false
            picked = menu.popUp(positioning: nil, at: content.convert(win.mouseLocationOutsideOfEventStream, from: nil), in: content)
        } else if menuFromToolbar, let content = wv.window?.contentView {
            // 완료 in the toolbar: right-aligned under the button, at the window's right edge
            menuFromToolbar = false
            let x = content.bounds.width - menu.size.width - 10, below = topInset + 2
            picked = menu.popUp(positioning: nil, at: NSPoint(x: x, y: content.isFlipped ? below : content.bounds.height - below), in: content)
        } else {
            let p = NSPoint(x: m.x, y: wv.isFlipped ? m.y : wv.bounds.height - m.y)
            picked = menu.popUp(positioning: nil, at: p, in: wv)
        }
        if !picked { menuAction(m.ref, nil) }
    }

    func menuAction(_ menuRef: String, _ itemRef: String?) {
        webView?.callAsyncJavaScript("window.__shellMenu?.(m, i)", arguments: ["m": menuRef, "i": itemRef ?? NSNull()], in: nil, in: .page) { _ in }
    }

    static func menuSymbol(_ label: String) -> String? {
        let map: [(String, String)] = [
            ("스캔", "doc.viewfinder"), ("Scan", "doc.viewfinder"), ("파일로 저장", "square.and.arrow.down"), ("Save as file", "square.and.arrow.down"), ("서식으로 저장", "doc.badge.gearshape"),
            ("여러 개", "square.stack"), ("Make many", "square.stack"), ("보내기 전", "checkmark.shield"),
            ("조정", "slider.horizontal.3"), ("Adjust", "slider.horizontal.3"), ("복제", "plus.square.on.square"), ("Duplicate", "plus.square.on.square"),
            ("가운데", "scope"), ("Center", "scope"), ("모든 쪽", "square.stack.3d.up"), ("옮기기", "arrow.right.doc.on.clipboard"),
            ("간인", "seal"), ("지우기", "trash"), ("삭제", "trash"), ("빼기", "minus.circle"), ("Remove", "minus.circle"), ("Delete", "trash"),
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
            print("toast: \(t.text) \(t.actions.map(\.label))"); fflush(stdout)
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
        // 완료 opened a dialog, not a menu: the next page menu drops from where the page puts it
        menuFromToolbar = false
        let d: DialogMirror
        do { d = try JSONDecoder().decode(DialogMirror.self, from: Data(json.utf8)) }
        catch { print("dialog: undecodable \(error) \(json.prefix(300))"); fflush(stdout); return }
        if d.id != dialog?.id { print("dialog: \(d.id) \(d.title) body=\(d.body.map(\.t)) foot=\(d.foot.compactMap { $0.label ?? ($0.t == "spacer" ? "|" : nil) })"); fflush(stdout) }
        dialog = d
    }

    /// The sheet was dismissed natively (Esc, or a cancel that got there first): close the page's dialog too.
    func cancelDialog() {
        guard let id = dialog?.id else { return }
        print("dialog: dismissed \(id)"); fflush(stdout)
        dialog = nil
        run("document.getElementById(\(jsString(id)))?.close(); void 0") // only this one: the one under it stays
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
}

@MainActor final class MenuPick: NSObject {
    static let shared = MenuPick()
    var mirror: MenuMirror?
    @objc func pick(_ sender: NSMenuItem) {
        guard let m = mirror, m.items.indices.contains(sender.tag) else { return }
        Shell.shared.menuAction(m.ref, m.items[sender.tag].ref)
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
                    Text(d.title).font(.title3.weight(.semibold)).foregroundStyle(.primary).accessibilityAddTraits(.isHeader)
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
                                // Return never starts something that can't be taken back
                                .keyboardShortcut(b.danger == true ? nil : .defaultAction)
                                .disabled(b.disabled == true)
                        } else {
                            Button(b.label ?? "", role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") }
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
                case "steps": sum + 8 + (n.items ?? []).reduce(0) { $0 + 12 + CGFloat(((($1.text ?? "").count) + 44) / 45) * 18 + CGFloat($1.items?.count ?? 0) * 36 }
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

    private var submit: DialogSubmit {
        DialogSubmit(dialog: d.id) { if let b = d.foot.first(where: { $0.primary == true }), b.disabled != true { shell.act(b.ref, "click") } }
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
                ForEach(shell.state.kiosk ? [] : shell.toasts) { t in
                    ToastBanner(shell: shell, toast: t)
                        .glassEffectID(t.id, in: ns)
                        .transition(Motion.from(.bottom))
                }
            }
            // each banner hugs its text; a long one wraps at this width
            .frame(maxWidth: 600)
        }
        .animation(Motion.quick, value: shell.toasts.map(\.id))
    }
}

private struct ToastBanner: View {
    let shell: Shell
    let toast: ToastMirror

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol)
                .font(.system(size: 15, weight: .semibold))
                .foregroundStyle(toast.err ? AnyShapeStyle(.red) : AnyShapeStyle(tint))
                .symbolRenderingMode(.hierarchical)
            VStack(alignment: .leading, spacing: 6) {
                Text(toast.text)
                    .font(.callout)
                    .lineLimit(3)
                    .fixedSize(horizontal: false, vertical: true)
                if let p = toast.progress { ProgressView(value: min(1, max(0, p))).frame(minWidth: 140) }
            }
            if !toast.actions.isEmpty {
                HStack(spacing: 6) {
                    ForEach(toast.actions, id: \.ref) { a in
                        Button { shell.act(a.ref, "click") } label: {
                            Label(a.label, systemImage: Self.actionSymbol(a.label)).labelStyle(.titleAndIcon)
                        }
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.capsule)
                    }
                }
                .padding(.leading, 4)
            }
        }
        .padding(.leading, 14).padding(.trailing, toast.actions.isEmpty ? 16 : 8).padding(.vertical, 8)
        .frame(minHeight: 40)
        .glassEffect(toast.err ? .regular.tint(.red.opacity(0.12)).interactive() : .regular.interactive(), in: .capsule)
        .onHover { shell.holdToast(toast.id, $0) }
        .accessibilityElement(children: .contain)
    }

    private var symbol: String {
        if toast.err { return "exclamationmark.triangle.fill" }
        let done = ["했습니다", "했어요", "만들었어요", "줄였어요", "Saved", "Sealed and saved", "만들었습니다", "추가했습니다", "added", "done", "Made"]
        return !toast.text.contains("못") && done.contains(where: toast.text.localizedCaseInsensitiveContains) ? "checkmark.circle.fill" : "info.circle.fill"
    }
    private var tint: Color { symbol == "checkmark.circle.fill" ? .green : .accentColor }

    static func actionSymbol(_ label: String) -> String {
        if label.contains("Finder") || label.contains("Show in") { return "folder" }
        if label == "열기" || label == "Open" { return "doc" }
        if label.contains("되돌리기") || label == "Undo" { return "arrow.uturn.backward" }
        return "arrow.right"
    }
}
