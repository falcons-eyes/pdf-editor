import SwiftUI

struct ContentView: View {
    @Bindable var shell: Shell
    /// sign here mode: the page's own screen for a customer. Everything of the frame's goes away, full screen or not
    /// (the page's own exit button is the way out)
    private var kiosk: Bool { shell.state.kiosk }
    private var loading: Bool { shell.state.view == "loading" }

    var body: some View {
        document
        // the editor's side panel, drawn natively from the page's own panel (Panel.swift)
        .inspector(isPresented: Binding(get: { shell.inEditor && shell.inspectorShown && !kiosk }, set: { if shell.inEditor, !kiosk { shell.inspectorShown = $0 } })) {
            InspectorView(shell: shell)
                .inspectorColumnWidth(min: 260, ideal: 300, max: 420)
        }
        // the page's mirrored dialogs (Overlays.swift) as window sheets
        .sheet(item: Binding(get: { shell.dialog }, set: { if $0 == nil { shell.cancelDialog() } })) { d in
            DialogSheet(shell: shell, first: d)
        }
        // the 보관함 is called what it is, not by the app's name
        .navigationTitle(shell.state.view == "home" && !shell.state.homeLabel.isEmpty ? shell.state.homeLabel : shell.state.title)
        .navigationSubtitle(shell.state.subtitle)
        .toolbar { toolbar }
        // no bar behind the toolbar: only the glass controls float over the document
        .toolbarBackgroundVisibility(.hidden, for: .windowToolbar)
        .toolbarVisibility(kiosk ? .hidden : .automatic, for: .windowToolbar)
    }

    private var document: some View {
        GeometryReader { geo in
            // The document engine: runs edge to edge, under the toolbar, so scrolled pages pass beneath the glass.
            // (not under the inspector, though: the macOS 26 inspector is glass too, and the document must stay clear of it)
            PageView(shell: shell)
                .ignoresSafeArea(.container, edges: [.top, .leading])
                // the native 보관함 covers the page's own: VoiceOver and the Tab key shouldn't find both
                .accessibilityHidden(shell.state.view == "home" && shell.home.view == "home")
                // 보관함, natively (Home.swift), over the page's own home
                .overlay {
                    if shell.state.view == "home" && shell.home.view == "home" {
                        HomeView(shell: shell)
                            .contentMargins(.top, geo.safeAreaInsets.top + 18, for: .scrollContent)
                            .contentMargins(.top, geo.safeAreaInsets.top, for: .scrollIndicators)
                            .transition(.opacity)
                    }
                }
                // the page's thumbnail rail, natively (Rail.swift), over the page's own rail column: the web view keeps
                // its full width (a narrower one would switch the page to its phone layout), the column stays empty
                // under the list, which brings its own sidebar material (the web view is opaque)
                .overlay(alignment: .topLeading) {
                    if shell.inEditor && !shell.rail.hidden && !kiosk {
                        RailView(shell: shell)
                            .frame(width: Shell.railWidth)
                            .padding(.top, geo.safeAreaInsets.top)
                            .background(VisualEffect().ignoresSafeArea())
                            .overlay(alignment: .trailing) { Rectangle().fill(.separator).frame(width: 1).ignoresSafeArea() }
                            .transition(Motion.from(.leading))
                    }
                }
                .animation(Motion.smooth, value: shell.rail.hidden)
                // AppKit's scroll-edge effect only follows NSScrollView, not a web view, so the title would sit on raw
                // page text. A material that fades out under the toolbar stands in for it: it blurs what passes
                // beneath instead of painting the window colour over it (which looked heavy on white paper in dark mode).
                .overlay(alignment: .top) {
                    BarBackdrop(bar: geo.safeAreaInsets.top, fade: 20, material: .regularMaterial, plain: Color(nsColor: .windowBackgroundColor))
                        .opacity(kiosk ? 0 : 1)
                        .ignoresSafeArea()
                        .allowsHitTesting(false)
                }
                // the page's notice bars (예시 문서, Finder warnings, 제출용 사본), natively (Bars.swift), under the toolbar
                .overlay(alignment: .top) {
                    if shell.inEditor && !shell.bars.isEmpty && !kiosk && !shell.state.modal {
                        InfoBars(shell: shell)
                            .padding(.top, 10) // the overlay already sits below the toolbar's safe area
                            .padding(.leading, shell.rail.hidden ? 0 : Shell.railWidth)
                            .transition(Motion.from(.top))
                    }
                }
                .overlay(alignment: .bottom) {
                    if shell.inEditor, !kiosk, !shell.state.modal {
                        FloatingControls(shell: shell)
                            .padding(.bottom, 16)
                            .transition(Motion.from(.bottom))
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
                        LoadFailed(title: shell.t(.loadFailed), message: err, retry: shell.t(.tryAgain)) {
                            shell.error = nil; shell.webView?.load(URLRequest(url: WebHost.startURL))
                        }
                    }
                }
                // until the page's first state arrives
                .overlay {
                    if loading, shell.error == nil {
                        ZStack { Color(nsColor: .windowBackgroundColor); ProgressView() }.ignoresSafeArea().transition(.opacity)
                    }
                }
                .animation(Motion.smooth, value: shell.inEditor)
            .onChange(of: geo.safeAreaInsets.top, initial: true) { _, top in shell.setTopInset(top) }
        }
        // the page's status line, natively: a strip along the bottom of the document column (not under the inspector)
        .safeAreaInset(edge: .bottom, spacing: 0) { if !kiosk { StatusBar(shell: shell) } }
        // the home page leaves its side list clear; the window's sidebar material shows through it
        .background(VisualEffect().ignoresSafeArea())
        // the page lays itself out by the web view's width and turns into its phone layout below 880: the document
        // column never gets narrower than that, so with the inspector open the window's minimum grows by its width
        .frame(minWidth: Self.pageMinWidth)
    }

