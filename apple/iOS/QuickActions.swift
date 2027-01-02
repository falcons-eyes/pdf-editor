import UIKit

/// The Home Screen's quick actions (a long press on the app's icon; Info.plist's UIApplicationShortcutItems): open a
/// PDF, scan paper, check a seal. One picked before the page is ready waits for it (Shell.runQuickAction).
final class QuickActionDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        if let item = options.shortcutItem { Shell.shared.quickAction = item.type }
        let c = UISceneConfiguration(name: nil, sessionRole: session.role)
        c.delegateClass = QuickActionScene.self
        return c
    }
}

final class QuickActionScene: NSObject, UIWindowSceneDelegate {
    func windowScene(_ scene: UIWindowScene, performActionFor item: UIApplicationShortcutItem, completionHandler done: @escaping (Bool) -> Void) {
        Shell.shared.quickAction = item.type
        Shell.shared.runQuickAction()
        done(true)
    }
}

extension Shell {
    func runQuickAction() {
        guard let a = quickAction, state.view != "loading" else { return }
        quickAction = nil
        guard !state.kiosk else { return } // a customer may be holding the device
        log("quick action: \(a)")
        switch a {
        case "open": command("open")
        case "scan": if ScanPlugin.supported { core.scan.scanFromFrame() }
        // the seal's code loads a moment after the page: as the app opens, 봉인 확인 isn't there yet
        case "verify": webView?.callAsyncJavaScript("""
            for (let i = 0; i < 80 && !window.__pdfe?.S?.seal; i++) await new Promise((r) => setTimeout(r, 100));
            window.__pdfe?.runCommand?.("verify");
            """, arguments: [:], in: nil, in: .page) { _ in }
        default: break
        }
    }
}
