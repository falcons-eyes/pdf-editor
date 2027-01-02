import SwiftUI
import UIKit
import UniformTypeIdentifiers
import WebKit

/// A page menu (`openMenu`), read when it opens: the page's own menu stays in the DOM, invisible, and a real UIMenu
/// is shown in its place. Picking an item clicks the hidden one, so the page runs exactly what it would have.
struct MenuMirror: Codable, Identifiable {
    var id: String { ref }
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
    /// Dialogs mirrored natively: the shared web/native-frame/overlays.js hides them and posts what they hold. The page's own file browser
    /// (`#dlg-files`) never opens: `desktop.dialog.open` is the core's document picker (apple-desktop.js → Files.pick).
    static let mirroredDialogs = ["dlg-save", "dlg-move", "dlg-text", "dlg-form", "dlg-many", "dlg-verify", "dlg-sealer",
                                  "dlg-hidden", "dlg-about", "dlg-licenses", "dlg-draw", "dlg-pages",
                                  "dlg-find", "dlg-kit"] // iOS: also the two the page builds in script (찾아서 가리기, 제출용 사본)

    // MARK: menus

    func receiveMenu(_ json: String) {
        guard let m = try? JSONDecoder().decode(MenuMirror.self, from: Data(json.utf8)) else { log("menu: undecodable \(json.prefix(200))"); return }
        log("menu: \(m.items.compactMap(\.label)) at \(Int(m.x)),\(Int(m.y))")
        // after this message returns: the menu runs its own presentation
        DispatchQueue.main.async {
            if !self.menus.present(m) { self.menuSheet = m } // fallback: a confirmation dialog
        }
    }

    func menuAction(_ menuRef: String, _ itemRef: String?) {
        log("menu: \(itemRef == nil ? "dismissed" : "picked \(itemRef!)")")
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
            ("예제", "doc.text.magnifyingglass"), ("Example", "doc.text.magnifyingglass"), ("설정", "gearshape"), ("Settings", "gearshape"),
            ("백업", "externaldrive"), ("Backup", "externaldrive"), ("내보내기", "square.and.arrow.up"), ("공유", "square.and.arrow.up"),
        ]
        return map.first(where: { label.contains($0.0) })?.1
    }

    // MARK: toasts

    func receiveToasts(_ json: String) {
        guard let list = try? JSONDecoder().decode([ToastMirror].self, from: Data(json.utf8)) else { return }
        // VoiceOver reads a new banner, as it read the page's aria-live box
        for t in list where !toasts.contains(where: { $0.id == t.id }) {
            log("toast: \(t.text) \(t.actions.map(\.label))")
            AccessibilityNotification.Announcement(t.text).post()
            if t.err { UINotificationFeedbackGenerator().notificationOccurred(.error) }
            else if t.progress == nil, t.text.contains("저장했") || t.text.hasPrefix("Saved") || t.text.hasPrefix("Sealed") { UINotificationFeedbackGenerator().notificationOccurred(.success) }
        }
        toasts = list
    }

    /// The page's timer for a toast, held or let go on.
    func holdToast(_ id: String, _ hold: Bool) {
        webView?.callAsyncJavaScript("window.__shellToast?.(r, h)", arguments: ["r": id, "h": hold], in: nil, in: .page) { _ in }
    }

    // MARK: dialogs

    func receiveDialog(_ json: String) {
        if json == "null" { if dialog != nil { log("dialog: none") }; dialog = nil; return }
        let d: DialogMirror
        do { d = try JSONDecoder().decode(DialogMirror.self, from: Data(json.utf8)) }
        catch { log("dialog: undecodable \(error) \(json.prefix(300))"); return }
        if d.id != dialog?.id { log("dialog: \(d.id) \(d.title) body=\(d.body.map(\.t)) foot=\(d.foot.compactMap { $0.label ?? ($0.t == "spacer" ? "|" : nil) })") }
        dialog = d
    }

    /// The sheet was dismissed natively (swiped down, or a cancel that got there first): close the page's dialog too.
    func cancelDialog() {
        guard let id = dialog?.id else { return }
        log("dialog: dismissed \(id)")
        dialog = nil
        run("document.getElementById(\(jsString(id)))?.close(); void 0") // only this one: the one under it stays
    }
}

