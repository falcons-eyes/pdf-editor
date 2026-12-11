import Observation
import SwiftUI
import UIKit
import UniformTypeIdentifiers
import WebKit

/// What the native frame needs to know about the page. The shared web/native-frame/core.js posts it (as JSON) whenever
/// it changes. The phone layout adds its bottom sheet, selection bar, page pill and the Library's bottom bar.
struct PageState: Codable, Equatable {
    struct Mode: Codable, Equatable, Identifiable { var id: String; var label: String }
    struct Btn: Codable, Equatable, Identifiable { var id: String { ref }; var ref: String; var key: String; var label: String; var disabled: Bool; var danger: Bool; var on: Bool }
    var view = "loading"
    var title = "Sealworks"
    var subtitle = ""
    var mode = "sign"
    var modes: [Mode] = []
    var modeLabel = ""
    var doneLabel = ""
    var doneDisabled = true
    var openLabel = ""
    var homeLabel = ""
    var moreLabel = ""
    var undoLabel = ""
    var redoLabel = ""
    var canUndo = false
    var canRedo = false
    var zoom = ""
    var zoomIn = ""
    var zoomOut = ""
    var railTip = ""
    /// the page's compact layout (< 880 px or a landscape phone): its side panel is a bottom sheet
    var compact = true
    /// the page's bottom sheet is up (`#ed-side.open`), and what it is titled
    var sideOpen = false
    var sideTitle = ""
    var closeLabel = ""
    /// sign here mode (`html.ks-on`): the page's own full screen, with none of the frame's bars, rail or inspector
    var kiosk = false
    /// the phone's quick actions for the selected item (`#sel-bar`), and the page pill (`#page-pill`)
    var selBar: [Btn] = []
    var pill = ""
    /// home: the phone's bottom bar (`#bottombar`)
    var bottom: [Btn] = []
    // the page's status line (`<footer class="status">`)
    struct Lang: Codable, Equatable, Identifiable { var id: String; var label: String; var on: Bool }
    var stPage = ""
    var stItems = ""
    var langs: [Lang] = []
    var langLabel = ""
    var aboutLabel = ""
    var privateLabel = ""

    /// Decodes over the defaults: a key the frame reads but core.js doesn't send keeps its default instead of dropping
    /// every update. A value of the wrong type still throws.
    static func lenient(from data: Data) throws -> PageState {
        var merged = try JSONSerialization.jsonObject(with: JSONEncoder().encode(PageState())) as? [String: Any] ?? [:]
        guard let page = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw DecodingError.typeMismatch([String: Any].self, .init(codingPath: [], debugDescription: "state is not an object"))
        }
        merged.merge(page.filter { !($0.value is NSNull) }) { _, sent in sent }
        return try JSONDecoder().decode(PageState.self, from: JSONSerialization.data(withJSONObject: merged))
    }
}

/// The iPhone/iPad frame's seam: native controls call into the page; the page reports its state back through the
/// frame's message handlers (FrameDelegate). Documents, files, the seal and OCR are the app core's (apple/Shared).
@MainActor @Observable
final class Shell {
    static let shared = Shell()

    /// The page, its app:// origin and the bridge (Files, System, Seal, Ocr). One per app: the app has one scene.
    @ObservationIgnored let core = AppCore()
    /// The page's language, for the frame's own few words (everything else comes from the page in its language).
    var lang = SystemPlugin.language
    var state = PageState()
    var panel: [PanelNode] = []
    /// home's library sheet on the phone (`#home-side`, opened by the bottom bar's 서명·도장), mirrored like the panel
    var home = HomePanel()
    struct HomePanel: Codable { var open = false; var title = ""; var nodes: [PanelNode] = [] }
    var dialog: DialogMirror?
    var toasts: [ToastMirror] = []
    /// a page menu shown as a confirmation dialog (the fallback when the UIMenu path isn't available)
    var menuSheet: MenuMirror?
    var inspectorShown = true
    /// iPad: the page's thumbnail rail, mirrored (Rail.swift)
    var rail = RailMirror()
    var railThumbs: [Int: String] = [:]
    var error: String?
    @ObservationIgnored private(set) var webView: WKWebView?
    @ObservationIgnored var topInset: CGFloat = 100
    @ObservationIgnored var bottomInset: CGFloat = 90
    @ObservationIgnored private var wide = false
    /// The `accept` of the page's `<input type=file>` that was just clicked.
    @ObservationIgnored var fileAccept: (accept: String, at: Date)?
    @ObservationIgnored let menus = MenuPresenter()
    @ObservationIgnored let frame = FrameDelegate()

