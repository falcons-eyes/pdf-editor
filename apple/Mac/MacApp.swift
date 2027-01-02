import AppKit
import SwiftUI

/// The Mac app: one document window with the native frame (ContentView) around the page, and the menu bar
/// (ShellCommands). The page, its bridge and the documents are AppCore's (apple/Shared), owned by Shell.
@main
struct SealworksMacApp: App {
    @NSApplicationDelegateAdaptor(MacAppDelegate.self) private var delegate
    private let shell = Shell.shared

    var body: some Scene {
        // one window: the page is one document engine with one Library, as in the Electron app
        Window("Sealworks", id: "main") {
            ContentView(shell: shell)
                // the document column keeps the page's own minimum (ContentView.pageMinWidth); an open inspector adds its own
                .frame(minWidth: ContentView.pageMinWidth, minHeight: 560)
        }
        .defaultSize(width: 1320, height: 860)
        .windowResizability(.contentMinSize)
        .windowToolbarStyle(.unified)
        .commands { ShellCommands(shell: shell) }

        // ⌘,
        Settings { SettingsView(shell: shell) }
    }
}

/// 설정: the language and the default PDF app (the page's own guide), which were only in the window's bottom strip and
/// in a message shown once.
private struct SettingsView: View {
    @Bindable var shell: Shell
    var body: some View {
        Form {
            if let cur = shell.state.langs.first(where: \.on) {
                Picker(shell.t(.language), selection: Binding(get: { cur.id }, set: { shell.setLanguage($0) })) {
                    ForEach(shell.state.langs) { Text($0.label).tag($0.id) }
                }
            }
            if SystemPlugin.defaultAppKind != nil {
                Button(shell.t(.defaultApp)) {
                    NSApp.keyWindow?.performClose(nil)
                    shell.run("window.__pdfe?.openDefaultAppGuide?.(); void 0")
                }
            }
            Button(shell.t(.sealer)) {
                NSApp.keyWindow?.performClose(nil)
                shell.pageCommand("sealer")
            }
        }
        .formStyle(.grouped)
        .frame(width: 420)
        .fixedSize(horizontal: false, vertical: true)
        .navigationTitle(shell.t(.settings))
        .disabled(shell.state.kiosk || shell.state.view == "loading")
    }
}

@MainActor final class MacAppDelegate: NSObject, NSApplicationDelegate {
    /// PDFs from Finder, the Dock or "Open With" (the Release build declares PDFs as an Alternate editor). Before the
    /// page is ready they wait in FilesPlugin; the page takes them once it asks (Files.openReady).
    func application(_ application: NSApplication, open urls: [URL]) {
        for url in urls where url.isFileURL { Shell.shared.open(url) }
    }

    /// the Dock icon's menu: what a person comes for, without finding the window first
    func applicationDockMenu(_ sender: NSApplication) -> NSMenu? {
        let shell = Shell.shared
        guard shell.state.view != "loading", !shell.state.kiosk else { return nil }
        let m = NSMenu()
        for (title, action) in [(shell.t(.open), #selector(dockOpen)), (shell.t(.verify), #selector(dockVerify))] {
            m.addItem(withTitle: title, action: action, keyEquivalent: "").target = self
        }
        return m
    }
    @objc private func dockOpen() { front(); Shell.shared.openPanel() }
    @objc private func dockVerify() { front(); Shell.shared.pageCommand("verify") }
    private func front() { NSApp.activate(); Shell.shared.webView?.window?.makeKeyAndOrderFront(nil) }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    // the window's frame is restored by SwiftUI; the page restores its own state from its Library
    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }
}
