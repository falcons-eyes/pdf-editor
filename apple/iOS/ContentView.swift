import SwiftUI

struct ContentView: View {
    @Bindable var shell: Shell
    @Environment(\.horizontalSizeClass) private var hsc
    @Environment(\.verticalSizeClass) private var vsc
    @State private var rootDialog: String?
    /// the width the document gets (iPad: beside the inspector, in Split View or a Stage Manager window)
    @State private var docWidth: CGFloat = 1000

    /// iPhone (and iPad in a narrow split): the panel is a sheet with detents and the modes are a bottom bar.
    /// iPad full width: the panel is an inspector column and the modes a segmented control in the navigation bar.
    /// (a large iPhone on its side is wide but short: the phone's layout, as the page's own)
    private var phone: Bool { hsc != .regular || vsc == .compact }
    /// sign here mode: the page's own screen takes the whole display (as the desktop apps go full screen), so the
    /// frame puts away everything of its own: bars, rail, inspector, panel sheet and status line
    private var kiosk: Bool { shell.state.kiosk }
    private var sideSheet: Bool { phone && shell.inEditor && shell.state.sideOpen && !kiosk && !shell.state.modal }
    private var homeSheet: Bool { phone && shell.state.view == "home" && shell.home.open }
    /// the page shows its status line only in its wide layout (iPad with room); so does the frame
    private var statusBar: Bool { !phone && !shell.state.compact && shell.state.view != "loading" && !kiosk }
    /// iPad: the page's thumbnail rail as a floating glass sidebar (Rail.swift); the document moves over for it
    /// Beside an open inspector or in a small window it would leave the document a strip: there it stays away until asked for.
    private var rail: Bool { !phone && shell.railShown && !kiosk && (!tight || railAnyway) }
    private var tight: Bool { docWidth < 640 }
    @State private var railAnyway = false
    private func toggleRail() {
        if tight, !shell.rail.hidden { railAnyway.toggle() } else { railAnyway = tight; shell.setRailShown(shell.rail.hidden) }
    }
    private var homeBar: Bool { shell.state.view == "home" && !shell.state.bottom.isEmpty }

