import Foundation
import UniformTypeIdentifiers
import WebKit

/// The page's home inside the app: `app://sealworks/`, served from the bundle's `www` folder (apple/scripts/build-www.mjs)
/// by `AppSchemeHandler`. One stable origin, so the page's storage persists and its workers load from the app; nothing
/// is fetched from the network (the CSP in the page says so too).
enum WebHost {
    static let scheme = "app"
    static let host = "sealworks"
    static let startURL = URL(string: "app://sealworks/index.html")!

    @MainActor static func isAppOrigin(_ origin: WKSecurityOrigin) -> Bool { origin.protocol == scheme && origin.host == host }

    /// The page and the app's bridge. The frame adds its own message handlers and user scripts to the result.
    @MainActor static func configuration(scheme handler: AppSchemeHandler, bridge: Bridge) -> WKWebViewConfiguration {
        let config = WKWebViewConfiguration()
        config.setURLSchemeHandler(handler, forURLScheme: scheme)
        config.websiteDataStore = .default()
        config.userContentController.addScriptMessageHandler(bridge, contentWorld: .page, name: Bridge.name)
        config.preferences.isElementFullscreenEnabled = true
        config.preferences.javaScriptCanOpenWindowsAutomatically = false
        #if os(iOS)
        config.allowsInlineMediaPlayback = true
        config.dataDetectorTypes = []
        #endif
        return config
    }

    @MainActor static func prepare(_ webView: WKWebView) {
        #if DEBUG
        webView.isInspectable = true
        if webView.navigationDelegate == nil { webView.navigationDelegate = DevNavigation.shared }
        #endif
        webView.allowsBackForwardNavigationGestures = false
    }
}

/// Serves the bundled page, and two private routes the page's scripts use:
/// - `/_files/read?path=<page path>`: a file's bytes (apple-desktop.js's readFile), without base64 in a message
/// - `/_sealworks/<op>?…`: the seal's native key store (the seal worker's synchronous requests, mobile/src/seal)
@MainActor final class AppSchemeHandler: NSObject, WKURLSchemeHandler {
    typealias Route = (URL) async -> (status: Int, body: Data, type: String)
    private let root: URL
    private var routes: [String: Route] = [:]
    private var live = Set<ObjectIdentifier>()

    init(root: URL = Bundle.main.resourceURL!.appendingPathComponent("www", isDirectory: true)) {
        self.root = root.standardizedFileURL
    }

    /// A private route by its first path segment ("_files", "_sealworks").
    func route(_ prefix: String, _ handler: @escaping Route) { routes[prefix] = handler }

    func webView(_ webView: WKWebView, start task: any WKURLSchemeTask) {
        let id = ObjectIdentifier(task)
        live.insert(id)
        guard let url = task.request.url, url.host == WebHost.host else {
            finish(task, id, 404, Data("ENOENT: not found".utf8), "text/plain")
            return
        }
        let parts = url.path.split(separator: "/", omittingEmptySubsequences: true)
        if let first = parts.first, first.hasPrefix("_"), let route = routes[String(first)] {
            Task { @MainActor in
                let r = await route(url)
                self.finish(task, id, r.status, r.body, r.type)
            }
            return
        }
        // a file of the page: inside www, never above it
        let rel = parts.map(String.init).joined(separator: "/")
        let file = root.appendingPathComponent(rel.isEmpty ? "index.html" : rel).standardizedFileURL
        guard file.path.hasPrefix(root.path + "/"), let data = try? Data(contentsOf: file) else {
            finish(task, id, 404, Data("ENOENT: not found".utf8), "text/plain")
            return
        }
        finish(task, id, 200, data, Self.mime(file.pathExtension))
    }

    func webView(_ webView: WKWebView, stop task: any WKURLSchemeTask) {
        live.remove(ObjectIdentifier(task))
    }

    private func finish(_ task: any WKURLSchemeTask, _ id: ObjectIdentifier, _ status: Int, _ body: Data, _ type: String) {
        guard live.remove(id) != nil, let url = task.request.url else { return }
        let headers = [
            "Content-Type": type,
            "Content-Length": String(body.count),
            "Cache-Control": "no-store",
            "X-Content-Type-Options": "nosniff",
        ]
        let response = HTTPURLResponse(url: url, statusCode: status, httpVersion: "HTTP/1.1", headerFields: headers)!
        task.didReceive(response)
        task.didReceive(body)
        task.didFinish()
    }

    static func mime(_ ext: String) -> String {
        switch ext.lowercased() {
        case "html": return "text/html; charset=utf-8"
        case "js", "mjs": return "text/javascript; charset=utf-8"
        case "css": return "text/css; charset=utf-8"
        case "json": return "application/json; charset=utf-8"
        case "txt", "md": return "text/plain; charset=utf-8"
        case "svg": return "image/svg+xml"
        case "woff2": return "font/woff2"
        case "woff": return "font/woff"
        case "wasm": return "application/wasm"
        default: return UTType(filenameExtension: ext)?.preferredMIMEType ?? "application/octet-stream"
        }
    }

    /// A route's error answer: the bridge's "CODE: message" text, with a status the page can tell apart.
    static func failure(_ error: Error, path: String = "") -> (status: Int, body: Data, type: String) {
        let e = BridgeError.from(error, path: path)
        let status = e.code == "ENOENT" ? 404 : e.code == "EPERM" ? 403 : 400
        return (status, Data(e.description.utf8), "text/plain; charset=utf-8")
    }
}

#if DEBUG
/// Debug builds: navigation failures on stdout.
@MainActor final class DevNavigation: NSObject, WKNavigationDelegate {
    static let shared = DevNavigation()
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) { print("nav-fail: \(error)"); fflush(stdout) }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) { print("nav-fail: \(error)"); fflush(stdout) }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { print("nav: finished \(webView.url?.absoluteString ?? "")"); fflush(stdout) }
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) { print("nav: web content process terminated"); fflush(stdout) }
}
#endif
