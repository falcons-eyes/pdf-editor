import AppKit
import Observation
import SwiftUI
import UniformTypeIdentifiers
import WebKit

/// What the native frame needs to know about the page. The page posts it (as JSON) whenever it changes.
struct PageState: Codable, Equatable {
    struct Mode: Codable, Equatable, Identifiable { var id: String; var label: String }
    struct DoneItem: Codable, Equatable { var label: String; var disabled: Bool }
    var view = "loading"
    var title = "Sealworks"
    var subtitle = ""
    var mode = "sign"
    var modes: [Mode] = []
    var doneLabel = "완료"
    var doneDisabled = true
    var doneItems: [DoneItem] = []
    var openLabel = "열기"
    var homeLabel = "보관함"
    var undoLabel = "실행 취소"
    var redoLabel = "다시 실행"
    var canUndo = false
    var canRedo = false
    var zoom = ""
    // the page's status line (`<footer class="status">`), drawn natively by StatusBar
    struct Lang: Codable, Equatable, Identifiable { var id: String; var label: String; var on: Bool }
    var stPage = ""
    var stItems = ""
    var stInstall = ""
    var langs: [Lang] = []
    var langLabel = "언어"
    var aboutLabel = ""
    var privateLabel = ""
    var privateTip = ""
}

extension PageState {
    /// The page's snapshot over the defaults. Synthesized Decodable throws on any missing key, so a key the frame knows
    /// and the shared core.js doesn't send (yet) would drop every update; here it keeps its default instead. A value of
    /// the wrong type still throws.
    static func lenient(from data: Data) throws -> PageState {
        var merged = try JSONSerialization.jsonObject(with: JSONEncoder().encode(PageState())) as? [String: Any] ?? [:]
        guard let page = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw DecodingError.typeMismatch([String: Any].self, .init(codingPath: [], debugDescription: "state is not an object"))
        }
        merged.merge(page.filter { !($0.value is NSNull) }) { _, sent in sent }
        return try JSONDecoder().decode(PageState.self, from: JSONSerialization.data(withJSONObject: merged))
    }
}

/// The seam: native controls call into the page with evaluateJavaScript; the page reports its state back
/// through one message handler. Everything about documents stays in the web engine.
@MainActor @Observable
final class Shell {
    static let shared = Shell()

    var state = PageState()
    var panel: [PanelNode] = []
    var inspectorShown = true
    var dialog: DialogMirror?
    var toasts: [ToastMirror] = []
    var error: String?
    @ObservationIgnored let server = DevServer()
    @ObservationIgnored weak var webView: WKWebView?
    @ObservationIgnored var topInset: CGFloat = 52
    @ObservationIgnored var menuFromToolbar = false
    @ObservationIgnored var autoPicked = false
    /// The `accept` of the page's `<input type=file>` that was just clicked: WebKit's open panel request doesn't carry it.
    @ObservationIgnored var fileAccept: (accept: String, at: Date)?

    var inEditor: Bool { state.view == "editor" }

    // MARK: page → native
    func receive(_ json: String) {
        let s: PageState
        do { s = try PageState.lenient(from: Data(json.utf8)) } catch {
            print("state: undecodable (\(error)) \(json.prefix(200))"); fflush(stdout); return
        }
        if s != state {
            if s.view != state.view || s.mode != state.mode || s.title != state.title {
                print("page: view=\(s.view) mode=\(s.mode) title=\(s.title) done=\(s.doneItems.map(\.label))") // spike log
                fflush(stdout)
            }
            state = s
        }
    }

    // MARK: native → page
    func run(_ js: String) {
        webView?.evaluateJavaScript(js) { _, err in if let err { NSLog("js error: \(err) in \(js)") } }
    }

    /// The hidden web buttons keep their full click behavior (side panel, focus, menus), so the frame just presses them.
    func press(_ selector: String) {
        run("document.querySelector(\(jsString(selector)))?.click()")
    }

    func setMode(_ mode: String) {
        guard mode != state.mode else { return }
        state.mode = mode // optimistic, so the segmented control doesn't bounce while the page catches up
        press("#mode-switch [data-mode-btn='\(mode)']")
    }

