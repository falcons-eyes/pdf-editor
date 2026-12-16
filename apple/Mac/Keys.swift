import AppKit
import SwiftUI

// One owner for the ⌘ shortcuts: the menu bar. The page has its own keydown table (⌘O, ⌘S, ⌘Z, ⌘=, ⌘\ …, see
// `COMMANDS` / `runCommand` in the page). A capture listener stops those keys before the page's table sees them, without
// preventDefault, so WebKit hands the key back unhandled and AppKit gives it to the menu bar. Each menu item then replays
// the shortcut to the page as a synthetic keydown on window (`runCommand` is not reachable from outside the page's
// script, and the capture listener lets untrusted events through), so the page's own table still does the work, with
// its own guards (open dialog, editor-only, kiosk), but the key arrives from one place only.

extension Shell {
    /// The page shortcuts the menu bar owns. Matches the page's keydown table; ⌘Z/⌘D in a text field are left alone
    /// (the page ignores them there too, and the menu's Undo then undoes the typing). The page's second keys with no
    /// menu item of their own (⌘Y redo, ⌘+ zoom) stay with the page.
    static let keysScript = #"""
    (() => {
      const owned = (e) => {
        const mod = e.metaKey || e.ctrlKey; if (!mod || e.isComposing) return false;
        const k = e.key.toLowerCase(), typing = e.target.matches?.("input, textarea, select, [contenteditable]");
        if (e.shiftKey && (k === "h" || k === "i")) return true;
        if (k === "o" || k === "s" || k === "=" || k === "-" || k === "0" || k === "9" || k === "8") return true;
        if (e.code === "Backslash") return true;
        if ((k === "z" || k === "d") && !typing) return true;
        return false;
      };
      window.addEventListener("keydown", (e) => {
        if (!e.isTrusted || document.querySelector("dialog[open]") || !owned(e)) return;
        e.stopImmediatePropagation(); // no preventDefault: WebKit reports the key unhandled and the menu bar takes it
      }, true);
    })();
    """#

    /// The shortcut behind each page command, as the page's keydown table reads it.
    private static let commandKeys: [String: (key: String, code: String, shift: Bool)] = [
        "home": ("h", "KeyH", true), "addImage": ("i", "KeyI", true), "export": ("s", "KeyS", false),
        "undo": ("z", "KeyZ", false), "redo": ("z", "KeyZ", true), "duplicate": ("d", "KeyD", false),
        "zoomIn": ("=", "Equal", false), "zoomOut": ("-", "Minus", false), "actual": ("0", "Digit0", false),
        "fitWidth": ("9", "Digit9", false), "fitPage": ("8", "Digit8", false),
    ]

    /// A page command, replayed as its shortcut to the page's own keydown table.
    func command(_ cmd: String) {
        guard let k = Self.commandKeys[cmd] else { return }
        print("key: \(cmd)"); fflush(stdout)
        run("window.dispatchEvent(new KeyboardEvent('keydown', { key: \(jsString(k.key)), code: \(jsString(k.code)), metaKey: true, shiftKey: \(k.shift), bubbles: true, cancelable: true })); void 0")
    }

    /// 실행 취소 / 다시 실행: in a text field the field's own undo (AppKit's undo:/redo: down the responder chain into the
    /// web view); elsewhere the page's document undo.
    func editUndo(redo: Bool) {
        let action = Selector((redo ? "redo:" : "undo:"))
        // the window the key came to (the key window, or the shortcut's own window when the app isn't frontmost)
        let window = NSApp.keyWindow ?? NSApp.currentEvent?.window
        let fieldUndo = {
            if let um = window?.firstResponder?.undoManager, redo ? um.canRedo : um.canUndo {
                if redo { um.redo() } else { um.undo() }
                // the field editor's undo changes the text without telling the SwiftUI binding: say it changed, so the
                // mirrored field hands the new value to the page like any typing
                (window?.firstResponder as? NSTextView)?.didChangeText()
                return
            }
            NSApp.sendAction(action, to: nil, from: nil)
        }
        // a native field (a mirrored dialog's sheet, the search field…) has the keys: its own undo
        if let wv = webView, !((window?.firstResponder as? NSView)?.isDescendant(of: wv) ?? false) {
            print("undo: native field"); fflush(stdout)
            fieldUndo()
            return
        }
        let js = "!!document.activeElement?.matches?.('input, textarea, select, [contenteditable]')"
        webView?.evaluateJavaScript(js) { typing, _ in
            MainActor.assumeIsolated {
                if typing as? Bool == true {
                    fieldUndo()
                } else {
                    self.command(redo ? "redo" : "undo")
                }
            }
        }
    }
}

/// The menu bar: the app menu's About, 파일 / 편집 / 보기 / 모드 with each item a page command, and Help. The frame's
/// own words follow the page's language (Shell.lang); the system's items (Quit, Hide, Copy, Window, …) follow the OS.
struct ShellCommands: Commands {
    let shell: Shell

    var body: some Commands {
        // About: the page's own 정보 dialog, as a sheet
        CommandGroup(replacing: .appInfo) {
            Button(shell.t(.about)) { shell.showAbout() }
                .disabled(shell.state.view == "loading")
        }
        CommandGroup(replacing: .newItem) {
            Button(shell.t(.open)) { shell.openPanel() }.keyboardShortcut("o")
            Button(shell.t(.addImage)) { shell.command("addImage") }.keyboardShortcut("i", modifiers: [.command, .shift])
                .disabled(!shell.inEditor)
            Button(shell.t(.openExample)) { shell.openExample() }.keyboardShortcut("e", modifiers: [.command, .shift])
            // Continuity Camera: the pages go into the open document, or a new one from the 보관함 (the page decides)
            Button(shell.t(.scanFromDeviceMenu)) { shell.scanFromMenu() }
                .disabled(shell.state.view == "loading" || shell.state.kiosk)
            Divider()
            Button(shell.t(.library)) { shell.command("home") }.keyboardShortcut("h", modifiers: [.command, .shift])
                .disabled(!shell.inEditor)
        }
        // replacing the save group takes the system's Close with it: Close is put back
        CommandGroup(replacing: .saveItem) {
            Button(shell.t(.close)) { (NSApp.keyWindow ?? NSApp.mainWindow)?.performClose(nil) }.keyboardShortcut("w")
            Divider()
            Button(shell.t(.saveAsFile)) { shell.command("export") }.keyboardShortcut("s").disabled(!shell.inEditor)
        }
        // printing is not something the page offers here: no Page Setup / Print that would print the web view
        CommandGroup(replacing: .printItem) {}
        CommandGroup(replacing: .undoRedo) {
            Button(shell.t(.undo)) { shell.editUndo(redo: false) }.keyboardShortcut("z")
            Button(shell.t(.redo)) { shell.editUndo(redo: true) }.keyboardShortcut("z", modifiers: [.command, .shift])
        }
        CommandGroup(after: .pasteboard) {
            Divider()
            Button(shell.t(.duplicate)) { shell.command("duplicate") }.keyboardShortcut("d").disabled(!shell.inEditor)
        }
        CommandGroup(before: .sidebar) {
            Button(shell.t(.zoomIn)) { shell.command("zoomIn") }.keyboardShortcut("=").disabled(!shell.inEditor)
            Button(shell.t(.zoomOut)) { shell.command("zoomOut") }.keyboardShortcut("-").disabled(!shell.inEditor)
            Button(shell.t(.actualSize)) { shell.command("actual") }.keyboardShortcut("0").disabled(!shell.inEditor)
            Button(shell.t(.fitWidth)) { shell.command("fitWidth") }.keyboardShortcut("9").disabled(!shell.inEditor)
            Button(shell.t(.fitPage)) { shell.command("fitPage") }.keyboardShortcut("8").disabled(!shell.inEditor)
            Divider()
            Button(shell.rail.hidden ? shell.t(.showRail) : shell.t(.hideRail)) { shell.setRailShown(shell.rail.hidden) }
                .keyboardShortcut("\\").disabled(!shell.inEditor)
            Button(shell.inspectorShown ? shell.t(.hideInspector) : shell.t(.showInspector)) { shell.inspectorShown.toggle() }
                .keyboardShortcut("\\", modifiers: [.command, .option]).disabled(!shell.inEditor)
            Divider()
        }
        CommandMenu(shell.t(.modes)) {
            ForEach(Array(shell.state.modes.enumerated()), id: \.element.id) { i, m in
                Button(m.label) { shell.setMode(m.id) }
                    .keyboardShortcut(KeyEquivalent(Character(String(i + 1))), modifiers: .command)
                    .disabled(!shell.inEditor)
            }
        }
        // Help: the support page in the browser (the app has no help book)
        CommandGroup(replacing: .help) {
            Button(shell.t(.support)) {
                if let s = SystemPlugin.links["support"], let url = URL(string: s) { NSWorkspace.shared.open(url) }
            }
        }
    }
}
