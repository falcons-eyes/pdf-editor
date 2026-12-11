import Foundation
import WebKit

/// An error the page sees as `Error("CODE: message")` with `.code`, the desktop preload's convention
/// (`ENOENT` really missing, `EPERM` needs permission, `EINVAL`, `ECANCELED`, OCR's `unavailable | models | failed`).
struct BridgeError: Error, CustomStringConvertible {
    let code: String
    let message: String
    init(_ code: String, _ message: String) { self.code = code; self.message = message }
    var description: String { "\(code): \(message)" }

    /// Foundation's errors in the page's words: a missing file is ENOENT, a sandbox refusal EPERM.
    static func from(_ error: Error, path: String = "") -> BridgeError {
        if let e = error as? BridgeError { return e }
        let ns = error as NSError
        let what = path.isEmpty ? ns.localizedDescription : path
        if ns.domain == NSCocoaErrorDomain {
            switch ns.code {
            case NSFileNoSuchFileError, NSFileReadNoSuchFileError: return BridgeError("ENOENT", "no such file or directory: \(what)")
            case NSFileReadNoPermissionError, NSFileWriteNoPermissionError: return BridgeError("EPERM", "operation not permitted: \(what)")
            case NSFileWriteFileExistsError: return BridgeError("EEXIST", "file already exists: \(what)")
            case NSFileWriteOutOfSpaceError: return BridgeError("ENOSPC", "no space left on device: \(what)")
            case NSFileWriteVolumeReadOnlyError: return BridgeError("EROFS", "read-only file system: \(what)")
            default: break
            }
        }
        if ns.domain == NSPOSIXErrorDomain, let code = POSIXErrorCode(rawValue: Int32(ns.code)) {
            switch code {
            case .ENOENT: return BridgeError("ENOENT", "no such file or directory: \(what)")
            case .EPERM, .EACCES: return BridgeError("EPERM", "operation not permitted: \(what)")
            case .EEXIST: return BridgeError("EEXIST", "file already exists: \(what)")
            case .ENOTDIR: return BridgeError("ENOTDIR", "not a directory: \(what)")
            case .EISDIR: return BridgeError("EISDIR", "is a directory: \(what)")
            case .ENOTEMPTY: return BridgeError("ENOTEMPTY", "directory not empty: \(what)")
            case .ENOSPC: return BridgeError("ENOSPC", "no space left on device: \(what)")
            default: break
            }
        }
        if let underlying = ns.userInfo[NSUnderlyingErrorKey] as? Error { return from(underlying, path: path) }
        return BridgeError("EIO", "\(ns.localizedDescription) \(what)".trimmingCharacters(in: .whitespaces))
    }
}

/// The arguments of one page call, read leniently: a missing or mistyped argument is EINVAL, never a crash.
struct Args {
    let raw: [String: Any]
    func string(_ k: String) throws -> String {
        guard let v = raw[k] as? String, !v.isEmpty else { throw BridgeError("EINVAL", "\(k) is required") }
        return v
    }
    func optString(_ k: String) -> String? { (raw[k] as? String).flatMap { $0.isEmpty ? nil : $0 } }
    func bool(_ k: String) -> Bool { (raw[k] as? Bool) ?? ((raw[k] as? NSNumber)?.boolValue ?? false) }
    func strings(_ k: String) -> [String] { (raw[k] as? [Any])?.compactMap { $0 as? String } ?? [] }
    func data(_ k: String) throws -> Data {
        guard let s = raw[k] as? String, let d = Data(base64Encoded: s) else { throw BridgeError("EINVAL", "\(k) must be base64") }
        return d
    }
}

/// One group of native calls the page makes (`Files`, `Seal`, `System`, `Ocr`: Android's plugin names).
@MainActor protocol BridgePlugin: AnyObject {
    func call(_ method: String, _ args: Args) async throws -> Any?
}

/// The page's way into Swift: `webkit.messageHandlers.sw.postMessage({ plugin, method, args })` answers with a promise.
/// Only the app's own page reaches it: every call is checked against the frame that made it (the main frame, at the
/// app's own origin).
@MainActor final class Bridge: NSObject, WKScriptMessageHandlerWithReply {
    static let name = "sw"
    private var plugins: [String: BridgePlugin] = [:]
    weak var webView: WKWebView?

    func register(_ name: String, _ plugin: BridgePlugin) { plugins[name] = plugin }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) async -> (Any?, String?) {
        guard message.frameInfo.isMainFrame, WebHost.isAppOrigin(message.frameInfo.securityOrigin) else {
            return (nil, "EPERM: untrusted caller")
        }
        guard let body = message.body as? [String: Any], let pluginName = body["plugin"] as? String,
              let method = body["method"] as? String else { return (nil, "EINVAL: malformed call") }
        guard let plugin = plugins[pluginName] else { return (nil, "EINVAL: unknown plugin \(pluginName)") }
        do {
            let value = try await plugin.call(method, Args(raw: body["args"] as? [String: Any] ?? [:]))
            return (value ?? NSNull(), nil)
        } catch {
            return (nil, BridgeError.from(error).description)
        }
    }

    /// Native → page: `window.__swEvent(name, data)` (apple-desktop.js dispatches it).
    func emit(_ name: String, _ data: [String: Any] = [:]) {
        webView?.callAsyncJavaScript("window.__swEvent?.(name, data)", arguments: ["name": name, "data": data], in: nil, in: .page) { _ in }
    }
}