    func goHome() { run("window.__pdfe.showHome(); void 0") }
    func undo() { press("#btn-undo") }
    func redo() { press("#btn-redo") }
    func zoomIn() { press("#btn-zoom-in") }
    func zoomOut() { press("#btn-zoom-out") }
    func fitWidth() { press("#btn-fit-w") }
    /// 완료: the page's own menu (`#btn-done` → openMenu), shown as a native NSMenu by the menu mirror
    /// (Overlays.swift), placed under the toolbar button instead of the page's hidden one.
    func showDoneMenu() {
        menuFromToolbar = true
        press("#btn-done")
    }

    /// The status line's language links and 정보 button: the page's own (hidden) ones are pressed.
    func setLanguage(_ id: String) { press("#lang-sw button[lang='\(id)']") }
    func showAbout() { press("#btn-about") }

    func openExample() { run("void window.__pdfe.loadExample('freelance')") }

    func setTopInset(_ top: CGFloat) {
        topInset = top
        run("document.documentElement.style.setProperty('--native-top', '\(Int(top.rounded()))px')")
    }

    /// 열기: a real NSOpenPanel. The chosen file is copied into the spike's temp home and handed to the page the same
    /// way the Electron app hands over a Finder "Open With" (desktop.onOpenFile → the dev server's __shimOpenFile).
    func openPanel() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.pdf]
        panel.allowsMultipleSelection = false
        panel.prompt = state.openLabel
        present(panel) { ok in if ok, let src = panel.url { self.openPicked(src) } }
    }

    private func openPicked(_ src: URL) {
        let dst = server.documents.appendingPathComponent(src.lastPathComponent)
        try? FileManager.default.removeItem(at: dst)
        do { try FileManager.default.copyItem(at: src, to: dst) } catch { NSSound.beep(); return }
        webView?.callAsyncJavaScript("window.__shimOpenFile?.(p)", arguments: ["p": "~/Documents/\(src.lastPathComponent)"], in: nil, in: .page) { _ in }
    }

    // MARK: lifecycle
    func boot() async {
        do {
            let url = try await server.start()
            webView?.load(URLRequest(url: url))
        } catch {
            self.error = error.localizedDescription
        }
    }

    /// The frame's adapter for the shared mirror scripts (web/native-frame/README.md) and the CSS that hides the desktop
    /// layout's own chrome. Runs before core.js, panel.js and overlays.js.
    func injectedScript() -> String {
        """
        (() => {
          const css = document.createElement("style");
          css.id = "native-shell-css";
          css.textContent = `\(Self.css)`;
          document.head.append(css);
          document.documentElement.classList.add("native-shell");
          document.documentElement.style.setProperty("--native-top", "\(Int(topInset))px");
          // page → native: every handler but pick takes a string
          window.__nativePost = (n, v) => window.webkit.messageHandlers[n]?.postMessage(typeof v === "string" ? v : JSON.stringify(v));
          // the page's pickers: the system's open panel answers what desktop.dialog.open answers
          window.__nativePick = async (x) => (await window.webkit.messageHandlers.pick.postMessage(x)) ?? null;
          window.__frameConfig = { mirror: \(Self.mirroredDialogs) };
          // spike log: what the dev shim's desktop/shell stand-ins were asked to do (openPath, showItemInFolder, …)
          const shimLog = (window.__shimLog ||= []);
          shimLog.push = (...a) => { for (const x of a) __nativePost("log", "shim: " + JSON.stringify(x)); return Array.prototype.push.apply(shimLog, a); };
        })();
        """
    }

    /// The shared mirror scripts, read from the checkout at launch (SwiftPM resources can't reach outside the package).
    func frameScripts() -> [String] {
        ["core.js", "panel.js", "overlays.js"].compactMap { name in
            let url = server.repoRoot.appendingPathComponent("web/native-frame/\(name)")
            do { return try String(contentsOf: url, encoding: .utf8) } catch {
                self.error = "Can't read \(url.path): \(error.localizedDescription)"
                return nil
            }
        }
    }

    /// Hide the page's own chrome (title bar, phone mode bar) and let the document start below the native toolbar
    /// while still scrolling up underneath it.
    static let css = """
    html.native-shell .titlebar { visibility: hidden !important; height: 0 !important; min-height: 0 !important; padding: 0 !important; border: 0 !important; overflow: hidden !important; }
    html.native-shell #mode-bar { display: none !important; }
    /* the status line is drawn natively (StatusBar): the page's footer stays in the DOM, so its buttons still work, but takes no room */
    html.native-shell { --status-h: 0px !important; }
    html.native-shell #app { grid-template-rows: 0 minmax(0, 1fr) 0 !important; }
    html.native-shell .status { display: none !important; }
    html.native-shell .pages { padding-top: calc(20px + var(--native-top)) !important; padding-bottom: 120px !important; }
    html.native-shell .stage .sample-bar { top: calc(12px + var(--native-top)) !important; }
    html.native-shell .rail { padding-top: calc(10px + var(--native-top)) !important; }
    html.native-shell .side { padding-top: var(--native-top) !important; }
    html.native-shell .home-main { padding-top: calc(24px + var(--native-top)) !important; }

    /* the editor's side panel is drawn natively (Panel.swift): the web one keeps working, laid out off screen */
    html.native-shell .main, html.native-shell .main.no-side { grid-template-columns: var(--rail-w) minmax(0, 1fr) 0 !important; }
    html.native-shell .main.no-rail, html.native-shell .main.no-rail.no-side { grid-template-columns: 0 minmax(0, 1fr) 0 !important; }
    html.native-shell #ed-side { display: block !important; position: fixed !important; left: -12000px !important; top: 0 !important;
      width: 300px !important; height: 100vh !important; padding-top: 0 !important; }

    /* system look: macOS fonts and colors (WebKit's -apple-system-* keywords follow light/dark, accent and contrast settings) */
    html.native-shell {
      --font-ui: -apple-system, "Apple SD Gothic Neo", system-ui, sans-serif !important;
      --font-num: ui-monospace, "SF Mono", Menlo, monospace !important;
      --fg: -apple-system-label !important; --muted: -apple-system-secondary-label !important; --faint: -apple-system-tertiary-label !important;
      --line: -apple-system-separator !important; --line-strong: -apple-system-grid !important;
      --accent: -apple-system-control-accent !important; --focus: -apple-system-control-accent !important; --accent-fg: #fff !important;
      --accent-soft: color-mix(in srgb, -apple-system-control-accent 14%, transparent) !important;
      --surface: -apple-system-control-background !important; --panel: color-mix(in srgb, -apple-system-label 4%, transparent) !important;
      --native-under: light-dark(#e6e6e8, #1f1f21); --native-window: light-dark(#f5f5f5, #2b2b2d);
      --bg: var(--native-under) !important;
      --radius: 6px !important;
    }
    html.native-shell, html.native-shell body, html.native-shell #app { background: transparent !important; }
    /* the window's sidebar material shows through the page rail and the home side panel (WKWebView drawsBackground = NO) */
    html.native-shell .rail, html.native-shell #home-side { background: transparent !important; border-color: -apple-system-separator !important; }
    html.native-shell .stage, html.native-shell .home-main { background: var(--native-under) !important; }
    html.native-shell [data-view="home"] .home-main { background: var(--native-window) !important; }
    html.native-shell .btn { border-radius: 6px !important; }
    html.native-shell .btn.primary { background: -apple-system-control-accent !important; color: #fff !important; }
    """

    func jsString(_ s: String) -> String {
        let data = try! JSONSerialization.data(withJSONObject: [s])
        return String(String(data: data, encoding: .utf8)!.dropFirst().dropLast())
    }
}

