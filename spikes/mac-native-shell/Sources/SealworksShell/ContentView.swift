import SwiftUI

struct ContentView: View {
    @Bindable var shell: Shell

    var body: some View {
        GeometryReader { geo in
            // The document engine: runs edge to edge, under the toolbar, so scrolled pages pass beneath the glass.
            // (not under the inspector, though: the macOS 26 inspector is glass too, and the document must stay clear of it)
            PageView(shell: shell)
                .ignoresSafeArea(.container, edges: [.top, .leading])
                // AppKit's scroll-edge effect only follows NSScrollView, not a web view, so the title would sit on raw
                // page text. A material that fades out under the toolbar stands in for it: it blurs what passes
                // beneath instead of painting the window colour over it (which looked heavy on white paper in dark mode).
                .overlay(alignment: .top) {
                    Rectangle().fill(.regularMaterial)
                        .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.55),
                                                     .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
                        .frame(height: geo.safeAreaInsets.top + 20)
                        .ignoresSafeArea()
                        .allowsHitTesting(false)
                }
                .overlay(alignment: .bottom) {
                    if shell.inEditor {
                        FloatingControls(shell: shell)
                            .padding(.bottom, 16)
                            .transition(.move(edge: .bottom).combined(with: .opacity))
                    }
                }
                // the page's toasts, natively: above the floating controls in the editor, never on top of them
                .overlay(alignment: .bottom) {
                    ToastStack(shell: shell)
                        .padding(.horizontal, 20)
                        .padding(.bottom, shell.inEditor ? 70 : 16)
                }
                .overlay {
                    if let err = shell.error {
                        Text(err).padding().glassEffect(.regular.tint(.red.opacity(0.3)), in: .rect(cornerRadius: 14)).padding()
                    }
                }
                .animation(.smooth, value: shell.inEditor)
            .onChange(of: geo.safeAreaInsets.top, initial: true) { _, top in shell.setTopInset(top) }
        }
        // the page's status line, natively: a strip along the bottom of the document column (not under the inspector)
        .safeAreaInset(edge: .bottom, spacing: 0) { StatusBar(shell: shell) }
        // the page leaves its rail clear; the window's sidebar material shows through it
        .background(VisualEffect().ignoresSafeArea())
        // the editor's side panel, drawn natively from the page's own panel (Panel.swift)
        .inspector(isPresented: Binding(get: { shell.inEditor && shell.inspectorShown }, set: { if shell.inEditor { shell.inspectorShown = $0 } })) {
            InspectorView(shell: shell)
                .inspectorColumnWidth(min: 260, ideal: 300, max: 420)
        }
        // the page's mirrored dialogs (Overlays.swift) as window sheets
        .sheet(item: Binding(get: { shell.dialog }, set: { if $0 == nil { shell.cancelDialog() } })) { d in
            DialogSheet(shell: shell, first: d)
        }
        .navigationTitle(shell.state.title)
        .navigationSubtitle(shell.state.subtitle)
        .toolbar { toolbar }
        // no bar behind the toolbar: only the glass controls float over the document
        .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItemGroup(placement: .navigation) {
            if shell.inEditor {
                Button(shell.state.homeLabel, systemImage: "chevron.backward") { shell.goHome() }
                    .help(shell.state.homeLabel)
            }
            Button(shell.state.openLabel, systemImage: "folder") { shell.openPanel() }
                .help(shell.state.openLabel)
        }

        if shell.inEditor {
            ToolbarItem(placement: .principal) {
                Picker("모드", selection: Binding(get: { shell.state.mode }, set: { shell.setMode($0) })) {
                    ForEach(shell.state.modes) { m in
                        Label(m.label, systemImage: Self.icon(m.id)).tag(m.id)
                    }
                }
                .pickerStyle(.segmented)
                .labelStyle(.titleAndIcon)
                .fixedSize()
            }

            ToolbarItem(placement: .primaryAction) {
                Button("속성", systemImage: "sidebar.trailing") { shell.inspectorShown.toggle() }
                    .help("속성 패널 보기/가리기")
            }
            ToolbarItem(placement: .primaryAction) {
                // SwiftUI's Menu in a toolbar ignores .glassProminent, so 완료 is a prominent glass Button that pops a
                // real NSMenu built from the page's items.
                Button { shell.showDoneMenu() } label: {
                    Text(shell.state.doneLabel).fontWeight(.semibold).padding(.horizontal, 6)
                }
                .buttonStyle(.glassProminent)
                .disabled(shell.state.doneDisabled)
                .keyboardShortcut("s")
            }
        } else {
            ToolbarItem(placement: .primaryAction) {
                Button("예제 문서", systemImage: "doc.text.magnifyingglass") { shell.openExample() }
            }
        }
    }

    static func icon(_ mode: String) -> String {
        switch mode {
        case "sign": "signature"
        case "cover": "eye.slash"
        case "pages": "doc.on.doc"
        default: "checkmark.shield"
        }
    }
}

