import SwiftUI
import UIKit
import UniformTypeIdentifiers
import WebKit

/// The page in SwiftUI, full screen and under the bars. The web view itself is the Shell's (made once); this view only
/// holds it, so SwiftUI may rebuild it (size class changes, multitasking) without a second web view.
struct PageView: UIViewRepresentable {
    let shell: Shell

    func makeUIView(context: Context) -> UIView {
        let box = UIView()
        box.backgroundColor = .systemGroupedBackground
        let wv = shell.page()
        wv.removeFromSuperview()
        wv.frame = box.bounds
        wv.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        box.addSubview(wv)
        // iPad: a PDF dragged in from Files or another app opens it (the web view's own drop target is taken away:
        // the page ignores drops in its touch layout, and it would hide this one)
        box.addInteraction(UIDropInteraction(delegate: shell.frame))
        FrameDelegate.stripDrops(wv)
        return box
    }

    func updateUIView(_ v: UIView, context: Context) {}
}

/// The web view's delegates for the frame: the frame's messages from the shared mirror scripts, the page's alert()
/// and confirm(), navigation (the page never leaves app://; its content process is restarted if the system ends it),
/// the edge swipe back to the Library and PDFs dropped on the window.
@MainActor final class FrameDelegate: NSObject, WKScriptMessageHandler, WKUIDelegate, WKNavigationDelegate, UIGestureRecognizerDelegate, UIDropInteractionDelegate {
    static let messages = ["state", "scroll", "panel", "log", "menu", "dialog", "toast", "fileinput", "rail", "railthumb", "haptic"]
    private var shell: Shell { Shell.shared }
    private lazy var snap = UICanvasFeedbackGenerator(view: shell.page())

    // MARK: messages

    func userContentController(_ ucc: WKUserContentController, didReceive message: WKScriptMessage) {
        // only the app's own page, in its main frame
        guard message.frameInfo.isMainFrame, WebHost.isAppOrigin(message.frameInfo.securityOrigin), let json = message.body as? String else { return }
        switch message.name {
        case "state": shell.receive(json)
        case "panel": shell.receivePanel(json)
        case "log": shell.log(json)
        case "menu": shell.receiveMenu(json)
        case "dialog": shell.receiveDialog(json)
        case "fileinput": shell.fileAccept = (json, Date())
        case "toast": shell.receiveToasts(json)
        case "haptic":
            if json == "snap" { snap.alignmentOccurred(at: .zero) } else { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
        case "rail": shell.receiveRail(json)
        case "railthumb": shell.receiveRailThumb(json)
        default: break // scroll: the bars stay put on iOS
        }
    }

    // MARK: the edge swipe

    @objc func edgeSwipe(_ g: UIScreenEdgePanGestureRecognizer) {
        guard g.state == .ended, let v = g.view else { return }
        let far = g.translation(in: v).x > min(120, v.bounds.width / 4), quick = g.velocity(in: v).x > 500
        guard shell.inEditor, !shell.state.kiosk, far || quick, shell.dialog == nil else { return }
        shell.log("edge swipe: back to the library")
        shell.goHome()
    }

    // the page's own scrolling keeps going; the edge swipe only decides at its end
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool { true }

    // MARK: navigation

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard let url = action.request.url else { return .cancel }
        if url.scheme == WebHost.scheme, url.host == WebHost.host { return .allow }
        if url.scheme == "about" || url.scheme == "blob" || url.scheme == "data" { return action.targetFrame?.isMainFrame == true ? .cancel : .allow }
        // a link out of the app: the browser or Mail, never this web view
        // (a tap on a link or a new window only: a script moving the page never opens anything)
        if action.targetFrame?.isMainFrame != false, action.navigationType == .linkActivated || action.targetFrame == nil,
           ["https", "http", "mailto"].contains(url.scheme?.lowercased() ?? "") {
            await UIApplication.shared.open(url)
        }
        return .cancel
    }

    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, ["https", "http", "mailto"].contains(url.scheme?.lowercased() ?? "") { UIApplication.shared.open(url) }
        return nil
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        shell.error = nil
        Self.stripDrops(webView)
        #if DEBUG
        DevNavigation.shared.webView(webView, didFinish: navigation)
        #endif
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: any Error) {
        #if DEBUG
        DevNavigation.shared.webView(webView, didFailProvisionalNavigation: navigation, withError: error)
        #endif
        if (error as NSError).code == NSURLErrorCancelled { return }
        shell.error = error.localizedDescription
    }

    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: any Error) {
        #if DEBUG
        DevNavigation.shared.webView(webView, didFail: navigation, withError: error)
        #endif
    }

    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        #if DEBUG
        DevNavigation.shared.webViewWebContentProcessDidTerminate(webView)
        #endif
        shell.reload()
    }

    // MARK: the page's alert() and confirm()

    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async {
        await withCheckedContinuation { c in
            let a = UIAlertController(title: nil, message: message, preferredStyle: .alert)
            a.addAction(UIAlertAction(title: shell.w("확인", "OK"), style: .default) { _ in c.resume() })
            guard let top = Shell.topController() else { c.resume(); return }
            top.present(a, animated: true)
        }
    }

    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async -> Bool {
        await withCheckedContinuation { c in
            let a = UIAlertController(title: nil, message: message, preferredStyle: .alert)
            a.addAction(UIAlertAction(title: shell.w("취소", "Cancel"), style: .cancel) { _ in c.resume(returning: false) })
            a.addAction(UIAlertAction(title: shell.w("확인", "OK"), style: .default) { _ in c.resume(returning: true) })
            guard let top = Shell.topController() else { c.resume(returning: false); return }
            top.present(a, animated: true)
        }
    }

    // MARK: PDFs dropped on the window (iPad)

    /// WebKit's own drop target, which would take every drop over the page: the page has no use for drops in its touch
    /// layout (it ignores them when `mobile`), so the frame's drop target on the web view's holder gets them instead.
    static func stripDrops(_ root: UIView) {
        for i in root.interactions where i is UIDropInteraction { root.removeInteraction(i) }
        for v in root.subviews { stripDrops(v) }
    }

    func dropInteraction(_ i: UIDropInteraction, canHandle session: UIDropSession) -> Bool {
        !shell.state.kiosk && session.hasItemsConforming(toTypeIdentifiers: [UTType.pdf.identifier])
    }

    func dropInteraction(_ i: UIDropInteraction, sessionDidUpdate session: UIDropSession) -> UIDropProposal {
        UIDropProposal(operation: shell.dialog == nil ? .copy : .forbidden)
    }

    func dropInteraction(_ i: UIDropInteraction, performDrop session: UIDropSession) {
        // the page holds one document: the first PDF
        guard let item = session.items.first(where: { $0.itemProvider.hasItemConformingToTypeIdentifier(UTType.pdf.identifier) }) else { return }
        item.itemProvider.loadInPlaceFileRepresentation(forTypeIdentifier: UTType.pdf.identifier) { url, inPlace, _ in
            // a file opened in place (Files) is the document itself; otherwise a copy the system deletes after this call
            guard let url, let keep = inPlace ? url : Shell.keepCopy(of: url) else { return }
            Task { @MainActor in Shell.shared.openDocument(keep) }
        }
    }
}
