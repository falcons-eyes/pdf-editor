import AppKit
import Observation
import SwiftUI
import UniformTypeIdentifiers
import WebKit

/// What the native frame needs to know about the page: the shared core.js snapshot (web/native-frame), posted as JSON
/// whenever it changes. Only the keys the Mac frame draws; the rest of the snapshot is ignored.
struct PageState: Codable, Equatable {
    struct Mode: Codable, Equatable, Identifiable { var id: String; var label: String }
    var view = "loading"
    var title = "Sealworks"
    var subtitle = ""
    var mode = "sign"
    var modes: [Mode] = []
    var doneLabel = ""
    var doneDisabled = true
    var openLabel = ""
    var homeLabel = ""
    var undoLabel = ""
    var redoLabel = ""
    var canUndo = false
    var canRedo = false
    var zoom = ""
    var railTip = ""
    // the page's status line (`<footer class="status">`), drawn natively by StatusBar
    struct Lang: Codable, Equatable, Identifiable { var id: String; var label: String; var on: Bool }
    var stPage = ""
    var stItems = ""
    var stInstall = ""
    var langs: [Lang] = []
    var langLabel = ""
    var aboutLabel = ""
    var privateLabel = ""
    var privateTip = ""
    /// sign here mode (`html.ks-on`): no scanning into the document then
    var kiosk = false
    /// a dialog of the page's own is open (one the frame doesn't mirror): the floating buttons would lie on it
    var modal = false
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

/// The seam between the native frame and the page. The page (served by AppCore at app://sealworks/) runs unchanged;
/// the shared mirror scripts (web/native-frame) and the Mac's own scripts read its DOM and post what the frame draws,
/// and every native control presses the page's own (hidden) element. Everything about documents stays in the page and
/// in AppCore's bridge. One per app: the app has one document window, and AppCore's bridge talks to one page.
@MainActor @Observable
final class Shell {
    static let shared = Shell()

    @ObservationIgnored let core = AppCore()
    var state = PageState()
    var panel: [PanelNode] = []
    var inspectorShown = true
    var dialog: DialogMirror?
    var toasts: [ToastMirror] = []
    var error: String?
    /// The language of the frame's own words (menus, tooltips): the page's, as SystemPlugin keeps it.
    var lang = SystemPlugin.language
    var rail = RailMirror()
    var home = HomeMirror()
    var bars: [InfoBar] = []
    var railThumbs: [Int: String] = [:]
    @ObservationIgnored private(set) var webView: WKWebView?
    @ObservationIgnored private var coordinator: PageCoordinator?
    @ObservationIgnored var topInset: CGFloat = 52
    @ObservationIgnored var menuFromToolbar = false
    /// A page menu asked for from the native sidebar: popped at the mouse, not where the page's hidden thumbnail is.
    @ObservationIgnored var menuAtMouse = false
    /// The `accept` of the page's `<input type=file>` that was just clicked: WebKit's open panel request doesn't carry it.
    @ObservationIgnored var fileAccept: (accept: String, at: Date)?

    var inEditor: Bool { state.view == "editor" }

    /// One of the frame's own words, in the page's language.
    func t(_ key: L.Key) -> String { L.text(key, lang) }

    private init() {
        core.system.onLanguage = { [weak self] l in
            self?.lang = l
            print("lang: \(l)"); fflush(stdout)
        }
        core.scan.scanner.presentMenu = { [weak self] in self?.popScanMenu() ?? false }
        core.scan.scanner.accepting = { [weak self] in guard let self else { return false }; return state.view != "loading" && !state.kiosk }
    }

    // MARK: the web view

    /// The page's web view, made once: AppCore's configuration plus the frame's scripts and message handlers.
    func makeWebView() -> WKWebView {
        if let webView { return webView }
        let cfg = core.configuration
        let ucc = cfg.userContentController
        let coord = PageCoordinator(self)
        coordinator = coord
        // the adapter first, then the shared mirror scripts from the bundle, then the Mac's own mirrors
        var scripts = [adapterScript()]
        scripts += frameScripts()
        scripts += [Self.kitScript, Self.railScript, Self.homeScript, Self.keysScript, Self.barsScript,
                    Self.style(Self.barsCSS), Self.style(Self.railCSS)]
        for src in scripts {
            ucc.addUserScript(WKUserScript(source: src, injectionTime: .atDocumentEnd, forMainFrameOnly: true, in: .page))
        }
        for name in ["state", "scroll", "panel", "log", "menu", "dialog", "toast", "fileinput", "rail", "railthumb", "home", "bars", "haptic"] {
            ucc.add(coord, contentWorld: .page, name: name)
        }
        let wv = FrameWebView(frame: .zero, configuration: cfg)
        wv.shell = self
        // public API only: the web view stays opaque (the native rail brings its own sidebar material) and, like any
        // web view, stops painting while its window is fully hidden
        wv.underPageBackgroundColor = .clear
        wv.uiDelegate = coord
        wv.navigationDelegate = coord
        webView = wv
        core.attach(wv)
        return wv
    }

