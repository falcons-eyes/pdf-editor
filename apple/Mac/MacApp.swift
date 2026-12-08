import AppKit
import SwiftUI
import WebKit

/// The Mac app's entry (a bare host until the native frame from spikes/mac-native-shell moves in).
@main
struct SealworksMacApp: App {
    @NSApplicationDelegateAdaptor(MacAppDelegate.self) private var delegate

    var body: some Scene {
        Window("Sealworks", id: "main") {
            WebContainer(core: delegate.core)
                .frame(minWidth: 880, minHeight: 600)
        }
    }
}

@MainActor final class MacAppDelegate: NSObject, NSApplicationDelegate {
    let core = AppCore()
    func application(_ application: NSApplication, open urls: [URL]) { urls.forEach(core.open) }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

struct WebContainer: NSViewRepresentable {
    let core: AppCore
    func makeNSView(context: Context) -> WKWebView {
        let web = WKWebView(frame: .zero, configuration: core.configuration)
        core.attach(web)
        return web
    }
    func updateNSView(_ view: WKWebView, context: Context) {}
}
