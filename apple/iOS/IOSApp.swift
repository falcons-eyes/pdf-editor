import SwiftUI
import UIKit

/// The iPhone/iPad app: the page (apple/Shared's AppCore) in a native SwiftUI frame with Liquid Glass, ported from
/// spikes/ios-native-shell. Documents arrive through "Open in", the share sheet, Files and (iPad) drag and drop.
@main
struct SealworksIOSApp: App {
    @UIApplicationDelegateAdaptor(QuickActionDelegate.self) private var delegate
    private let shell = Shell.shared

    var body: some Scene {
        WindowGroup {
            RootView(shell: shell)
        }
        .commands { FrameCommands(shell: shell) }
    }

    /// `-appearance dark|light` pins the look (screenshots); the page follows through prefers-color-scheme
    static var scheme: ColorScheme? {
        switch UserDefaults.standard.string(forKey: "appearance") {
        case "dark": .dark
        case "light": .light
        default: nil
        }
    }
}

private struct RootView: View {
    let shell: Shell
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        ContentView(shell: shell)
            .onChange(of: textSize) { shell.followTextSize() }
            .alert(shell.w("프린트할 수 없습니다", "Can’t Print This Document"), isPresented: Binding(get: { shell.printFailed }, set: { shell.printFailed = $0 })) {
                Button(shell.w("확인", "OK")) {}
            } message: { Text(shell.w("파일로 저장한 다음, 저장한 PDF를 프린트해 보세요.", "Save it as a file first, then print the saved PDF.")) }
            .preferredColorScheme(SealworksIOSApp.scheme)
            .background(ToastWindowInstaller(shell: shell))
            // "Open in", the share sheet, a PDF tapped in Files (opened in place: LSSupportsOpeningDocumentsInPlace)
            .onOpenURL { shell.openDocument($0) }
            .onChange(of: phase) { _, p in
                shell.log("scene: \(p)")
                if p == .active { shell.wake() }
            }
    }
}

/// The frame's menus and keyboard shortcuts (the iPad menu bar, ⌘ held down for the list). Each runs the page's own
/// shortcut (Shell.key), so the page's guards apply as for a typed key; undo goes to a native field while one is in use.
struct FrameCommands: Commands {
    let shell: Shell

