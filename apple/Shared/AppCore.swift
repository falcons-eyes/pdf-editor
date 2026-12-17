import Foundation
import WebKit
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// Everything the page needs from the app, put together once: the app:// origin, the bridge and its plugins
/// (Files, Seal, System, Ocr, Scan). Each frame (apple/Mac, apple/iOS) makes one, adds its own message handlers and user
/// scripts to `configuration`, creates its WKWebView from it and calls `attach`.
@MainActor final class AppCore {
    let bridge = Bridge()
    let scheme = AppSchemeHandler()
    let places: Places
    let pickers: Pickers
    let files: FilesPlugin
    let system = SystemPlugin()
    let seal: SealPlugin
    let ocr = OcrPlugin()
    let scan = ScanPlugin()
    let configuration: WKWebViewConfiguration

    init() {
        #if os(macOS)
        let places = MacPlaces()
        let pickers = MacPickers()
        #else
        let places = IOSPlaces()
        let pickers = IOSPickers()
        #endif
        self.places = places
        self.pickers = pickers
        files = FilesPlugin(places: places, pickers: pickers)
        seal = SealPlugin(store: places.store, files: files)
        files.bridge = bridge
        bridge.register("Files", files)
        bridge.register("System", system)
        bridge.register("Seal", seal)
        bridge.register("Ocr", ocr)
        scan.bridge = bridge
        bridge.register("Scan", scan)
        scheme.route("_files") { [files] url in await files.readRoute(url) }
        scheme.route("_sealworks") { [seal] url in await seal.keyRoute(url) }
        configuration = WebHost.configuration(scheme: scheme, bridge: bridge)
        #if DEBUG
        DevHook.shared.install(on: configuration)
        #endif
    }

    func attach(_ webView: WKWebView) {
        bridge.webView = webView
        #if DEBUG
        DevHook.shared.webView = webView
        DevHook.shared.native = { [weak webView] cmd in
            switch cmd {
            case "snap":
                // the web view as an image, in the container's tmp (works while the window is on another space)
                let file = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("snap.png")
                webView?.takeSnapshot(with: nil) { image, error in
                    #if os(macOS)
                    let png = image.flatMap { NSBitmapImageRep(data: $0.tiffRepresentation ?? Data())?.representation(using: .png, properties: [:]) }
                    #else
                    let png = image?.pngData()
                    #endif
                    if let png { try? png.write(to: file) }
                    print("snap: \(png != nil ? file.path : "failed \(String(describing: error))")"); fflush(stdout)
                }
                return "snapping"
            case "url": return "\(webView?.url?.absoluteString ?? "nil") loading=\(webView?.isLoading ?? false) title=\(webView?.title ?? "")"
            default: return "unknown: \(cmd)"
            }
        }
        #endif
        WebHost.prepare(webView)
        webView.load(URLRequest(url: WebHost.startURL))
    }

    /// A document the system handed to the app (Finder, the Dock, "Open in", the share sheet, a drop).
    func open(_ url: URL) {
        #if os(macOS)
        guard let mac = places as? MacPlaces else { return }
        files.open(mac.adoptOpened(url))
        #else
        if let page = try? places.adoptFile(url, siblings: false) { files.open(page) }
        #endif
    }
}
