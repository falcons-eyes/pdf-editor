import AppKit
import SwiftUI

@main
struct SealworksShellApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) var delegate
    private let shell = Shell.shared

    var body: some Scene {
        WindowGroup("Sealworks") {
            ContentView(shell: shell)
                .frame(minWidth: 1040, minHeight: 640)
                .task { await shell.boot() }
        }
        .defaultSize(width: 1320, height: 860)
        .windowToolbarStyle(.unified)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("열기…") { shell.openPanel() }.keyboardShortcut("o")
                Button("예제 문서 열기") { shell.openExample() }.keyboardShortcut("e", modifiers: [.command, .shift])
            }
            CommandMenu("모드") {
                ForEach(Array(shell.state.modes.enumerated()), id: \.element.id) { i, m in
                    Button(m.label) { shell.setMode(m.id) }
                        .keyboardShortcut(KeyEquivalent(Character(String(i + 1))), modifiers: .command)
                        .disabled(!shell.inEditor)
                }
            }
        }
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var signalSources: [DispatchSourceSignal] = []
    func applicationDidFinishLaunching(_ notification: Notification) {
        // a bare `swift run` binary has no bundle: make it a normal Dock app anyway
        NSApp.setActivationPolicy(.regular)
        NSApp.activate()
        // Ctrl-C / kill: stop the dev server too, not only on a normal Quit
        for sig in [SIGINT, SIGTERM] {
            signal(sig, SIG_IGN)
            let src = DispatchSource.makeSignalSource(signal: sig, queue: .main)
            src.setEventHandler { MainActor.assumeIsolated { Shell.shared.server.stop() }; exit(0) }
            src.resume()
            signalSources.append(src)
        }
        // spike-only test hook: `SPIKE_EVAL=1` lets a test run page JS through a distributed notification (see debugEval)
        if ProcessInfo.processInfo.environment["SPIKE_EVAL"] == "1" {
            DistributedNotificationCenter.default().addObserver(forName: .init("dev.spike.sealworks-shell.eval"), object: nil, queue: .main) { n in
                guard let js = n.object as? String else { return }
                MainActor.assumeIsolated { Shell.shared.debugEval(js) }
            }
        }
                // screenshots: `-appearance dark|light` pins the look (the page follows through prefers-color-scheme)
        switch UserDefaults.standard.string(forKey: "appearance") {
        case "dark": NSApp.appearance = NSAppearance(named: .darkAqua)
        case "light": NSApp.appearance = NSAppearance(named: .aqua)
        default: break
        }
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
    func applicationWillTerminate(_ notification: Notification) {
        MainActor.assumeIsolated { Shell.shared.server.stop() }
    }
}