// MARK: - Page menus as UIMenu

/// The page's menus (`openMenu`) as real UIMenus, popped at the spot the page would have put its own.
/// A 1-point button sits at that spot with the menu as its primary action, and `performPrimaryAction()` (public,
/// iOS 17.4+) opens it as if it had been tapped: the same vertical context menu, no touch needed. If it can't be
/// placed, the menu falls back to a confirmation dialog.
@MainActor final class MenuPresenter: NSObject {
    /// a UIButton tells its own context menu interaction's delegate calls to itself; this one passes the close on
    private final class Anchor: UIButton {
        var onEnd: (() -> Void)?
        override func contextMenuInteraction(_ i: UIContextMenuInteraction, willEndFor configuration: UIContextMenuConfiguration,
                                             animator: (any UIContextMenuInteractionAnimating)?) {
            super.contextMenuInteraction(i, willEndFor: configuration, animator: animator)
            onEnd?()
        }
    }

    private let anchor = Anchor(frame: CGRect(x: 0, y: 0, width: 1, height: 1))
    private weak var webView: UIView?
    private var mirror: MenuMirror?
    private var picked = false
    var fromToolbar = false
    /// a spot in window coordinates to pop the next menu at, instead of where the page put its own (the rail's ⋯)
    var at: CGPoint?

    func attach(to v: UIView) {
        anchor.backgroundColor = .clear
        anchor.isAccessibilityElement = false
        anchor.showsMenuAsPrimaryAction = true
        anchor.onEnd = { [weak self] in self?.ended() }
        webView = v
        v.addSubview(anchor)
    }

    func present(_ m: MenuMirror) -> Bool {
        guard let page = webView, let window = page.window else { return false }
        mirror = m; picked = false
        // where the page put its own menu, or a native spot (toolbar ⋯, the rail's ⋯), which may lie outside the web
        // view: the anchor sits in the root view (a button right in the window shows no menu)
        guard let host = window.rootViewController?.view else { return false }
        var p = page.convert(CGPoint(x: m.x, y: m.y), to: host)
        if fromToolbar { p = page.convert(CGPoint(x: page.bounds.width - 28, y: Shell.shared.topInset - 8), to: host); fromToolbar = false }
        if let a = at { p = host.convert(a, from: nil); at = nil }
        if anchor.superview !== host { host.addSubview(anchor) }
        anchor.frame = CGRect(x: min(max(p.x, 8), host.bounds.width - 8), y: min(max(p.y, 8), host.bounds.height - 8), width: 1, height: 1)
        host.bringSubviewToFront(anchor)
        anchor.menu = build(m)
        anchor.performPrimaryAction()
        return true
    }

    #if DEBUG
    /// Test hook (DebugHooks `menu <label>`): a UIMenu row can't be pressed through accessibility, so run what the
    /// row's action runs and close the menu, as a pick does.
    func pickForTest(_ label: String) {
        guard let m = mirror, let n = m.items.first(where: { $0.label == label }) else {
            anchor.contextMenuInteraction?.dismissMenu(); Shell.shared.log("menu: closed (no \(label))"); return
        }
        picked = true
        anchor.contextMenuInteraction?.dismissMenu()
        Shell.shared.menuAction(m.ref, n.ref)
    }
    #endif

    private func build(_ m: MenuMirror) -> UIMenu {
        var sections: [UIMenu] = []
        var cur: [UIMenuElement] = [], title = ""
        func flush() { if !cur.isEmpty { sections.append(UIMenu(title: title, options: .displayInline, children: cur)) }; cur = []; title = "" }
        for n in m.items {
            switch n.t {
            case "sep": flush()
            case "head": flush(); title = n.title ?? ""
            default:
                let a = UIAction(title: n.label ?? "", image: Shell.menuSymbol(n.label ?? "").flatMap { UIImage(systemName: $0) }) { [weak self] _ in
                    self?.picked = true
                    Shell.shared.menuAction(m.ref, n.ref)
                }
                if n.disabled == true { a.attributes.insert(.disabled) }
                if n.danger == true { a.attributes.insert(.destructive) }
                if n.on == true { a.state = .on }
                cur.append(a)
            }
        }
        flush()
        return UIMenu(title: "", options: .displayInline, children: sections.count == 1 ? sections[0].children : sections)
    }

