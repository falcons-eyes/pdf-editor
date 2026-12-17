import Foundation
import UniformTypeIdentifiers
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// System.info, the language, links, a native confirmation, and the default PDF app on the Mac (apple-desktop.js).
@MainActor final class SystemPlugin: BridgePlugin {
    static let links = [
        "privacy": "https://sealworks.falconoon.com/privacy/",
        "support": "https://sealworks.falconoon.com/support/",
        "repo": "https://github.com/falcons-eyes/pdf-editor",
    ]
    /// The page's language as the person last chose it (the frame reads it too).
    static var language: String {
        get {
            if let l = UserDefaults.standard.string(forKey: "lang"), l == "ko" || l == "en" { return l }
            return Locale.preferredLanguages.first?.hasPrefix("ko") == true ? "ko" : "en"
        }
        set { UserDefaults.standard.set(newValue, forKey: "lang") }
    }
    var onLanguage: ((String) -> Void)?

    func call(_ method: String, _ a: Args) async throws -> Any? {
        switch method {
        case "info":
            var info: [String: Any] = [
                "platform": Self.platform,
                "version": Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "",
                // "Sealworks", or "Sealworks Native" for the GitHub DMG (beside the Electron app): the page names the app with it
                "appName": Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String ?? "Sealworks",
                "lang": Self.language,
                "links": Self.links,
                "debug": Self.debug,
                // a document camera here (iPhone/iPad with VisionKit's scanner; the Mac's Continuity Camera): the page
                // gets desktop.scanPages only when this is true
                "scan": ScanPlugin.supported,
            ]
            #if os(macOS)
            if Self.defaultAppKind != nil { info["defaultApp"] = "mac" }
            #endif
            return info
        case "setLanguage":
            let l = try a.string("lang")
            guard l == "ko" || l == "en" else { throw BridgeError("EINVAL", "unsupported language: \(l)") }
            Self.language = l
            onLanguage?(l)
            return nil
        case "openExternal":
            let s = try a.string("url")
            // only web pages and mail: never a file, an app's own scheme or anything else a page could abuse
            guard let url = URL(string: s), let scheme = url.scheme?.lowercased(), ["https", "http", "mailto"].contains(scheme) else {
                throw BridgeError("EINVAL", "only web and mail links can be opened: \(s)")
            }
            #if os(macOS)
            NSWorkspace.shared.open(url)
            #else
            await UIApplication.shared.open(url)
            #endif
            return nil
        case "confirm":
            return ["ok": await confirm(title: try a.string("title"), message: a.optString("message") ?? "", ok: a.optString("ok") ?? "OK",
                                        cancel: a.optString("cancel") ?? "Cancel", destructive: a.bool("destructive"))]
        #if os(macOS)
        case "defaultAppCheck":
            return ["state": Self.defaultAppState()]
        case "defaultAppSet":
            guard let app = Self.defaultAppKind else { throw BridgeError("EPERM", "the default PDF app can only be set from /Applications or ~/Applications") }
            do { try await NSWorkspace.shared.setDefaultApplication(at: app, toOpen: .pdf) } catch { throw BridgeError("EIO", error.localizedDescription) }
            return nil
        #endif
        default:
            throw BridgeError("EINVAL", "unknown method System.\(method)")
        }
    }

    static var platform: String {
        #if os(macOS)
        "darwin"
        #else
        "ios"
        #endif
    }

    static var debug: Bool {
        #if DEBUG
        true
        #else
        false
        #endif
    }

    #if os(macOS)
    /// This app, when it may be offered as the default PDF app: an installed store build (in /Applications or
    /// ~/Applications, never a debug build), as desktop/src/defaultapp.js decides it for the Electron app.
    static var defaultAppKind: URL? {
        guard !debug else { return nil }
        let bundle = Bundle.main.bundleURL.resolvingSymlinksInPath()
        let dir = bundle.deletingLastPathComponent().path
        let realHome = getpwuid(getuid()).flatMap { String(validatingCString: $0.pointee.pw_dir) } ?? ""
        guard dir == "/Applications" || dir == realHome + "/Applications" else { return nil }
        return bundle
    }

    static func defaultAppState() -> String {
        guard let me = defaultAppKind else { return "unknown" }
        guard let handler = NSWorkspace.shared.urlForApplication(toOpen: .pdf) else { return "unknown" }
        return handler.resolvingSymlinksInPath().path == me.path ? "yes" : "no"
    }
    #endif

    private func confirm(title: String, message: String, ok: String, cancel: String, destructive: Bool) async -> Bool {
        #if os(macOS)
        let alert = NSAlert()
        alert.messageText = title
        alert.informativeText = message
        let okButton = alert.addButton(withTitle: ok)
        if destructive { okButton.hasDestructiveAction = true }
        alert.addButton(withTitle: cancel)
        if let w = NSApp.keyWindow ?? NSApp.mainWindow {
            return await withCheckedContinuation { c in alert.beginSheetModal(for: w) { c.resume(returning: $0 == .alertFirstButtonReturn) } }
        }
        return alert.runModal() == .alertFirstButtonReturn
        #else
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        var top = scene?.keyWindow?.rootViewController
        while let next = top?.presentedViewController { top = next }
        guard let from = top else { return false }
        return await withCheckedContinuation { c in
            let alert = UIAlertController(title: title, message: message, preferredStyle: .alert)
            alert.addAction(UIAlertAction(title: cancel, style: .cancel) { _ in c.resume(returning: false) })
            alert.addAction(UIAlertAction(title: ok, style: destructive ? .destructive : .default) { _ in c.resume(returning: true) })
            from.present(alert, animated: true)
        }
        #endif
    }
}
