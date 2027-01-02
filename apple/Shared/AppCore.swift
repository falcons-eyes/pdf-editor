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
            #if os(macOS)
            case "winsnap":
                // the app's own front window as the window server draws it (glass, toolbar, sheets), in the container's
                // tmp: an app may picture its own windows, so a test script needs no screen recording permission
                typealias Grab = @convention(c) (CGRect, UInt32, UInt32, UInt32) -> Unmanaged<CGImage>?
                guard let w = webView?.window, let f = dlsym(UnsafeMutableRawPointer(bitPattern: -2), "CGWindowListCreateImage"),
                      let cg = unsafeBitCast(f, to: Grab.self)(.null, 1 << 3, UInt32((w.attachedSheet ?? w).windowNumber), 1)?.takeRetainedValue() else { return "no window picture" }
                let file = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("winsnap.png")
                try? NSBitmapImageRep(cgImage: cg).representation(using: .png, properties: [:])?.write(to: file)
                return "\(file.path) \(cg.width)x\(cg.height)"
            case let c where c.hasPrefix("key "):
                // ⌘ + a key, as the menu bar gets it
                let k = String(c.dropFirst(4))
                guard let w = webView?.window, let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command, timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: w.windowNumber, context: nil, characters: k, charactersIgnoringModifiers: k, isARepeat: false, keyCode: 0) else { return "no event" }
                return "taken: \(NSApp.mainMenu?.performKeyEquivalent(with: e) ?? false)"
            case let c where c == "menus" || c.hasPrefix("menu "):
                // the menu bar as text (a dimmed item in brackets), or one item chosen by its title: works with the screen locked
                @MainActor func items(_ m: NSMenu) -> [NSMenuItem] { m.delegate?.menuNeedsUpdate?(m); m.update(); return m.items.flatMap { [$0] + ($0.submenu.map(items) ?? []) } }
                let all = NSApp.mainMenu.map(items) ?? []
                if c == "menus" {
                    return all.filter { !$0.isSeparatorItem }.map { i in
                        let key = i.keyEquivalent.isEmpty ? "" : " <\(i.keyEquivalentModifierMask.contains(.option) ? "⌥" : "")\(i.keyEquivalentModifierMask.contains(.shift) ? "⇧" : "")⌘\(i.keyEquivalent)>"
                        let t = (i.state == .on ? "✓" : "") + i.title + key
                        return i.submenu != nil ? "\n\(t):" : i.isEnabled ? t : "[\(t)]"
                    }.joined(separator: " · ")
                }
                guard let i = all.first(where: { $0.title == String(c.dropFirst(5)) }), let m = i.menu else { return "no such item" }
                guard i.isEnabled else { return "dimmed" }
                m.performActionForItem(at: m.index(of: i)); return "chosen"
            #endif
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