    /// The shared mirror scripts (web/native-frame, copied into the bundle's www by build-www).
    private func frameScripts() -> [String] {
        let dir = Bundle.main.resourceURL!.appendingPathComponent("www/native-frame", isDirectory: true)
        var out: [String] = []
        for name in ["core.js", "panel.js", "overlays.js"] {
            do { out.append(try String(contentsOf: dir.appendingPathComponent(name), encoding: .utf8)) } catch let e {
                error = "Can't read native-frame/\(name): \(e.localizedDescription)"
                print("frame: \(e)"); fflush(stdout)
            }
        }
        return out
    }

    // MARK: page → native

    func receive(_ json: String) {
        let s: PageState
        do { s = try PageState.lenient(from: Data(json.utf8)) } catch {
            print("state: undecodable (\(error)) \(json.prefix(200))"); fflush(stdout); return
        }
        if s != state {
            if s.view != state.view || s.mode != state.mode || s.title != state.title {
                print("page: view=\(s.view) mode=\(s.mode) title=\(s.title)"); fflush(stdout)
            }
            let was = state
            state = s
            if s.view != was.view || s.kiosk != was.kiosk || s.mode != was.mode || s.modes != was.modes { refreshMenus() }
        }
    }

    /// SwiftUI fills the menu bar's menus in when one is opened. A shortcut pressed before that would meet an item still
    /// dimmed from when the page was loading (or one still live in sign here mode) and do nothing: fill them in now.
    private func refreshMenus() {
        func fill(_ m: NSMenu) { m.delegate?.menuNeedsUpdate?(m); m.update(); m.items.compactMap(\.submenu).forEach(fill) }
        // once SwiftUI has taken the new state in
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.05) { MainActor.assumeIsolated { if let app = NSApp.mainMenu { for i in app.items { i.submenu.map(fill) } } } }
    }

    // MARK: native → page

    func run(_ js: String) {
        webView?.evaluateJavaScript(js) { _, err in if let err { NSLog("js error: \(err) in \(js)") } }
    }

    /// The hidden web buttons keep their full click behavior (side panel, focus, menus), so the frame just presses them.
    func press(_ selector: String) {
        run("document.querySelector(\(jsString(selector)))?.click(); void 0")
    }

    func setMode(_ mode: String) {
        guard mode != state.mode else { return }
        state.mode = mode // optimistic, so the segmented control doesn't bounce while the page catches up
        press("#mode-switch [data-mode-btn='\(mode)']")
    }

    /// 최근 사용 열기: the system's own list (its Dock and Apple menus show it too; a sandboxed app may open what is on it)
    private(set) var recents: [URL] = NSDocumentController.shared.recentDocumentURLs
    func noteRecent(_ url: URL) {
        guard url.pathExtension.lowercased() == "pdf" else { return }
        NSDocumentController.shared.noteNewRecentDocumentURL(url)
        recents = [url] + NSDocumentController.shared.recentDocumentURLs.filter { $0 != url }
    }
    func clearRecents() { NSDocumentController.shared.clearRecentDocuments(nil); recents = [] }
    /// the 보관함's search field has been asked for (⌘F)
    var searching = false

    func goHome() { run("window.__pdfe?.showHome(); void 0") }
    func undo() { press("#btn-undo") }
    func redo() { press("#btn-redo") }
    func zoomIn() { press("#btn-zoom-in") }
    func zoomOut() { press("#btn-zoom-out") }
    func fitWidth() { press("#btn-fit-w") }
    /// 완료: one press of the page's `#btn-done`. The page opens what comes next: its save dialog (a mirrored sheet),
    /// or on pages before that flow its own menu, which the menu mirror (Overlays.swift) places under the toolbar
    /// button instead of the page's hidden one.
    func pressDone() {
        menuFromToolbar = true
        press("#btn-done")
    }

    /// The status line's language links and 정보 button: the page's own (hidden) ones are pressed.
    func setLanguage(_ id: String) { press("#lang-sw button[lang='\(id)']") }
    func showAbout() { press("#btn-about") }

