#if DEBUG
import UIKit

/// Debug builds only: native commands for test scripts, through DevHook (`apple/scripts/ev.sh ios <log> '//native …'`).
///   open <path>     a document handed to the app, as "Open in" does (a path in the app's container, or absolute)
///   state           the frame's view of the page
///   ax?             the native controls on screen by accessibility label
///   ax <label>[#n]  press one (as VoiceOver would)
///   menu <label>    pick a row of the UIMenu that is up
///   orient landscape|portrait   ask the scene to turn
/// Anything else goes to the core's own hook (snap, url).
@MainActor enum DebugHooks {
    static func install(_ shell: Shell) {
        let previous = DevHook.shared.native
        DevHook.shared.native = { cmd in
            if cmd.hasPrefix("open ") {
                let p = String(cmd.dropFirst(5))
                let url = p.hasPrefix("/") ? URL(fileURLWithPath: p) : URL(fileURLWithPath: NSHomeDirectory()).appendingPathComponent(p)
                guard FileManager.default.fileExists(atPath: url.path) else { return "no file at \(url.path)" }
                shell.openDocument(url)
                return "opening \(url.lastPathComponent)"
            }
            if cmd == "state" {
                let s = shell.state
                return "view=\(s.view) mode=\(s.mode) title=\(s.title) compact=\(s.compact) side=\(s.sideOpen) dialog=\(shell.dialog?.id ?? "-") panel=\(shell.panel.count) rail=\(shell.rail.items.count)/\(shell.railThumbs.count) hidden=\(shell.rail.hidden) toasts=\(shell.toasts.map(\.text)) lang=\(shell.lang) error=\(shell.error ?? "-")"
            }
            if cmd.hasPrefix("orient ") {
                // what turning the device does (simulators without a hand on them)
                let mask: UIInterfaceOrientationMask = cmd.hasSuffix("landscape") ? .landscapeLeft : .portrait
                let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
                scene?.requestGeometryUpdate(.iOS(interfaceOrientations: mask)) { e in print("orient: \(e.localizedDescription)"); fflush(stdout) }
                return "orienting \(cmd.dropFirst(7))"
            }
            if cmd == "ax?" { automation(); return elements().map { "\($0.0)@\(Int($0.2.midX)),\(Int($0.2.midY))" }.joined(separator: " | ") }
            if cmd.hasPrefix("ax ") { automation(); return press(String(cmd.dropFirst(3))) }
            if cmd.hasPrefix("menu ") { shell.menus.pickForTest(String(cmd.dropFirst(5))); return "picked" }
            return previous?(cmd) ?? "unknown: \(cmd)"
        }
    }

    /// SwiftUI builds its accessibility tree only for an assistive technology: say one is here (as XCTest does).
    private static func automation() {
        if let h = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW), let f = dlsym(h, "_AXSSetAutomationEnabled") {
            typealias Set = @convention(c) (Int32) -> Void
            unsafeBitCast(f, to: Set.self)(1)
        }
    }

    private static func elements() -> [(String, NSObject, CGRect)] {
        var out: [(String, NSObject, CGRect)] = []
        func walk(_ o: NSObject, _ depth: Int) {
            guard depth < 60 else { return }
            if o.isAccessibilityElement, let l = o.accessibilityLabel, !l.isEmpty { out.append((l, o, o.accessibilityFrame)) }
            if let v = o as? UIView, v.isHidden || v.alpha == 0 { return }
            if let els = o.accessibilityElements as? [NSObject] { for e in els { walk(e, depth + 1) } }
            else if let v = o as? UIView { for c in v.subviews { walk(c, depth + 1) } }
            else { let n = o.accessibilityElementCount(); if n != NSNotFound, n > 0 { for i in 0..<n { if let e = o.accessibilityElement(at: i) as? NSObject { walk(e, depth + 1) } } } }
        }
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        for w in scene?.windows ?? [] where !w.isHidden { walk(w, 0) }
        return out
    }

    private static func press(_ label: String) -> String {
        var name = label, nth = 1
        if let r = label.range(of: "#", options: .backwards), let n = Int(label[r.upperBound...]) { name = String(label[..<r.lowerBound]); nth = n }
        let hits = elements().filter { $0.0 == name }
        guard hits.count >= nth else { return "no \(label)" }
        let (_, el, frame) = hits[nth - 1]
        var ok = el.accessibilityActivate()
        if !ok {
            let p = CGPoint(x: frame.midX, y: frame.midY)
            let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
            for w in (scene?.windows ?? []).reversed() where !w.isHidden {
                var v = w.hitTest(w.convert(p, from: nil), with: nil)
                while let x = v, !(x is UIControl) { v = x.superview }
                if let c = v as? UIControl { c.sendActions(for: .primaryActionTriggered); ok = true; break }
            }
        }
        return "pressed \(label) → \(ok)"
    }
}
#endif