    /// The page's phone-layout breakpoint (`compactMQ`, max-width: 879px).
    static let pageMinWidth: CGFloat = 880

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItemGroup(placement: .navigation) {
            if shell.inEditor {
                Button(shell.rail.label.isEmpty ? shell.t(.pageList) : shell.rail.label, systemImage: "sidebar.leading") { shell.setRailShown(shell.rail.hidden) }
                    .help(shell.state.railTip)
                Button(shell.state.homeLabel, systemImage: "chevron.backward") { shell.goHome() }
                    .help(shell.state.homeLabel)
            }
        }
        ToolbarItem(placement: .navigation) {
            Button(shell.state.openLabel, systemImage: "folder") { shell.openPanel() }
                .help(shell.state.openLabel)
                .disabled(loading)
        }

        if shell.inEditor {
            ToolbarItem(placement: .principal) {
                Picker(shell.t(.modes), selection: Binding(get: { shell.state.mode }, set: { shell.setMode($0) })) {
                    ForEach(shell.state.modes) { m in
                        Label(m.label, systemImage: Self.icon(m.id)).tag(m.id)
                    }
                }
                .pickerStyle(.segmented)
                .labelStyle(.titleAndIcon)
                .fixedSize()
            }

            ToolbarItem(placement: .primaryAction) {
                Button(shell.t(.inspector), systemImage: "sidebar.trailing") { shell.inspectorShown.toggle() }
                    .help(shell.t(.inspectorTip))
            }
            ToolbarItem(placement: .primaryAction) {
                // 완료 is a prominent glass Button: one press, and the page's save dialog comes up as a native sheet
                Button { shell.pressDone() } label: {
                    Text(shell.state.doneLabel).fontWeight(.semibold).padding(.horizontal, 6)
                }
                .buttonStyle(.glassProminent)
                .disabled(shell.state.doneDisabled) // ⌘S is the menu's
            }
        } else {
            ToolbarItem(placement: .primaryAction) {
                Button(shell.t(.example), systemImage: "doc.text") { shell.openExample() }
                    .help(shell.t(.openExample))
                    .disabled(loading)
            }
        }
    }

    static func icon(_ mode: String) -> String {
        switch mode {
        case "sign": "signature"
        case "cover": "eye.slash"
        case "pages": "square.grid.2x2"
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
                    iconButton("minus.magnifyingglass", shell.t(.zoomOut)) { shell.zoomOut() }
                    Button { shell.fitWidth() } label: {
                        Text(shell.state.zoom).monospacedDigit().frame(minWidth: 52, minHeight: 26).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(shell.t(.fitWidth))
                    .accessibilityValue(shell.state.zoom)
                    .help(shell.t(.fitWidth))
                    iconButton("plus.magnifyingglass", shell.t(.zoomIn)) { shell.zoomIn() }
                }
                .padding(4)
                .glassEffect(.regular.interactive(), in: .capsule)
                .glassEffectID("zoom", in: ns)
            }
        }
    }

    private func iconButton(_ symbol: String, _ label: String, enabled: Bool = true, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 14, weight: .medium)).frame(width: 30, height: 26).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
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
                Label { Text(s.privateLabel) } icon: { Image(systemName: "lock.fill").foregroundStyle(.green) }
                Image(systemName: "lock.fill").foregroundStyle(.green)
            }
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