    /// The button can report one close twice: the first one takes the menu, so the page gets one Escape.
    private func ended() {
        guard let m = mirror else { return }
        mirror = nil
        // closed without a pick: the page's menu gets its Escape. (The pick's handler can come after this call, so
        // wait; a menu opened meanwhile has replaced this one.)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) {
            if !self.picked, self.mirror == nil { Shell.shared.menuAction(m.ref, nil) }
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
    private var buttons: [PanelNode] { d.foot.filter { $0.t == "button" } }
    private var primary: PanelNode? { buttons.first { $0.primary == true } }
    private var cancel: PanelNode? { buttons.first { $0.cancel == true && $0.primary != true } }
    private var others: [PanelNode] { d.foot.filter { $0.t != "spacer" && $0.ref != primary?.ref && $0.ref != cancel?.ref } }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    ForEach(Array(d.body.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
                }
                // the page's footer, but for its cancel and default buttons (those go to the bar): a drawing's undo,
                // 봉인 도구, a note like "3개 만들기"
                if !others.isEmpty {
                    Section {
                        ForEach(Array(others.enumerated()), id: \.offset) { _, b in
                            if b.t == "button" {
                                Button(b.label ?? "", role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") }
                                    .disabled(b.disabled == true)
                            } else {
                                NodeView(shell: shell, node: b).font(.callout).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
            .environment(\.dialogSubmit, submit)
            .navigationTitle(d.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    if let c = cancel {
                        Button(c.label ?? "", role: .cancel) { shell.act(c.ref, "click") }
                    } else {
                        Button(role: .close) { shell.cancelDialog() }
                    }
                }
                if let p = primary {
                    ToolbarItem(placement: .confirmationAction) {
                        Button(p.label ?? "") { shell.act(p.ref, "click") }
                            .buttonStyle(.glassProminent)
                            .disabled(p.disabled == true)
                    }
                }
            }
        }
        .presentationDetents(Self.height(d) < 460 ? [.medium, .large] : [.large])
        .presentationDragIndicator(.visible)
        // a signature drawn or a form filled in isn't lost to a swipe down: 취소 is the way out then
        .interactiveDismissDisabled(unsaved)
    }

    private var unsaved: Bool {
        switch d.id {
        case "dlg-draw": primary != nil && primary?.disabled != true // off while the pad is empty
        case "dlg-many", "dlg-form", "dlg-sealer": true
        default: false
        }
    }

    static func height(_ d: DialogMirror) -> CGFloat {
        func rows(_ ns: [PanelNode]) -> CGFloat {
            ns.reduce(0) { sum, n in
                switch n.t {
                case "pre": sum + 320
                case "pad": sum + 260
                case "pages": sum + 500
                case "table": sum + 16 + CGFloat(n.items?.count ?? 0) * 44
                case "list": sum + CGFloat(n.items?.count ?? 0) * 60
                case "image": sum + min(n.max ?? 120, 220) + 24
                case "group": sum + 44 + (n.on == true ? rows(n.items ?? []) : 0)
                case "text": sum + 30 + CGFloat((n.text ?? "").count / 30) * 20
                case "toggle", "radio": sum + (n.hint?.isEmpty == false ? 64 : 48)
                default: sum + 48
                }
            }
        }
        return 120 + rows(d.body)
    }

    private var submit: DialogSubmit {
        DialogSubmit(dialog: d.id) { if let b = primary, b.disabled != true { shell.act(b.ref, "click") } }
    }
}

// MARK: - Toasts

/// The page's toasts as Liquid Glass banners. They hang from the top, under the navigation bar: on a phone the
/// bottom belongs to the mode bar and the panel sheet. They live in a window of their own above everything, so a
/// toast raised while a sheet is up still shows.
struct ToastStack: View {
    let shell: Shell
    @Namespace private var ns

    var body: some View {
        GlassEffectContainer(spacing: 8) {
            VStack(spacing: 8) {
                // sign here mode covers the page's toasts (they sit under its screen), so the mirror leaves them too:
                // a customer must not reach an editor toast's buttons
                ForEach(shell.state.kiosk ? [] : shell.toasts) { t in
                    ToastBanner(shell: shell, toast: t)
                        .glassEffectID(t.id, in: ns)
                        .transition(Motion.from(.top))
                }
            }
            .frame(maxWidth: 520)
        }
        .animation(Motion.quick, value: shell.toasts.map(\.id))
    }
}

private struct ToastBanner: View {
    let shell: Shell
    let toast: ToastMirror
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        // large text: the buttons go under the words
        let row = size.isAccessibilitySize && !toast.actions.isEmpty
        let lay = row ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: 10))
        lay {
            Image(systemName: symbol)
                .font(.body.weight(.semibold))
                .foregroundStyle(toast.err ? AnyShapeStyle(.red) : AnyShapeStyle(tint))
                .symbolRenderingMode(.hierarchical)
            VStack(alignment: .leading, spacing: 6) {
                Text(toast.text)
                    .font(.subheadline)
                    .lineLimit(size.isAccessibilitySize ? nil : 4)
                    .fixedSize(horizontal: false, vertical: true)
                if let p = toast.progress { ProgressView(value: min(1, max(0, p))).frame(minWidth: 140) }
            }
            if !toast.actions.isEmpty {
                if !row { Spacer(minLength: 0) }
                ForEach(toast.actions, id: \.ref) { a in
                    Button { shell.act(a.ref, "click") } label: {
                        if a.label == "공유" || a.label == "Share" { Label(a.label, systemImage: "square.and.arrow.up") } else { Text(a.label) }
                    }
                        .buttonStyle(.bordered)
                        .buttonBorderShape(.capsule)
                }
            }
        }
        .padding(.leading, 16).padding(.trailing, toast.actions.isEmpty ? 18 : 8).padding(.vertical, 10)
        .frame(minHeight: 48)
        .glassEffect(toast.err ? .regular.tint(.red.opacity(0.12)).interactive() : .regular.interactive(), in: .rect(cornerRadius: 24))
        .accessibilityElement(children: .contain)
        // the page's timer takes a toast away: not while a pointer is on it, nor while VoiceOver or Switch Control is on
        // its way to the button (the page's own close, or the next toast, still does)
        .onHover { shell.holdToast(toast.id, $0) }
        .onAppear { if !toast.actions.isEmpty, UIAccessibility.isVoiceOverRunning || UIAccessibility.isSwitchControlRunning { shell.holdToast(toast.id, true) } }
        .accessibilityAction(.escape) { shell.holdToast(toast.id, false) }
    }

    private var symbol: String {
        if toast.err { return "exclamationmark.triangle.fill" }
        let done = ["했습니다", "했어요", "만들었어요", "줄였어요", "Saved", "Sealed and saved", "만들었습니다", "추가했습니다", "added", "done", "Made"]
        return !toast.text.contains("못") && done.contains(where: toast.text.localizedCaseInsensitiveContains) ? "checkmark.circle.fill" : "info.circle.fill"
    }
    private var tint: Color { symbol == "checkmark.circle.fill" ? .green : .accentColor }
}

/// A window above the app's own that only takes touches on what it draws (the toast banners). SwiftUI's hosting view
/// answers every hit test itself, buttons included, so "is it the root view?" can't tell a banner from empty space:
/// the stack reports where it is (`hitRect`, window coordinates) and only touches inside it stay here.
final class PassThroughWindow: UIWindow {
    static var hitRect: CGRect = .zero
    /// the scene's toast window (IOSApp.swift's installer keeps one per scene)
    static var toastWindow: PassThroughWindow?
    // a tap on a banner would otherwise make this the key window: the keyboard and anything presented belong below
    override var canBecomeKey: Bool { false }
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
        Self.hitRect.contains(point) ? super.hitTest(point, with: event) : nil
    }
}
