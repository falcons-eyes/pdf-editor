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
                // the spike's minimum; the document column keeps the page's own minimum (ContentView.pageMinWidth)
                .frame(minWidth: 1040, minHeight: 640)
        }
        .defaultSize(width: 1320, height: 860)
        .windowResizability(.contentMinSize)
        .windowToolbarStyle(.unified)
        .commands { ShellCommands(shell: shell) }
    }
}

@MainActor final class MacAppDelegate: NSObject, NSApplicationDelegate {
    /// PDFs from Finder, the Dock or "Open With" (the Release build declares PDFs as an Alternate editor). Before the
    /// page is ready they wait in FilesPlugin; the page takes them once it asks (Files.openReady).
    func application(_ application: NSApplication, open urls: [URL]) {
        for url in urls where url.isFileURL { Shell.shared.open(url) }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    // the window's frame is restored by SwiftUI; the page restores its own state from its Library
    func applicationSupportsSecureRestorableState(_ app: NSApplication) -> Bool { true }
}