/// The control layer floating over the document: undo/redo and zoom as Liquid Glass capsules that blend into
/// each other inside one GlassEffectContainer. The page's own copies of these buttons are hidden.
struct FloatingControls: View {
    @Bindable var shell: Shell
    @Namespace private var ns

    var body: some View {
        GlassEffectContainer(spacing: 14) {
            HStack(spacing: 14) {
                HStack(spacing: 2) {
                    iconButton("arrow.uturn.backward", shell.state.undoLabel, enabled: shell.state.canUndo) { shell.undo() }
                    iconButton("arrow.uturn.forward", shell.state.redoLabel, enabled: shell.state.canRedo) { shell.redo() }
                }
                .padding(4)
                .glassEffect(.regular.interactive(), in: .capsule)
                .glassEffectID("hist", in: ns)

                HStack(spacing: 2) {
                    iconButton("minus.magnifyingglass", "축소") { shell.zoomOut() }
                    Button { shell.fitWidth() } label: {
                        Text(shell.state.zoom).monospacedDigit().frame(minWidth: 52)
                    }
                    .buttonStyle(.plain)
                    .help("폭 맞춤")
                    iconButton("plus.magnifyingglass", "확대") { shell.zoomIn() }
                }
                .padding(4)
                .glassEffect(.regular.interactive(), in: .capsule)
                .glassEffectID("zoom", in: ns)
            }
        }
    }

    private func iconButton(_ symbol: String, _ label: String, enabled: Bool = true, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 14, weight: .medium)).frame(width: 30, height: 26)
        }
        .buttonStyle(.plain)
        .contentShape(.rect)
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.35)
        .help(label)
        .accessibilityLabel(label)
    }
}

/// The page's status line (`<footer class="status">`) as a window status bar, like Finder's: page and item counts on
/// the left; on the right the install note, the language (a menu instead of the page's two links), 정보 and the
/// on-device note. The text is the page's, read by the state poll; the language and 정보 press the page's own buttons.
struct StatusBar: View {
    @Bindable var shell: Shell

    var body: some View {
        let s = shell.state
        HStack(spacing: 14) {
            if !s.stPage.isEmpty { Text(s.stPage).monospacedDigit() }
            if !s.stItems.isEmpty { Text(s.stItems).monospacedDigit().truncationMode(.tail) }
            Spacer(minLength: 8)
            if !s.stInstall.isEmpty { Text(s.stInstall) }
            if let cur = s.langs.first(where: \.on) {
                Menu {
                    Picker(s.langLabel, selection: Binding(get: { cur.id }, set: { shell.setLanguage($0) })) {
                        ForEach(s.langs) { Text($0.label).tag($0.id) }
                    }
                    .pickerStyle(.inline)
                } label: {
                    Label(cur.label, systemImage: "globe").font(.system(size: 11))
                }
                .menuStyle(.button)
                .controlSize(.small)
                .buttonStyle(.borderless)
                .fixedSize()
                .help(s.langLabel)
            }
            if !s.aboutLabel.isEmpty {
                Button(s.aboutLabel) { shell.showAbout() }.buttonStyle(.borderless)
            }
            // as on the page, the words go first when the window gets narrow; the lock stays
            ViewThatFits(in: .horizontal) {
                Label(s.privateLabel, systemImage: "lock.fill")
                Image(systemName: "lock.fill")
            }
            .foregroundStyle(.green)
            .help(s.privateTip)
            .accessibilityLabel(s.privateLabel)
        }
        .font(.system(size: 11))
        .foregroundStyle(.secondary)
        .lineLimit(1)
        .padding(.horizontal, 14)
        .frame(height: 28)
        .background(.bar)
        .overlay(alignment: .top) { Divider() }
        .opacity(s.view == "loading" ? 0 : 1)
    }
}

/// The window's sidebar material (behind-window blur), under the transparent web view.
struct VisualEffect: NSViewRepresentable {
    func makeNSView(context: Context) -> NSVisualEffectView {
        let v = NSVisualEffectView()
        v.material = .sidebar
        v.blendingMode = .behindWindow
        v.state = .followsWindowActiveState
        return v
    }
    func updateNSView(_ nsView: NSVisualEffectView, context: Context) {}
}
