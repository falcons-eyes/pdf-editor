import SwiftUI

struct ContentView: View {
    @Bindable var shell: Shell

    var body: some View {
        GeometryReader { geo in
            // The document engine: runs edge to edge, under the toolbar, so scrolled pages pass beneath the glass.
            PageView(shell: shell)
                .ignoresSafeArea()
                // AppKit's scroll-edge effect only follows NSScrollView, not a web view, so the title would sit on raw
                // page text. A soft fade under the toolbar stands in for it.
                .overlay(alignment: .top) {
                    let bg = Color(nsColor: .windowBackgroundColor)
                    LinearGradient(stops: [.init(color: bg.opacity(0.97), location: 0), .init(color: bg.opacity(0.85), location: 0.6),
                                           .init(color: bg.opacity(0), location: 1)], startPoint: .top, endPoint: .bottom)
                        .frame(height: geo.safeAreaInsets.top + 22)
                        .ignoresSafeArea()
                        .allowsHitTesting(false)
                }
                .overlay(alignment: .bottom) {
                    if shell.inEditor {
                        FloatingControls(shell: shell)
                            .padding(.bottom, 44) // clear of the page's own status line
                            .transition(.move(edge: .bottom).combined(with: .opacity))
                    }
                }
                .overlay {
                    if let err = shell.error {
                        Text(err).padding().glassEffect(.regular.tint(.red.opacity(0.3)), in: .rect(cornerRadius: 14)).padding()
                    }
                }
                .animation(.smooth, value: shell.inEditor)
            .onChange(of: geo.safeAreaInsets.top, initial: true) { _, top in shell.setTopInset(top) }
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