    var inEditor: Bool { state.view == "editor" }

    private init() {
        core.system.onLanguage = { [weak self] l in self?.lang = l }
    }

    /// The frame's own words (the page sends its own labels for everything it draws).
    func w(_ ko: String, _ en: String) -> String { lang == "ko" ? ko : en }

    // MARK: the web view

    /// The one web view, made on first use and kept: SwiftUI may rebuild the view that shows it (a size class change,
    /// a new scene), and the configuration's handlers can only be added once.
    func page() -> WKWebView {
        if let webView { return webView }
        let cfg = core.configuration
        let ucc = cfg.userContentController
        // the adapter and the frame's CSS, then the shared mirror scripts (www/native-frame/), then iPad's rail
        ucc.addUserScript(WKUserScript(source: adapterScript(), injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        for src in frameScripts() { ucc.addUserScript(WKUserScript(source: src, injectionTime: .atDocumentEnd, forMainFrameOnly: true)) }
        ucc.addUserScript(WKUserScript(source: Shell.railScript, injectionTime: .atDocumentEnd, forMainFrameOnly: true))
        for name in FrameDelegate.messages { ucc.add(frame, contentWorld: .page, name: name) }
        let wv = WKWebView(frame: .zero, configuration: cfg)
        wv.isOpaque = false
        wv.backgroundColor = .systemGroupedBackground
        wv.scrollView.backgroundColor = .systemGroupedBackground
        // the page lays itself out with env(safe-area-inset-*) and --native-top/--native-bottom; the web view's own
        // scroll view must not inset too
        wv.scrollView.contentInsetAdjustmentBehavior = .never
        wv.scrollView.bounces = false
        wv.uiDelegate = frame
        wv.navigationDelegate = frame
        // the system's back gesture: a swipe in from the left edge goes back to the library, as the ‹ button does
        let edge = UIScreenEdgePanGestureRecognizer(target: frame, action: #selector(FrameDelegate.edgeSwipe(_:)))
        edge.edges = .left
        edge.delegate = frame
        wv.addGestureRecognizer(edge)
        webView = wv
        menus.attach(to: wv)
        core.attach(wv)
        #if DEBUG
        DebugHooks.install(self)
        #endif
        return wv
    }

    /// Back in the foreground: a web content process the system ended while the app was away is started again.
    func wake() {
        guard let wv = webView else { return }
        if wv.url == nil {
            log("scene: the page was gone, loading it again")
            reload()
        }
    }

    /// The page's web content process ended (memory pressure, a crash): start the page again. The page asks for any
    /// document still waiting (Files.openReady) when it comes back.
    func reload() {
        state = PageState()
        dialog = nil; toasts = []; menuSheet = nil; panel = []; home = HomePanel()
        webView?.load(URLRequest(url: WebHost.startURL))
    }

    // MARK: page → native

    func receive(_ json: String) {
        guard let data = json.data(using: .utf8) else { return }
        let s: PageState
        do { s = try PageState.lenient(from: data) } catch { log("state: undecodable \(error)"); return }
        if s != state {
            if s.view != state.view || s.mode != state.mode || s.title != state.title || s.sideOpen != state.sideOpen {
                log("page: view=\(s.view) mode=\(s.mode) title=\(s.title) side=\(s.sideOpen) compact=\(s.compact)")
            }
            state = s
        }
    }

    func log(_ s: String) {
        #if DEBUG
        print("frame: \(s)"); fflush(stdout)
        #endif
    }

    // MARK: native → page

    func run(_ js: String) {
        webView?.evaluateJavaScript(js) { [weak self] _, err in if let err { self?.log("js error: \(err) in \(js.prefix(120))") } }
    }

    /// The hidden web buttons keep their full click behavior (side panel, focus, menus), so the frame just presses them.
    func press(_ selector: String) {
        run("document.querySelector(\(jsString(selector)))?.click(); void 0")
    }

    func setMode(_ mode: String) {
        // the phone's mode bar: a mode opens its panel at the peek height, the active mode again puts it away
        // (the page's own behavior); the wide layout's segmented switch only switches
        let bar = state.compact ? "#mode-bar" : "#mode-switch"
        if mode != state.mode { state.mode = mode } // optimistic, so the control doesn't bounce while the page catches up
        press("\(bar) [data-mode-btn='\(mode)']")
    }

    func goHome() { run("window.__pdfe?.showHome(); void 0") }
    func undo() { press("#btn-undo") }
    func redo() { press("#btn-redo") }
    func zoomIn() { press("#btn-zoom-in") }
    func zoomOut() { press("#btn-zoom-out") }
    func fitWidth() { press("#btn-fit-w") }
    func closeSide() { press("#ed-side .sheet-close") }
    func closeHome() { press("#home-side .sheet-close") }
    func setLanguage(_ id: String) { press("#lang-sw button[lang='\(id)']") }
    func showAbout() { press("#btn-about") }
    func more() { menus.fromToolbar = true; press("#btn-more") }

    /// A keyboard shortcut from the frame's menus (iPad with a keyboard): the page's own shortcut, as if typed, so the
    /// page's guards (a dialog open, typing in a field, the Library) decide as they do for a real key.
    func key(_ key: String, code: String, shift: Bool = false, alt: Bool = false) {
        webView?.callAsyncJavaScript("window.__nativeKey?.(k, c, s, a)", arguments: ["k": key, "c": code, "s": shift, "a": alt], in: nil, in: .page) { _ in }
    }

    /// ⌘Z / ⇧⌘Z: a native text field's own undo while one is being typed in, else the document's.
    func undoKey(redo: Bool) {
        if let r = UIResponder.current, r is UITextInput, !((r as? UIView).map { v in webView.map { v.isDescendant(of: $0) } ?? false } ?? false) {
            if redo { r.undoManager?.redo() } else { r.undoManager?.undo() }
            return
        }
        key("z", code: "KeyZ", shift: redo)
    }

    func setInsets(top: CGFloat, bottom: CGFloat, wide: Bool) {
        topInset = top; bottomInset = bottom; self.wide = wide
        run("document.documentElement.classList.toggle('native-wide', \(wide)); document.documentElement.classList.toggle('native-rail', \(wide)); void 0")
        run("document.documentElement.style.setProperty('--native-top', '\(Int(top.rounded()))px'); document.documentElement.style.setProperty('--native-bottom', '\(Int(bottom.rounded()))px'); void 0")
    }

    // MARK: documents handed to the app

    /// A document from "Open in", the share sheet, Files or a drop: the core adopts it (a bookmark, so it survives a
    /// relaunch) and hands it to the page, now or once the page asks (Files.openReady).
    func openDocument(_ url: URL) {
        guard url.isFileURL else { log("open: not a file \(url.scheme ?? "")"); return }
        log("open: \(url.lastPathComponent)")
        core.open(url)
    }

    /// A dropped file the system only lends for the drop (a copy it deletes afterwards): the app keeps its own copy,
    /// in its private Application Support, and opens that.
    nonisolated static func keepCopy(of url: URL) -> URL? {
        let fm = FileManager.default
        guard let base = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask).first else { return nil }
        let dir = base.appendingPathComponent("Sealworks/Received/\(UUID().uuidString)", isDirectory: true)
        do {
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            let dst = dir.appendingPathComponent(url.lastPathComponent)
            try fm.copyItem(at: url, to: dst)
            return dst
        } catch { return nil }
    }

    // MARK: scripts

    func jsString(_ s: String) -> String {
        let data = try! JSONSerialization.data(withJSONObject: [s])
        return String(String(data: data, encoding: .utf8)!.dropFirst().dropLast())
    }

    /// The adapter for the shared mirror scripts (web/native-frame/README.md) and the frame's CSS. The page's pickers,
    /// "open" and "show in folder" are the core's (apple-desktop.js → Files), so the adapter has no __nativePick.
    func adapterScript() -> String {
        """
        (() => {
          if (window.__nativePost) return;
          const css = document.createElement("style");
          css.id = "native-shell-css";
          css.textContent = \(String(reflecting: Self.css + Self.railCSS));
          document.head.append(css);
          document.documentElement.classList.add("native-shell");
          document.documentElement.classList.toggle("native-wide", \(wide));
          document.documentElement.classList.toggle("native-rail", \(wide));
          document.documentElement.style.setProperty("--native-top", "\(Int(topInset))px");
          document.documentElement.style.setProperty("--native-bottom", "\(Int(bottomInset))px");
          // page → native: every handler takes a string
          window.__nativePost = (n, v) => window.webkit.messageHandlers[n]?.postMessage(typeof v === "string" ? v : JSON.stringify(v));
          window.__frameConfig = { platform: "ios", mirror: \(Self.mirroredDialogs) };
          // the frame's keyboard shortcuts (iPad): the page's own keys, unless the page just got the real one
          let real = { c: "", t: 0 };
          const combo = (k, s, a) => k.toLowerCase() + (s ? "+s" : "") + (a ? "+a" : "");
          addEventListener("keydown", (e) => { if (e.isTrusted && (e.metaKey || e.ctrlKey)) real = { c: combo(e.key, e.shiftKey, e.altKey), t: performance.now() }; }, true);
          window.__nativeKey = (key, code, shift, alt) => {
            if (real.c === combo(key, shift, alt) && performance.now() - real.t < 300) return false;
            const a = document.activeElement, target = a && a !== document.body ? a : document;
            target.dispatchEvent(new KeyboardEvent("keydown", { key, code, metaKey: true, shiftKey: !!shift, altKey: !!alt, bubbles: true, cancelable: true }));
            return true;
          };
        })();
        """
    }

    /// The shared mirror scripts, from the bundle's www/native-frame/ (apple/scripts/build-www.mjs copies them there).
    func frameScripts() -> [String] {
        let dir = Bundle.main.resourceURL?.appendingPathComponent("www/native-frame", isDirectory: true)
        return ["core", "panel", "overlays"].compactMap { name in
            guard let url = dir?.appendingPathComponent("\(name).js"), let src = try? String(contentsOf: url, encoding: .utf8) else {
                error = "www/native-frame/\(name).js is missing from the app bundle"; return nil
            }
            return src
        }
    }

    /// Hide the page's own chrome (title bar, phone mode bar, bottom bar, floating undo, bottom sheet) and let the
    /// document run edge to edge under the native bars: --native-top / --native-bottom are the bars' heights.
    static let css = """
    html.native-shell .titlebar { visibility: hidden !important; height: 0 !important; min-height: 0 !important; padding: 0 !important; border: 0 !important; overflow: hidden !important; }
    html.native-shell #mode-bar, html.native-shell #bottombar, html.native-shell .fab-hist, html.native-shell .status { display: none !important; }
    html.native-shell #app { grid-template-rows: 0 minmax(0, 1fr) 0 !important; }
    html.native-shell { --status-h: 0px !important; --bb-h: 0px !important; }
    html.native-shell .pages { padding-top: calc(12px + var(--native-top)) !important; padding-bottom: calc(96px + var(--native-bottom)) !important; }
    html.native-shell .rail { padding-top: calc(10px + var(--native-top)) !important; padding-bottom: var(--native-bottom) !important; }
    html.native-shell .home-main { padding-top: calc(12px + var(--native-top)) !important; padding-bottom: calc(24px + var(--native-bottom)) !important; }
    /* the phone's selection bar and page pill are drawn natively (ContentView) */
    html.native-shell .sel-bar, html.native-shell .page-pill { visibility: hidden !important; }

    /* the editor's side panel (a bottom sheet on the phone) is drawn natively (Panel.swift): the web one keeps
       working and keeps its classes (.open, data-mode), laid out off screen */
    html.native-shell .main, html.native-shell .main.no-side { grid-template-columns: var(--rail-w) minmax(0, 1fr) 0 !important; }
    html.native-shell .main.no-rail, html.native-shell .main.no-rail.no-side { grid-template-columns: 0 minmax(0, 1fr) 0 !important; }
    /* the page hides its rail below 1080 px (the side panel gets the room): no empty column for it */
    @media (max-width: 1080px) {
      html.native-shell .main, html.native-shell .main.no-side, html.native-shell .main.no-rail { grid-template-columns: 0 minmax(0, 1fr) 0 !important; }
    }
    @media (max-width: 879px), (pointer: coarse) and (max-height: 520px) {
      html.native-shell .main, html.native-shell .main.no-side, html.native-shell .main.no-rail { grid-template-columns: minmax(0, 1fr) !important; }
    }
    html.native-shell #ed-side { display: block !important; position: fixed !important; left: -12000px !important; top: 0 !important; bottom: auto !important;
      width: 360px !important; height: 100vh !important; max-height: none !important; padding-top: 0 !important; transform: none !important;
      visibility: visible !important; transition: none !important; }
    html.native-shell #ed-side .sheet-head { display: none !important; }
    @media (max-width: 879px), (pointer: coarse) and (max-height: 520px) {
      html.native-shell #home-side { position: fixed !important; left: -12000px !important; top: 0 !important; bottom: auto !important; width: 360px !important;
        height: 100vh !important; max-height: none !important; transform: none !important; visibility: visible !important; transition: none !important; }
      html.native-shell #home-side .side-body { overflow: visible !important; }
    }
    html.native-shell #ed-side .side-body { overflow: visible !important; }
    /* iPad: the inspector column is always there, so the panel shows what the page's wide layout shows (the selected
       item over the mode's panel) even when the narrower web view puts the page in its compact layout, where the
       bottom sheet shows one or the other (data-mode lib / insp) */
    html.native-wide #ed-side[data-mode] #inspector:not(.empty) { display: block !important; }
    html.native-wide #ed-side #inspector.empty:not(:has(.shortcuts)) { display: none !important; }
    html.native-wide #ed-side[data-mode="insp"][data-panel="sign"] #mp-sign, html.native-wide #ed-side[data-mode="insp"][data-panel="cover"] #mp-cover,
    html.native-wide #ed-side[data-mode="insp"][data-panel="pages"] #mp-pages, html.native-wide #ed-side[data-mode="insp"][data-panel="check"] #mp-check { display: block !important; }

    /* system look: iOS fonts and colors (WebKit's -apple-system-* keywords follow light/dark and the accent) */
    html.native-shell {
      --font-ui: -apple-system, "Apple SD Gothic Neo", system-ui, sans-serif !important;
      --font-num: ui-monospace, "SF Mono", Menlo, monospace !important;
      --fg: -apple-system-label !important; --muted: -apple-system-secondary-label !important; --faint: -apple-system-tertiary-label !important;
      --line: -apple-system-separator !important;
      --accent: -apple-system-blue !important; --focus: -apple-system-blue !important; --accent-fg: #fff !important;
      --accent-soft: color-mix(in srgb, -apple-system-blue 14%, transparent) !important;
      --native-grouped: light-dark(#f2f2f7, #000000); --native-card: light-dark(#ffffff, #1c1c1e);
      --bg: var(--native-grouped) !important; --surface: var(--native-card) !important;
      --radius: 10px !important;
    }
    html.native-shell .stage, html.native-shell .home-main { background: var(--native-grouped) !important; }
    html.native-shell .btn { border-radius: 10px !important; }
    html.native-shell .btn.primary { background: -apple-system-blue !important; color: #fff !important; }
    html.native-shell .doc-row { border-radius: 20px !important; border-color: transparent !important; }
    """

    /// The controller on top (a sheet, if one is up), to present UIKit alerts and menus from.
    static func topController() -> UIViewController? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
        let windows = scene?.windows.filter { !($0 is PassThroughWindow) } ?? [] // never the toast window: it drops most touches
        var c = windows.first(where: \.isKeyWindow)?.rootViewController ?? windows.first?.rootViewController
        while let p = c?.presentedViewController, !p.isBeingDismissed { c = p }
        return c
    }
}

extension UIResponder {
    nonisolated(unsafe) private static weak var found: UIResponder?
    /// The first responder (a text field being typed in, the web view, …), found the way UIKit sends an action.
    @MainActor static var current: UIResponder? {
        found = nil
        UIApplication.shared.sendAction(#selector(UIResponder.sw_grabFirstResponder), to: nil, from: nil, for: nil)
        return found
    }
    @objc private func sw_grabFirstResponder() { UIResponder.found = self }
}