    /// what needs a document, and what needs the page to be there at all: dimmed, not hidden
    private var noDoc: Bool { !shell.inEditor || shell.state.kiosk }
    private var off: Bool { shell.state.view == "loading" || shell.state.kiosk }

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button(shell.w("PDF 열기…", "Open PDF…"), systemImage: "folder") { shell.key("o", code: "KeyO") }
                .keyboardShortcut("o").disabled(off)
            // VisionKit's document camera, where there is one: the pages reach the page as `pdfe:scanned` (into the open
            // document, or a new one from the 보관함; the page decides)
            if ScanPlugin.supported {
                Button(shell.w("문서 스캔…", "Scan Document…"), systemImage: "doc.viewfinder") { shell.core.scan.scanFromFrame() }
                    .disabled(off)
            }
            Button(shell.w("이미지 넣기…", "Add Image…"), systemImage: "photo") { shell.command("addImage") }
                .keyboardShortcut("i", modifiers: [.command, .shift]).disabled(noDoc)
            Divider()
            Button(shell.w("보관함", "Library"), systemImage: "books.vertical") { shell.key("h", code: "KeyH", shift: true) }
                .keyboardShortcut("h", modifiers: [.command, .shift]).disabled(noDoc)
        }
        CommandGroup(replacing: .saveItem) {
            Button(shell.w("파일로 저장…", "Save as File…"), systemImage: "square.and.arrow.down") { shell.key("s", code: "KeyS") }
                .keyboardShortcut("s").disabled(noDoc)
        }
        CommandGroup(replacing: .printItem) {
            Button(shell.w("프린트…", "Print…"), systemImage: "printer") { shell.printDocument() }
                .keyboardShortcut("p").disabled(noDoc)
        }
        CommandGroup(replacing: .undoRedo) {
            Button(shell.w("실행 취소", "Undo"), systemImage: "arrow.uturn.backward") { shell.undoKey(redo: false) }
                .keyboardShortcut("z")
            Button(shell.w("다시 실행", "Redo"), systemImage: "arrow.uturn.forward") { shell.undoKey(redo: true) }
                .keyboardShortcut("z", modifiers: [.command, .shift])
        }
        CommandGroup(after: .pasteboard) {
            Button(shell.w("복제", "Duplicate"), systemImage: "plus.square.on.square") { shell.key("d", code: "KeyD") }
                .keyboardShortcut("d").disabled(noDoc)
        }
        CommandGroup(replacing: .textEditing) {
            Button(shell.w("찾기…", "Find…"), systemImage: "text.page.badge.magnifyingglass") { shell.command("findText") }
                .keyboardShortcut("f").disabled(noDoc)
            Button(shell.w("다음 찾기", "Find Next"), systemImage: "chevron.down") { shell.find(next: true) }
                .keyboardShortcut("g").disabled(noDoc)
            Button(shell.w("이전 찾기", "Find Previous"), systemImage: "chevron.up") { shell.find(next: false) }
                .keyboardShortcut("g", modifiers: [.command, .shift]).disabled(noDoc)
        }
        CommandGroup(before: .toolbar) {
            Button(shell.w("확대", "Zoom In"), systemImage: "plus.magnifyingglass") { shell.key("=", code: "Equal") }
                .keyboardShortcut("=").disabled(noDoc)
            Button(shell.w("축소", "Zoom Out"), systemImage: "minus.magnifyingglass") { shell.key("-", code: "Minus") }
                .keyboardShortcut("-").disabled(noDoc)
            Button(shell.w("실제 크기", "Actual Size"), systemImage: "1.magnifyingglass") { shell.key("0", code: "Digit0") }
                .keyboardShortcut("0").disabled(noDoc)
            Button(shell.w("폭 맞춤", "Fit Width"), systemImage: "arrow.left.and.right") { shell.key("9", code: "Digit9") }
                .keyboardShortcut("9").disabled(noDoc)
            Button(shell.w("쪽 맞춤", "Fit Page"), systemImage: "arrow.up.and.down") { shell.key("8", code: "Digit8") }
                .keyboardShortcut("8").disabled(noDoc)
            Divider()
            Button(shell.rail.hidden ? shell.w("쪽 목록 보기", "Show Pages") : shell.w("쪽 목록 가리기", "Hide Pages"), systemImage: "sidebar.leading") { shell.setRailShown(shell.rail.hidden) }
                .keyboardShortcut("\\").disabled(noDoc)
            Button(shell.inspectorShown ? shell.w("속성 가리기", "Hide Inspector") : shell.w("속성 보기", "Show Inspector"), systemImage: "sidebar.trailing") { shell.inspectorShown.toggle() }
                .keyboardShortcut("i", modifiers: [.command, .option]).disabled(noDoc)
        }
        CommandMenu(shell.w("모드", "Mode")) {
            // there from the start (the page names them once it is up): a menu is only filled in again when it is opened,
            // and ⌘1–4 must work before that
            ForEach(Array(["sign", "cover", "pages", "check"].enumerated()), id: \.element) { i, id in
                let m = shell.state.modes.first { $0.id == id } ?? .init(id: id, label: id)
                Toggle(isOn: Binding(get: { shell.inEditor && shell.state.mode == m.id }, set: { _ in if shell.state.mode != m.id { shell.setMode(m.id) } })) {
                    Label(m.label, systemImage: ContentView.icon(m.id))
                }
                .keyboardShortcut(KeyEquivalent(Character(String(i + 1))), modifiers: .command)
                .disabled(noDoc)
            }
        }
        // the page's own words and guards (runCommand); what the Mac's menu of the same name has
        CommandMenu(shell.w("도구", "Tools")) {
            Button(shell.w("찾아서 가리기…", "Find and Cover…"), systemImage: "eye.slash") { shell.command("findCover") }.disabled(noDoc)
            Button(shell.w("보내기 전 점검…", "Before You Send…"), systemImage: "checkmark.shield") { shell.command("presend") }.disabled(noDoc)
            Button(shell.w("제출용 사본 만들기…", "Make a Copy for One Use…"), systemImage: "person.text.rectangle") { shell.command("kit") }.disabled(off)
            Divider()
            Button(shell.w("서식으로 저장…", "Save as Form…"), systemImage: "doc.badge.gearshape") { shell.command("saveForm") }.disabled(noDoc)
            Button(shell.w("여러 개 만들기…", "Make Many…"), systemImage: "square.stack") { shell.command("makeMany") }.disabled(noDoc)
            Divider()
            Button(shell.w("봉인 확인…", "Verify Seal…"), systemImage: "checkmark.seal") { shell.command("verify") }.disabled(off)
            Button(shell.w("봉인하는 사람…", "Sealer…"), systemImage: "person.badge.key") { shell.command("sealer") }.disabled(off)
        }
        CommandGroup(replacing: .help) {
            Button(shell.w("Sealworks 지원", "Sealworks Support"), systemImage: "questionmark.circle") {
                if let s = SystemPlugin.links["support"], let url = URL(string: s) { UIApplication.shared.open(url) }
            }
        }
    }
}

/// Puts the toast banners in a window of their own above the app's, so they show over sheets too.
private struct ToastWindowInstaller: UIViewRepresentable {
    let shell: Shell
    func makeUIView(context: Context) -> UIView { Probe(shell: shell) }
    func updateUIView(_ v: UIView, context: Context) {}

    final class Probe: UIView {
        let shell: Shell
        init(shell: Shell) { self.shell = shell; super.init(frame: .zero) }
        required init?(coder: NSCoder) { fatalError() }
        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard let scene = window?.windowScene else { return }
            // one per scene (a scene that was disconnected and connected again gets a new one)
            if let w = PassThroughWindow.toastWindow, w.windowScene === scene { return }
            let w = PassThroughWindow(windowScene: scene)
            w.windowLevel = .alert + 1
            let host = UIHostingController(rootView: ToastLayer(shell: shell).preferredColorScheme(SealworksIOSApp.scheme))
            host.view.backgroundColor = .clear
            w.rootViewController = host
            w.isHidden = false
            PassThroughWindow.toastWindow = w
        }
    }
}

private struct ToastLayer: View {
    let shell: Shell
    var body: some View {
        ToastStack(shell: shell)
            .onGeometryChange(for: CGRect.self) { $0.frame(in: .global) } action: { PassThroughWindow.hitRect = $0 }
            .padding(.horizontal, 16)
            .padding(.top, 54)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }
}