/// WKWebView in SwiftUI. (macOS 26 also has SwiftUI's own `WebView`/`WebPage`; this spike uses WKWebView because it
/// needs a user script and a message handler, which is the shape the real app would use too.)
struct PageView: NSViewRepresentable {
    let shell: Shell

    func makeCoordinator() -> Coordinator { Coordinator(shell) }

    func makeNSView(context: Context) -> WKWebView {
        let cfg = WKWebViewConfiguration()
        let ucc = WKUserContentController()
        // the page follows navigator.language until a language is chosen in it; start the spike in Korean (`-lang en` to switch).
        // (A real native frame would hand the OS language to the page through its bridge instead.)
        let lang = UserDefaults.standard.string(forKey: "lang") ?? "ko"
        ucc.addUserScript(WKUserScript(source: "Object.defineProperty(navigator, 'language', { get: () => '\(lang)' })", injectionTime: .atDocumentStart, forMainFrameOnly: true))
        ucc.addUserScript(WKUserScript(source: shell.injectedScript(), injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        // the shared mirror scripts (web/native-frame/), after the adapter above
        for src in shell.frameScripts() { ucc.addUserScript(WKUserScript(source: src, injectionTime: .atDocumentEnd, forMainFrameOnly: true)) }
        // spike log: does this WebKit know the system color keywords the CSS above relies on?
        ucc.addUserScript(WKUserScript(source: "setTimeout(() => window.webkit.messageHandlers.log.postMessage('css: ' + ['-apple-system-label','-apple-system-secondary-label','-apple-system-separator','-apple-system-grid','-apple-system-control-accent','-apple-system-control-background','-apple-system-under-page-background','-apple-system-window-background'].map((k) => k + '=' + CSS.supports('color', k)).join(' ')), 1500)", injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        ucc.add(context.coordinator, name: "state")
        ucc.add(context.coordinator, name: "scroll")
        ucc.add(context.coordinator, name: "panel")
        ucc.add(context.coordinator, name: "log")
        ucc.add(context.coordinator, name: "menu")
        ucc.add(context.coordinator, name: "dialog")
        ucc.add(context.coordinator, name: "toast")
        ucc.add(context.coordinator, name: "fileinput")
        ucc.addScriptMessageHandler(PickHandler(), contentWorld: .page, name: "pick")
        cfg.userContentController = ucc
        cfg.websiteDataStore = .nonPersistent() // throwaway: nothing kept between runs
        let wv = WKWebView(frame: .zero, configuration: cfg)
        wv.isInspectable = true
        // spike-only (private key): keep painting while the window is on another Space, so it can be captured for screenshots
        let sel = NSSelectorFromString("_setWindowOcclusionDetectionEnabled:")
        if let m = class_getInstanceMethod(WKWebView.self, sel) {
            typealias Setter = @convention(c) (AnyObject, Selector, Bool) -> Void
            unsafeBitCast(method_getImplementation(m), to: Setter.self)(wv, sel, false)
        }
        wv.underPageBackgroundColor = .clear
        // transparent web view: the window's material shows wherever the page leaves its background clear (the rail)
        let dbSel = NSSelectorFromString("_setDrawsBackground:")
        if let m = class_getInstanceMethod(WKWebView.self, dbSel) {
            typealias Setter = @convention(c) (AnyObject, Selector, Bool) -> Void
            unsafeBitCast(method_getImplementation(m), to: Setter.self)(wv, dbSel, false)
        }
        wv.uiDelegate = context.coordinator
        shell.webView = wv
        return wv
    }

    func updateNSView(_ nsView: WKWebView, context: Context) {}

    final class Coordinator: NSObject, WKScriptMessageHandler, WKUIDelegate {
        let shell: Shell
        init(_ shell: Shell) { self.shell = shell }

        func userContentController(_ ucc: WKUserContentController, didReceive message: WKScriptMessage) {
            guard let json = message.body as? String else { return }
            MainActor.assumeIsolated {
                switch message.name {
                case "panel": shell.receivePanel(json)
                case "log": print(json); fflush(stdout)
                case "menu": shell.receiveMenu(json)
                case "dialog": shell.receiveDialog(json)
                case "fileinput": shell.fileAccept = (json, Date())
                case "toast": shell.receiveToasts(json)
                case "scroll": break // the desktop frame keeps its toolbar while scrolling
                default: shell.receive(json)
                }
            }
        }

        // the page's confirm()/alert() become native alerts
        func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async {
            let a = NSAlert(); a.messageText = message; a.runModal()
        }
        func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async -> Bool {
            let a = NSAlert(); a.messageText = message; a.addButton(withTitle: "확인"); a.addButton(withTitle: "취소")
            return a.runModal() == .alertFirstButtonReturn
        }
        // the page's <input type=file> (a certificate, a CSV, …): the same window-attached panel, limited to the input's
        // accept list, which the page script handed over when the input was clicked
        func webView(_ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters, initiatedByFrame frame: WKFrameInfo) async -> [URL]? {
            let p = NSOpenPanel()
            p.allowsMultipleSelection = parameters.allowsMultipleSelection
            p.canChooseDirectories = parameters.allowsDirectories
            if let a = shell.fileAccept, Date().timeIntervalSince(a.at) < 3 {
                let types = Shell.contentTypes(accept: a.accept)
                if !types.isEmpty { p.allowedContentTypes = types }
                print("pick: input accept=\(a.accept) → \(types.map(\.identifier))"); fflush(stdout) // spike log
            }
            shell.fileAccept = nil
            p.prompt = "열기"
            return await withCheckedContinuation { c in shell.present(p) { ok in c.resume(returning: ok ? p.urls : nil) } }
        }
    }
}