    var body: some View {
        NavigationStack {
            GeometryReader { geo in
                // the document engine runs edge to edge, under the bars, so pages scroll beneath the glass
                PageView(shell: shell)
                    .padding(.leading, rail ? RailView.width + 20 : 0)
                    // not the trailing edge: on iPad the inspector column is there, and the document must stay clear of it
                    .ignoresSafeArea(edges: phone || kiosk ? .all : [.top, .bottom, .leading])
                    // a WKWebView's pages scroll inside the page (not the web view's UIScrollView), so the bar's scroll
                    // edge effect never kicks in: a material fading out under the bar stands in for it
                    .overlay(alignment: .top) {
                        if !kiosk {
                            BarBackdrop(bar: geo.safeAreaInsets.top, fade: 16, material: .thinMaterial, plain: Color(.systemBackground))
                                .ignoresSafeArea()
                                .allowsHitTesting(false)
                        }
                    }
                    // iPad, wide layout: the page's status line as a native status strip along the bottom
                    .overlay(alignment: .bottom) {
                        if statusBar { StatusBar(shell: shell).padding(.bottom, geo.safeAreaInsets.bottom).ignoresSafeArea(edges: .bottom) }
                    }
                    // home: the page's bottom bar (서명·도장, 봉인 확인, PDF 열기) as one glass bar, each with its word: an
                    // icon alone didn't say what the signature button opens
                    // cards pass under the bar: they fade out there instead of showing through its words
                    .overlay(alignment: .bottom) {
                        if homeBar {
                            LinearGradient(stops: [.init(color: Color(.systemGroupedBackground).opacity(0), location: 0), .init(color: Color(.systemGroupedBackground).opacity(0.92), location: 0.55),
                                                   .init(color: Color(.systemGroupedBackground), location: 1)], startPoint: .top, endPoint: .bottom)
                                .frame(height: geo.safeAreaInsets.bottom + 96 + (statusBar ? 30 : 0))
                                .ignoresSafeArea().allowsHitTesting(false)
                        }
                    }
                    .overlay(alignment: .bottom) {
                        if homeBar { HomeBottom(shell: shell).padding(.bottom, statusBar ? 30 : 0) }
                    }
                    .overlay(alignment: .bottom) {
                        if shell.inEditor, !kiosk, !shell.state.modal {
                            EditorBottom(shell: shell, phone: phone)
                                .padding(.bottom, statusBar ? 30 : 0)
                                .transition(Motion.from(.bottom))
                        }
                    }
                    .overlay(alignment: .topLeading) {
                        if rail {
                            RailView(shell: shell)
                                .padding(.leading, 10)
                                .padding(.top, geo.safeAreaInsets.top + 8)
                                .padding(.bottom, geo.safeAreaInsets.bottom + 72 + (statusBar ? 30 : 0))
                                .ignoresSafeArea()
                                .transition(Motion.from(.leading))
                        }
                    }
                    .animation(Motion.smooth, value: rail)
                    // until the page's first state arrives: the app's own background and a spinner, not a white web view
                    .overlay {
                        if shell.state.view == "loading", shell.error == nil {
                            ZStack { Color(.systemGroupedBackground); ProgressView().controlSize(.large) }
                                .ignoresSafeArea()
                                .transition(.opacity)
                        }
                    }
                    .animation(.easeOut(duration: 0.2), value: shell.state.view == "loading")
                    .overlay {
                        if let err = shell.error {
                            LoadFailed(title: shell.w("화면을 열지 못했습니다", "Sealworks Couldn’t Open"), message: err, retry: shell.w("다시 시도", "Try Again")) {
                                shell.error = nil; shell.reload()
                            }
                            .ignoresSafeArea()
                        }
                    }
                    .animation(Motion.smooth, value: shell.inEditor)
                    .onChange(of: geo.size.width, initial: true) { _, w in docWidth = w }
                    .onChange(of: [geo.safeAreaInsets.top, geo.safeAreaInsets.bottom, shell.inEditor ? 1 : 0, phone ? 1 : 0, statusBar ? 1 : 0, homeBar ? 1 : 0], initial: true) { _, _ in
                        let bottom = geo.safeAreaInsets.bottom + (shell.inEditor ? (phone ? 74 : 64) : homeBar ? 72 : 0) + (statusBar ? 30 : 0)
                        shell.setInsets(top: geo.safeAreaInsets.top, bottom: bottom, wide: !phone)
                    }
            }
            // the keyboard (a field in a sheet, a field in the page) never moves the document or its bars: the bars
            // stay under it, like a tab bar, and the page scrolls its own field into view
            .ignoresSafeArea(.keyboard)
            // the Library is called what it is, not by the app's name
            .navigationTitle(shell.state.view == "loading" ? "" : shell.state.view == "home" && !shell.state.homeLabel.isEmpty ? shell.state.homeLabel : shell.state.title)
            .navigationSubtitle(phone ? (shell.inEditor ? shell.state.pill : "") : shell.state.subtitle)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { toolbar }
            .toolbarRole(shell.inEditor && !phone ? .editor : .automatic) // iPad: the document's name leads
            .modifier(TitleMenu(shell: shell, on: shell.inEditor && !kiosk))
            .toolbarBackgroundVisibility(.hidden, for: .navigationBar)
            .toolbar(kiosk ? .hidden : .automatic, for: .navigationBar)
        }
        // the editor's side panel: a sheet with detents on the phone (the page's bottom sheet), mirrored from the page
        .sheet(isPresented: Binding(get: { sideSheet }, set: { if !$0, shell.state.sideOpen { shell.closeSide() } })) {
            SidePanel(shell: shell)
        }
        // home: the library sheet (서명·도장, 서식), from the bottom bar
        .sheet(isPresented: Binding(get: { phone && shell.state.view == "home" && shell.home.open }, set: { if !$0, shell.home.open { shell.closeHome() } })) {
            NavigationStack {
                InspectorView(shell: shell, nodes: shell.home.nodes)
                    .navigationTitle(shell.home.title)
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar { ToolbarItem(placement: .cancellationAction) { Button(role: .close) { shell.closeHome() } } }
            }
            .presentationDetents([.medium, .large])
            .presentationDragIndicator(.visible)
            .presentationCompactAdaptation(horizontal: .automatic, vertical: .none) // on its side: a card, as the panel
            .sheet(item: Binding(get: { shell.dialog }, set: { if $0 == nil, shell.home.open { shell.cancelDialog() } })) { d in DialogSheet(shell: shell, first: d) }
            .modifier(MenuFallback(shell: shell))
        }
        // iPad: an inspector column
        // (put away in sign here mode without forgetting whether it was shown)
        .inspector(isPresented: Binding(get: { !phone && shell.inEditor && shell.inspectorShown && !kiosk }, set: { if !phone, shell.inEditor, !kiosk { shell.inspectorShown = $0 } })) {
            InspectorView(shell: shell)
                .inspectorColumnWidth(min: 300, ideal: 340, max: 440)
        }
        // the page's mirrored dialogs as sheets (from the panel sheet instead while that one is up)
        .sheet(item: Binding(get: { rootDialog != nil && !sideSheet && !homeSheet ? shell.dialog : nil }, set: { if $0 == nil { rootDialog = nil; shell.cancelDialog() } })) { d in
            DialogSheet(shell: shell, first: d)
        }
        // a dialog the page opens as it closes its own sheet (쪽 정리) is asked for while the panel sheet is still
        // going away, and SwiftUI drops a presentation asked for then: present it once that sheet is gone
        .onChange(of: "\(sideSheet || homeSheet)|\(shell.dialog?.id ?? "")", initial: true) { old, _ in
            guard let id = shell.dialog?.id, !sideSheet, !homeSheet else { rootDialog = nil; return }
            if rootDialog == id { return }
            let wait = old.hasPrefix("true") ? 0.6 : 0
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { if !sideSheet, !homeSheet, shell.dialog?.id == id { rootDialog = id } }
        }
        .modifier(MenuFallback(shell: shell))
        // sign here mode: the home indicator fades away too (iPadOS keeps the status bar of a resizable app; the
        // page pads its screen below it)
        .persistentSystemOverlays(kiosk ? .hidden : .automatic)
        .onChange(of: shell.inEditor) { was, now in
            guard phone, now, !was else { return }
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.35) {
                if shell.inEditor, !shell.state.sideOpen, shell.dialog == nil { shell.setMode(shell.state.mode) }
            }
        }
    }

    @ToolbarContentBuilder
    private var toolbar: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            if shell.inEditor {
                Button { shell.goHome() } label: { Label(shell.state.homeLabel, systemImage: "chevron.backward") }
                    .accessibilityLabel(shell.state.homeLabel)
            }
        }
        if shell.inEditor, phone {
            ToolbarItemGroup(placement: .topBarLeading) {
                Button(shell.state.undoLabel, systemImage: "arrow.uturn.backward") { shell.undo() }.disabled(!shell.state.canUndo)
                Button(shell.state.redoLabel, systemImage: "arrow.uturn.forward") { shell.redo() }.disabled(!shell.state.canRedo)
            }
        }
        if shell.inEditor, !phone {
            ToolbarItem(placement: .topBarLeading) {
                Button(!shell.rail.menuLabel.isEmpty ? shell.rail.menuLabel : !shell.state.railTip.isEmpty ? shell.state.railTip : shell.w("쪽 목록", "Pages"), systemImage: "sidebar.leading") { toggleRail() }
            }
        }
        if shell.inEditor {
            if !phone {
                // beside the document's name, not in its place (.principal). Four segments need the room: beside the
                // inspector in portrait, in Split View or a small window, the modes are a menu on the current one
                ToolbarItem(placement: .topBarTrailing) {
                    let picker = Picker(shell.state.modeLabel, selection: Binding(get: { shell.state.mode }, set: { shell.setMode($0) })) {
                        ForEach(shell.state.modes) { m in Text(m.label).tag(m.id) } // a segment shows an image or a title, not both
                    }
                    if tight {
                        picker.pickerStyle(.menu).fixedSize()
                    } else {
                        picker.pickerStyle(.segmented).fixedSize()
                    }
                }
                ToolbarSpacer(.fixed, placement: .topBarTrailing)
                if !tight { // in the title's menu too
                    ToolbarItem(placement: .topBarTrailing) {
                        Button(shell.w("찾기", "Find"), systemImage: "magnifyingglass") { shell.command("findText") }
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Button(shell.w("속성", "Inspector"), systemImage: "sidebar.trailing") { shell.inspectorShown.toggle() }
                }
            }
            ToolbarSpacer(.fixed, placement: .topBarTrailing)
            ToolbarItem(placement: .topBarTrailing) {
                // 완료 presses the page's own button, which saves as a file (the page's ux-done-flow change) and is off
                // while there is nothing new to save. An older page that still opens a menu from this button gets it as a
                // mirrored UIMenu.
                Button { shell.press("#btn-done") } label: { Text(shell.state.doneLabel).fontWeight(.semibold) }
                    .buttonStyle(.glassProminent)
                    .tint(.accentColor)
                    .disabled(shell.state.doneDisabled)
            }
        } else if shell.state.view == "home" {
            // no 열기 up here: the bottom bar has it (and an empty library its own big button), three was too many
            ToolbarItem(placement: .topBarTrailing) {
                Button(shell.state.moreLabel, systemImage: "ellipsis") { shell.more() }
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

    static func bottomSymbol(_ key: String) -> String {
        switch key {
        case "bb-lib": "signature"
        case "bb-verify": "checkmark.seal"
        case "bb-open": "folder"
        case "bb-ex", "bb-example": "doc.text"
        // 스캔 (VisionKit's document camera), whatever the page names it
        case let k where k.contains("scan"): "doc.viewfinder"
        default: "circle"
        }
    }
}

/// The document's name opens what can be done with the whole document (the ⌄ beside it).
private struct TitleMenu: ViewModifier {
    let shell: Shell
    let on: Bool
    func body(content: Content) -> some View {
        if on {
            content.toolbarTitleMenu {
                Button(shell.w("찾기…", "Find…"), systemImage: "text.page.badge.magnifyingglass") { shell.command("findText") }
                Button(shell.w("프린트…", "Print…"), systemImage: "printer") { shell.printDocument() }
                Divider()
                Button(shell.w("보내기 전 점검…", "Before You Send…"), systemImage: "checkmark.shield") { shell.command("presend") }
                Button(shell.w("제출용 사본 만들기…", "Make a Copy for One Use…"), systemImage: "person.text.rectangle") { shell.command("kit") }
            }
        } else { content }
    }
}

/// Home: the page's bottom bar (`#bottombar`) as one floating glass bar, a word under each icon like the mode bar.
struct HomeBottom: View {
    @Bindable var shell: Shell
    var body: some View {
        HStack(spacing: 0) {
            ForEach(shell.state.bottom) { b in
                Button { shell.act(b.ref, "click") } label: {
                    VStack(spacing: 3) {
                        Image(systemName: ContentView.bottomSymbol(b.key)).font(.title3)
                        Text(b.label).font(.caption2.weight(.medium)).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, minHeight: 54)
                    .contentShape(.capsule)
                }
                .buttonStyle(.plain)
                .hoverEffect(.highlight)
                .disabled(b.disabled)
                .accessibilityShowsLargeContentViewer { Label(b.label, systemImage: ContentView.bottomSymbol(b.key)) }
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge) // a bar, as the system's: larger text shows on a long press
        .padding(4)
        .frame(maxWidth: 460)
        .glassEffect(.regular.interactive(), in: .capsule)
        .padding(.horizontal, 16)
    }
}

/// The phone's bottom of the editor, floating over the document: the selected item's quick actions (the page's
/// `#sel-bar`) and the four modes as a glass tab bar. All in one GlassEffectContainer, so the
/// capsules blend into each other as they come and go. iPad has undo/redo and zoom here instead (its modes are on top).
struct EditorBottom: View {
    @Bindable var shell: Shell
    let phone: Bool
    @Namespace private var ns

    var body: some View {
        GlassEffectContainer(spacing: 12) {
            VStack(spacing: 12) {
                if phone, !shell.state.selBar.isEmpty { // iPad: the inspector has these
                    SelBar(shell: shell).glassEffectID("sel", in: ns)
                        .transition(Motion.reduced ? .opacity : .init(.blurReplace))
                }
                // iPad: undo/redo and zoom. The phone has undo/redo next to its back button and zooms with the page's
                // own pinch and double tap, so the document has at most two rows over it (the item's actions, the modes)
                if !phone {
                    HStack(spacing: 12) {
                        HStack(spacing: 0) {
                            iconButton("arrow.uturn.backward", shell.state.undoLabel, enabled: shell.state.canUndo) { shell.undo() }
                            iconButton("arrow.uturn.forward", shell.state.redoLabel, enabled: shell.state.canRedo) { shell.redo() }
                        }
                        .glassEffect(.regular.interactive(), in: .capsule)
                        .glassEffectID("hist", in: ns)
                        Spacer(minLength: 0)
                        HStack(spacing: 0) {
                            iconButton("minus.magnifyingglass", shell.state.zoomOut.isEmpty ? shell.w("축소", "Zoom out") : shell.state.zoomOut) { shell.zoomOut() }
                            Button { shell.fitWidth() } label: {
                                Text(shell.state.zoom).font(.footnote.monospacedDigit()).frame(minWidth: 44, minHeight: 44)
                            }
                            .buttonStyle(.plain)
                            .hoverEffect(.highlight)
                            .accessibilityLabel(shell.w("폭 맞춤", "Fit Width"))
                            .accessibilityValue(shell.state.zoom)
                            iconButton("plus.magnifyingglass", shell.state.zoomIn.isEmpty ? shell.w("확대", "Zoom in") : shell.state.zoomIn) { shell.zoomIn() }
                        }
                        .glassEffect(.regular.interactive(), in: .capsule)
                        .glassEffectID("zoom", in: ns)
                    }
                }
                if phone {
                    ModeBar(shell: shell).glassEffectID("modes", in: ns)
                }
            }
            .padding(.horizontal, 16)
            .padding(.bottom, phone ? 0 : 12)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .animation(Motion.quick, value: shell.state.selBar)
    }

    private func iconButton(_ symbol: String, _ label: String, enabled: Bool = true, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.body.weight(.medium)).frame(width: 46, height: 44).contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .hoverEffect(.highlight)
        .disabled(!enabled)
        .accessibilityLabel(label)
    }
}

/// The four modes as a floating glass tab bar, like iOS 26's own. Tapping a mode does what the page's phone mode bar
/// does: switches and opens its panel at the peek height; the active one again puts the panel away.
struct ModeBar: View {
    @Bindable var shell: Shell
    @Environment(\.colorSchemeContrast) private var contrast
    var body: some View {
        HStack(spacing: 0) {
            ForEach(shell.state.modes) { m in
                let on = m.id == shell.state.mode
                Button { shell.setMode(m.id) } label: {
                    VStack(spacing: 3) {
                        Image(systemName: ContentView.icon(m.id)).font(.title3.weight(on ? .semibold : .regular))
                        Text(m.label).font(.caption2.weight(on ? .semibold : .medium)).lineLimit(1)
                    }
                    .frame(maxWidth: .infinity, minHeight: 54)
                    .foregroundStyle(on ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                    .background {
                        if on {
                            Capsule().fill(Color.primary.opacity(contrast == .increased ? 0.2 : 0.08))
                                .overlay(Capsule().strokeBorder(Color.primary, lineWidth: contrast == .increased ? 1 : 0)).padding(.horizontal, 2)
                        }
                    }
                    .contentShape(.capsule)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(on ? [.isSelected] : [])
                .accessibilityShowsLargeContentViewer { Label(m.label, systemImage: ContentView.icon(m.id)) }
            }
        }
        .padding(4)
        .glassEffect(.regular.interactive(), in: .capsule)
    }
}

/// The selected item's quick actions (조정, 복제, 다른 쪽으로, 간인, 지우기), the page's `#sel-bar` buttons.
struct SelBar: View {
    @Bindable var shell: Shell
    var body: some View {
        // all of them side by side, or (a small phone) scrolling
        ViewThatFits(in: .horizontal) {
            buttons
            ScrollView(.horizontal, showsIndicators: false) { buttons }
        }
        .glassEffect(.regular.interactive(), in: .capsule)
    }

    private var buttons: some View {
        HStack(spacing: 0) {
            ForEach(shell.state.selBar) { b in
                Button(role: b.danger ? .destructive : nil) { shell.act(b.ref, "click") } label: {
                    VStack(spacing: 2) {
                        Image(systemName: Self.symbol(b.key)).font(.callout.weight(.medium))
                        Text(b.label).font(.caption2).lineLimit(1)
                    }
                    .frame(minWidth: 56, minHeight: 48)
                    .padding(.horizontal, 4)
                    .foregroundStyle(b.danger ? AnyShapeStyle(.red) : AnyShapeStyle(.primary))
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(b.disabled)
            }
        }
        .padding(.horizontal, 6)
    }

    static func symbol(_ key: String) -> String {
        switch key {
        case "sb-adjust": "slider.horizontal.3"
        case "sb-dup": "plus.square.on.square"
        case "sb-move": "arrow.right.doc.on.clipboard"
        case "sb-gan": "seal"
        case "sb-del": "trash"
        default: "circle"
        }
    }
}

/// The page's bottom sheet as a native one: the page's own stops (peek, half, full) as detents, the document still
/// usable behind it, the modes on top so they stay at hand while the sheet covers the mode bar.
struct SidePanel: View {
    @Bindable var shell: Shell
    @State private var detent: PresentationDetent = .height(300)

    var body: some View {
        NavigationStack {
            InspectorView(shell: shell)
                .navigationTitle(shell.state.sideTitle)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .principal) {
                        Picker(shell.state.modeLabel, selection: Binding(get: { shell.state.mode }, set: { m in
                            // in the sheet, switch only: the page's mode bar would put the sheet away on the active mode
                            shell.state.mode = m
                            shell.press("#mode-switch [data-mode-btn='\(m)']")
                        })) {
                            ForEach(shell.state.modes) { m in Text(m.label).tag(m.id) }
                        }
                        .pickerStyle(.segmented)
                    }
                    ToolbarItem(placement: .topBarTrailing) {
                        Button(role: .close) { shell.closeSide() }.accessibilityLabel(shell.state.closeLabel)
                    }
                }
        }
        .presentationDetents([.height(300), .medium, .large], selection: $detent)
        .presentationBackgroundInteraction(.enabled(upThrough: .medium))
        .presentationDragIndicator(.visible)
        // iPhone on its side: a sheet would otherwise go full screen there and hide the document it works on
        .presentationCompactAdaptation(horizontal: .automatic, vertical: .none)
        .interactiveDismissDisabled(false)
        // a page dialog opened from the panel (직접 서명, 글자 도장, …) goes over this sheet
        // (when the page closes its sheet itself, this one goes with it: the dialog then moves to the root's sheet
        // instead of being cancelled)
        .sheet(item: Binding(get: { shell.state.sideOpen ? shell.dialog : nil }, set: { if $0 == nil, shell.state.sideOpen { shell.cancelDialog() } })) { d in
            DialogSheet(shell: shell, first: d)
        }
        .modifier(MenuFallback(shell: shell))
    }
}

/// A page menu as a confirmation dialog, when the UIMenu path (MenuPresenter) isn't available.
struct MenuFallback: ViewModifier {
    @Bindable var shell: Shell
    func body(content: Content) -> some View {
        content
            .confirmationDialog(shell.menuSheet?.label ?? "", isPresented: Binding(get: { shell.menuSheet != nil }, set: { if !$0, let m = shell.menuSheet { shell.menuSheet = nil; shell.menuAction(m.ref, nil) } }), titleVisibility: .hidden) {
                if let m = shell.menuSheet {
                    ForEach(Array(m.items.filter { $0.t == "item" }.enumerated()), id: \.offset) { _, n in
                        Button((n.on == true ? "✓ " : "") + (n.label ?? ""), role: n.danger == true ? .destructive : nil) {
                            shell.menuSheet = nil; shell.menuAction(m.ref, n.ref)
                        }
                        .disabled(n.disabled == true)
                    }
                }
            }
    }
}

struct AnyLabelStyle: LabelStyle {
    private let make: (Configuration) -> AnyView
    init<S: LabelStyle>(_ s: S) { make = { AnyView(s.makeBody(configuration: $0)) } }
    func makeBody(configuration: Configuration) -> some View { make(configuration) }
}

/// The page's status line (`<footer class="status">`) as a strip along the bottom, iPad wide layout only (the page
/// hides it on phones too): page and item counts, then the language as a menu, 정보, and the on-device note.
struct StatusBar: View {
    @Bindable var shell: Shell
    var body: some View {
        let s = shell.state
        HStack(spacing: 14) {
            if !s.stPage.isEmpty { Text(s.stPage).monospacedDigit() }
            if !s.stItems.isEmpty { Text(s.stItems).monospacedDigit() }
            Spacer(minLength: 8)
            if let cur = s.langs.first(where: \.on) {
                Menu {
                    Picker(s.langLabel, selection: Binding(get: { cur.id }, set: { shell.setLanguage($0) })) {
                        ForEach(s.langs) { Text($0.label).tag($0.id) }
                    }
                    .pickerStyle(.inline)
                } label: { Label(cur.label, systemImage: "globe") }
                .accessibilityLabel(s.langLabel)
            }
            if !s.aboutLabel.isEmpty { Button(s.aboutLabel) { shell.showAbout() } }
            Label { Text(s.privateLabel) } icon: { Image(systemName: "lock.fill").foregroundStyle(.green) }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .lineLimit(1)
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .padding(.horizontal, 16)
        .frame(height: 30)
        .frame(maxWidth: .infinity)
        .background(.bar)
        .overlay(alignment: .top) { Divider() }
    }
}
