import SwiftUI
import UIKit

/// The iPhone/iPad app: the page (apple/Shared's AppCore) in a native SwiftUI frame with Liquid Glass, ported from
/// spikes/ios-native-shell. Documents arrive through "Open in", the share sheet, Files and (iPad) drag and drop.
@main
struct SealworksIOSApp: App {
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

    var body: some View {
        ContentView(shell: shell)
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

    var body: some Commands {
        CommandGroup(replacing: .newItem) {
            Button(shell.w("PDF 열기…", "Open PDF…")) { shell.key("o", code: "KeyO") }
                .keyboardShortcut("o")
            // VisionKit's document camera, where there is one: the pages reach the page as `pdfe:scanned` (into the open
            // document, or a new one from the 보관함; the page decides)
            if ScanPlugin.supported {
                Button(shell.w("문서 스캔…", "Scan Document…")) { shell.core.scan.scanFromFrame() }
                    .disabled(shell.state.view == "loading" || shell.state.kiosk)
            }
            Button(shell.w("보관함", "Library")) { shell.key("h", code: "KeyH", shift: true) }
                .keyboardShortcut("h", modifiers: [.command, .shift])
        }
        CommandGroup(replacing: .saveItem) {
            Button(shell.w("파일로 저장…", "Save as File…")) { shell.key("s", code: "KeyS") }
                .keyboardShortcut("s")
        }
        CommandGroup(replacing: .undoRedo) {
            Button(shell.w("실행 취소", "Undo")) { shell.undoKey(redo: false) }
                .keyboardShortcut("z")
            Button(shell.w("다시 실행", "Redo")) { shell.undoKey(redo: true) }
                .keyboardShortcut("z", modifiers: [.command, .shift])
        }
        CommandGroup(after: .pasteboard) {
            Button(shell.w("복제", "Duplicate")) { shell.key("d", code: "KeyD") }
                .keyboardShortcut("d")
        }
        CommandGroup(before: .toolbar) {
            Button(shell.w("확대", "Zoom In")) { shell.key("=", code: "Equal") }
                .keyboardShortcut("=")
            Button(shell.w("축소", "Zoom Out")) { shell.key("-", code: "Minus") }
                .keyboardShortcut("-")
            Button(shell.w("실제 크기", "Actual Size")) { shell.key("0", code: "Digit0") }
                .keyboardShortcut("0")
            Button(shell.w("폭 맞춤", "Fit Width")) { shell.key("9", code: "Digit9") }
                .keyboardShortcut("9")
            Button(shell.w("쪽 맞춤", "Fit Page")) { shell.key("8", code: "Digit8") }
                .keyboardShortcut("8")
            Divider()
            Button(shell.w("쪽 목록 보기/가리기", "Show/Hide Pages")) { shell.setRailShown(shell.rail.hidden) }
                .keyboardShortcut("\\")
            Button(shell.w("속성 보기/가리기", "Show/Hide Inspector")) { if shell.inEditor { shell.inspectorShown.toggle() } }
                .keyboardShortcut("\\", modifiers: [.command, .option])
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
