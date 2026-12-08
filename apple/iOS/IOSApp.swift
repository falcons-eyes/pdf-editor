import SwiftUI
import UIKit
import WebKit

/// The iPhone/iPad app's entry (a bare host until the native frame from spikes/ios-native-shell moves in).
@main
struct SealworksIOSApp: App {
    @State private var core = AppCore()

    var body: some Scene {
        WindowGroup {
            WebContainer(core: core)
                .ignoresSafeArea()
                .onOpenURL { core.open($0) }
        }
    }
}

struct WebContainer: UIViewRepresentable {
    let core: AppCore
    func makeUIView(context: Context) -> WKWebView {
        let web = WKWebView(frame: .zero, configuration: core.configuration)
        core.attach(web)
        return web
    }
    func updateUIView(_ view: WKWebView, context: Context) {}
}