    func openExample() { run("void window.__pdfe?.loadExample('freelance')") }

    func setTopInset(_ top: CGFloat) {
        topInset = top
        run("document.documentElement.style.setProperty('--native-top', '\(Int(top.rounded()))px'); void 0")
    }

    /// 열기: the system's open panel, as a sheet on the window. The picked PDF goes to the page the way a Finder
    /// "Open With" does (AppCore.open: readable for this launch, remembered as a bookmark).
    func openPanel() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.pdf]
        panel.allowsMultipleSelection = false
        if !state.openLabel.isEmpty { panel.prompt = state.openLabel }
        present(panel) { ok in if ok, let url = panel.url { self.open(url) } }
    }

    /// 스캔: the Continuity Camera menu ("Scan Documents" / "Take Photo" on each nearby iPhone or iPad, which AppKit puts
    /// in place of the placeholder item), popped where the page's scan button was clicked, or near the top of the
    /// document when the mouse is elsewhere (the File menu). True when an item was picked. The web view is made first
    /// responder so AppKit finds the scan receiver behind it (FrameWebView.validRequestor).
    func popScanMenu() -> Bool {
        guard let wv = webView, let window = wv.window else { return false }
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(wv)
        let menu = NSMenu()
        menu.autoenablesItems = true
        menu.addItem(.sectionHeader(title: t(.scanFromDevice)))
        // AppKit replaces this with each device's items; with no device about, it stays: disabled, saying what's needed
        let devices = NSMenuItem(title: t(.scanDeviceHint), action: nil, keyEquivalent: "")
        devices.identifier = NSMenuItem.importFromDeviceIdentifier
        menu.addItem(devices)
        let mouse = wv.convert(window.convertPoint(fromScreen: NSEvent.mouseLocation), from: nil)
        let at = wv.bounds.contains(mouse) ? mouse : NSPoint(x: wv.bounds.midX - 120, y: wv.isFlipped ? topInset + 8 : wv.bounds.maxY - topInset - 8)
        print("scan: menu"); fflush(stdout)
        return menu.popUp(positioning: nil, at: at, in: wv)
    }

    /// 파일 ▸ iPhone 또는 iPad로 스캔…: the same menu; the pages reach the page as `pdfe:scanned`.
    func scanFromMenu() { core.scan.scanFromFrame() }

    /// A document handed over by the system (Finder, the Dock, the open panel, a drop on the 보관함).
    func open(_ url: URL) {
        print("open: \(url.lastPathComponent)"); fflush(stdout)
        noteRecent(url)
        core.open(url)
    }

    // MARK: scripts

    /// The frame's adapter for the shared mirror scripts (web/native-frame/README.md) and the CSS that hides the desktop
    /// layout's own chrome. Runs before core.js, panel.js and overlays.js.
    func adapterScript() -> String {
        """
        (() => {
          if (window.__nativePost) return;
          const css = document.createElement("style");
          css.id = "native-shell-css";
          css.textContent = \(jsString(Self.css));
          document.head.append(css);
          document.documentElement.classList.add("native-shell");
          document.documentElement.style.setProperty("--native-top", "\(Int(topInset))px");
          // page → native: every handler takes a string
          window.__nativePost = (n, v) => window.webkit.messageHandlers[n]?.postMessage(typeof v === "string" ? v : JSON.stringify(v));
          // the page's pickers stay the app's own (apple-desktop.js → Files.pick, a sheet on the window); overlays.js
          // adds the page's word for the panel's button (열기, 가져오기, 이 폴더 선택) on the way
          window.__nativePick = (x, open) => open(x);
          window.__frameConfig = { work: true, mirror: \(Self.mirroredDialogs) };
          // a tap of the trackpad as a dragged item lines up with a guide
          window.__nativeSnap = () => window.__nativePost("haptic", "snap");
          // the page's own copies of what the frame draws stay in the page, but VoiceOver reads the native ones only
          for (const id of ["ed-side", "rail"]) document.getElementById(id)?.setAttribute("aria-hidden", "true");
        })();
        """
    }

    static func style(_ css: String) -> String {
        "{ const s = document.createElement('style'); s.textContent = \(String(reflecting: css)); document.head.append(s); }"
    }

    /// Hide the page's own chrome (title bar, phone mode bar, status line, side panel) and let the document start below
    /// the native toolbar while still scrolling up underneath it.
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
    /* so is the thumbnail rail (Rail.swift): its column stays, empty, under the native list; the rail itself is out of flow */
    html.native-shell .main > .stage { grid-column: 2 !important; }
    html.native-shell .main.no-rail, html.native-shell .main.no-rail.no-side { grid-template-columns: 0 minmax(0, 1fr) 0 !important; }
    html.native-shell #ed-side { display: block !important; position: fixed !important; left: -12000px !important; top: 0 !important;
      width: 300px !important; height: 100vh !important; padding-top: 0 !important; }

    /* system look: macOS fonts and colors (WebKit's -apple-system-* keywords follow light/dark, accent and contrast settings) */
    html.native-shell {
      --font-ui: -apple-system, "Apple SD Gothic Neo", system-ui, sans-serif !important;
      --font-num: ui-monospace, "SF Mono", Menlo, monospace !important;
      --fg: -apple-system-label !important; --muted: -apple-system-secondary-label !important; --faint: -apple-system-secondary-label !important;
      --line: -apple-system-separator !important; --line-strong: -apple-system-grid !important;
      --accent: -apple-system-control-accent !important; --focus: -apple-system-control-accent !important; --accent-fg: #fff !important;
      --accent-soft: color-mix(in srgb, -apple-system-control-accent 14%, transparent) !important;
      --surface: -apple-system-control-background !important; --panel: color-mix(in srgb, -apple-system-label 4%, transparent) !important;
      --native-under: light-dark(#e6e6e8, #1f1f21); --native-window: light-dark(#f5f5f5, #2b2b2d);
      --bg: var(--native-under) !important;
      --radius: 6px !important;
    }
    html.native-shell, html.native-shell body, html.native-shell #app { background: transparent !important; }
    /* the rail column and the home side panel stay clear: native views (Rail.swift, Home.swift) cover them */
    html.native-shell .rail, html.native-shell #home-side { background: transparent !important; border-color: -apple-system-separator !important; }
    html.native-shell .stage, html.native-shell .home-main { background: var(--native-under) !important; }
    html.native-shell [data-view="home"] .home-main { background: var(--native-window) !important; }
    html.native-shell .btn { border-radius: 6px !important; }
    @media (prefers-contrast: more) { html.native-shell { --muted: -apple-system-label !important; --faint: -apple-system-label !important; --line: -apple-system-label !important; } }
    html.native-shell .btn.primary { background: -apple-system-control-accent !important; color: #fff !important; }
    """

    func jsString(_ s: String) -> String {
        let data = try! JSONSerialization.data(withJSONObject: [s])
        return String(String(data: data, encoding: .utf8)!.dropFirst().dropLast())
    }
}

/// The page's web view. Files dragged onto it reach the page's own drop handler (it places images, opens a PDF, or
/// checks one in 봉인 확인); a dropped PDF is first made readable and its path recorded, so the page can ask
/// `desktop.pathForFile` for it and track it like a picked one (apple-desktop.js reads `window.__swDropPaths`).
final class FrameWebView: WKWebView {
    weak var shell: Shell?

    /// Continuity Camera asks the responder chain who takes images back: the scan receiver (apple/Shared/Scan/
    /// MacScanner.swift) while a scan of ours is under way (the scan menu is up, or a scan waits for its pages), so
    /// "Scan Documents" and "Take Photo" show in that menu and their pages become pages. Otherwise WebKit answers as it
    /// would: an import aimed at a text field in the page stays the text field's.
    override func validRequestor(forSendType sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Any? {
        if let r = shell?.core.scan.scanner.requestor(sendType: sendType, returnType: returnType) { return r }
        return super.validRequestor(forSendType: sendType, returnType: returnType)
    }

    private func record(_ info: NSDraggingInfo, adopt: Bool) {
        let urls = info.draggingPasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        let pdfs = urls.filter { $0.pathExtension.lowercased() == "pdf" }
        guard !pdfs.isEmpty else { return }
        MainActor.assumeIsolated {
            guard let core = shell?.core else { return }
            var paths: [String: String] = [:]
            for url in pdfs {
                // on the drop itself the file is granted for this launch (and bookmarked); before it, only named
                let page = adopt ? (core.places as? MacPlaces)?.adoptOpened(url) : core.places.page(for: url)
                if let page { paths[url.lastPathComponent] = page }
            }
            let json = (try? JSONSerialization.data(withJSONObject: paths)).flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
            evaluateJavaScript("window.__swDropPaths = \(json); void 0", completionHandler: nil)
        }
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        record(sender, adopt: false)
        return super.draggingEntered(sender)
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        record(sender, adopt: true)
        return super.performDragOperation(sender)
    }
}

/// WKWebView in SwiftUI: the one web view Shell made (macOS 26's SwiftUI `WebView` has no user scripts or message
/// handlers of the kind the frame needs).
struct PageView: NSViewRepresentable {
    let shell: Shell
    func makeNSView(context: Context) -> WKWebView { shell.makeWebView() }
    func updateNSView(_ nsView: WKWebView, context: Context) {}
}

/// The frame's message handlers (page → native), the page's alert/confirm and file inputs, and its navigation.
final class PageCoordinator: NSObject, WKScriptMessageHandler, WKUIDelegate, WKNavigationDelegate {
    unowned let shell: Shell
    init(_ shell: Shell) { self.shell = shell }

    func userContentController(_ ucc: WKUserContentController, didReceive message: WKScriptMessage) {
        MainActor.assumeIsolated {
            // only the app's own page talks to the frame
            guard message.frameInfo.isMainFrame, WebHost.isAppOrigin(message.frameInfo.securityOrigin),
                  let json = message.body as? String else { return }
            switch message.name {
            case "panel": shell.receivePanel(json)
            case "log": print(json); fflush(stdout)
            case "menu": shell.receiveMenu(json)
            case "dialog": shell.receiveDialog(json)
            case "fileinput": shell.fileAccept = (json, Date())
            case "toast": shell.receiveToasts(json)
            case "rail": shell.receiveRail(json)
            case "railthumb": shell.receiveRailThumb(json)
            case "home": shell.receiveHome(json)
            case "bars": shell.receiveBars(json)
            case "haptic": NSHapticFeedbackManager.defaultPerformer.perform(.alignment, performanceTime: .drawCompleted)
            case "scroll": break // the desktop frame keeps its toolbar while scrolling
            default: shell.receive(json)
            }
        }
    }

    // the page's confirm()/alert() become native alerts, as sheets on the window
    func webView(_ webView: WKWebView, runJavaScriptAlertPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async {
        let a = NSAlert(); a.messageText = message; a.addButton(withTitle: shell.t(.ok))
        _ = await sheet(a, on: webView.window)
    }
    func webView(_ webView: WKWebView, runJavaScriptConfirmPanelWithMessage message: String, initiatedByFrame frame: WKFrameInfo) async -> Bool {
        let a = NSAlert(); a.messageText = message; a.addButton(withTitle: shell.t(.ok)); a.addButton(withTitle: shell.t(.cancel))
        return await sheet(a, on: webView.window) == .alertFirstButtonReturn
    }
    @MainActor private func sheet(_ a: NSAlert, on window: NSWindow?) async -> NSApplication.ModalResponse {
        var host = window
        while let s = host?.attachedSheet { host = s }
        guard let host else { return a.runModal() }
        return await withCheckedContinuation { c in a.beginSheetModal(for: host) { c.resume(returning: $0) } }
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
        }
        shell.fileAccept = nil
        return await withCheckedContinuation { c in shell.present(p) { ok in c.resume(returning: ok ? p.urls : nil) } }
    }

    // a link the page opens in a new window: the browser, never a second web view
    func webView(_ webView: WKWebView, createWebViewWith configuration: WKWebViewConfiguration, for action: WKNavigationAction, windowFeatures: WKWindowFeatures) -> WKWebView? {
        if let url = action.request.url, Self.external(url) { NSWorkspace.shared.open(url) }
        return nil
    }

    // the page never leaves the app: a web or mail link goes to the browser or Mail instead
    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction) async -> WKNavigationActionPolicy {
        guard action.targetFrame?.isMainFrame ?? true, let url = action.request.url else { return .allow }
        if Self.external(url) {
            if action.navigationType == .linkActivated { NSWorkspace.shared.open(url) }
            return .cancel
        }
        // nothing else but the app's own page (file:, other apps' schemes, data: never replace it)
        if url.scheme == WebHost.scheme && url.host == WebHost.host { return .allow }
        return url.absoluteString == "about:blank" ? .allow : .cancel
    }

    private static func external(_ url: URL) -> Bool { ["http", "https", "mailto"].contains(url.scheme?.lowercased() ?? "") }

    #if DEBUG
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        print("nav: finished \(webView.url?.absoluteString ?? "")"); fflush(stdout)
    }
    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        print("nav-fail: \(error)"); fflush(stdout)
    }
    func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        print("nav-fail: \(error)"); fflush(stdout)
    }
    #endif
    // the page's process went away (memory pressure, a crash): bring the page back rather than leave a blank window
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        print("nav: web content process terminated, reloading"); fflush(stdout)
        webView.reload()
    }
}
