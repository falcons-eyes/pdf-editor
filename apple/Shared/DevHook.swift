#if DEBUG
import Foundation
import WebKit

/// Debug builds only: the page's console and errors on stdout, and a way for a test script to run page JS.
/// A script writes JS to `<container tmp>/eval.js` (NSTemporaryDirectory() inside the app) and posts the Darwin
/// notification `com.falconoon.sealworks.dev.eval`; the app runs it as an async function body and prints
/// `eval: <JSON result>` (or `eval-error: …`). Lines that start with `//native ` go to `DevHook.native` instead.
@MainActor final class DevHook: NSObject, WKScriptMessageHandler {
    static let shared = DevHook()
    weak var webView: WKWebView?
    var native: ((String) -> String)?

    static let consoleScript = #"""
    (() => {
      const post = (level, args) => { try { webkit.messageHandlers.devlog.postMessage(level + ": " + args.map((a) => {
        if (a instanceof Error) return a.stack || String(a);
        if (typeof a === "object") { try { return JSON.stringify(a); } catch { return String(a); } }
        return String(a); }).join(" ")); } catch {} };
      for (const level of ["log", "info", "warn", "error", "debug"]) {
        const orig = console[level].bind(console);
        console[level] = (...a) => { post(level, a); orig(...a); };
      }
      addEventListener("error", (e) => post("page-error", [e.message + " @" + e.filename + ":" + e.lineno]));
      addEventListener("unhandledrejection", (e) => post("rejection", [e.reason]));
    })();
    """#

    func install(on config: WKWebViewConfiguration) {
        config.userContentController.add(self, contentWorld: .page, name: "devlog")
        config.userContentController.addUserScript(WKUserScript(source: Self.consoleScript, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .page))
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        let name = "\(Bundle.main.bundleIdentifier ?? "app").eval" as CFString
        CFNotificationCenterAddObserver(center, Unmanaged.passUnretained(self).toOpaque(), { _, _, _, _, _ in
            Task { @MainActor in DevHook.shared.runEval() }
        }, name, nil, .deliverImmediately)
        print("devhook: write \(NSTemporaryDirectory())eval.js, then notify \(name)")
        fflush(stdout)
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        print("page \(message.body)")
        fflush(stdout)
    }

    private func runEval() {
        let file = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("eval.js")
        guard let js = try? String(contentsOf: file, encoding: .utf8) else { print("eval-error: no eval.js"); return }
        if js.hasPrefix("//native ") {
            print("eval: \(native?(String(js.dropFirst(9)).trimmingCharacters(in: .whitespacesAndNewlines)) ?? "no native hook")")
            fflush(stdout)
            return
        }
        webView?.callAsyncJavaScript(js, arguments: [:], in: nil, in: .page) { result in
            switch result {
            case .success(let v):
                let text = (try? JSONSerialization.data(withJSONObject: v, options: [.fragmentsAllowed])).flatMap { String(data: $0, encoding: .utf8) } ?? String(describing: v)
                print("eval: \(text)")
            case .failure(let e): print("eval-error: \(e)")
            }
            fflush(stdout)
        }
    }
}
#endif
