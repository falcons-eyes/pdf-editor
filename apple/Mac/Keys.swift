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
        if (k === "o" || k === "s" || k === "f" || k === "g" || k === "p" || k === "=" || k === "-" || k === "0" || k === "9" || k === "8") return true;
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

    /// One of the page's commands by name (its own menu's table), under the page's guards.
    func pageCommand(_ cmd: String) { run("window.__pdfe?.runCommand?.(\(jsString(cmd))); void 0") }
    /// ⌘F: the document's find bar; on the 보관함 its search field
    func find() { if inEditor { webView.map { _ = $0.window?.makeFirstResponder($0) }; pageCommand("findText") } else { searching = true } }
    func find(next: Bool) { run("window.__pdfeFindBar?.\(next ? "next" : "prev")(); void 0") }
    func printDocument() {
        guard inEditor, !state.kiosk, let webView else { return }
        let title = state.title
        Task {
            do { try await PrintDocument.run(webView, title: title) } catch {
                print("print: \(error)"); fflush(stdout)
                let a = NSAlert(); a.messageText = t(.printFailed); a.informativeText = t(.printFailedHint); a.addButton(withTitle: t(.ok))
                if let w = webView.window { a.beginSheetModal(for: w) { _ in } }
            }
        }
    }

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

    /// what needs a document, and what needs the page to be there at all: dimmed, not hidden. In sign here mode nothing
    /// in the menu bar works: the customer at the screen must not get to the Library
    private var noDoc: Bool { !shell.inEditor || shell.state.kiosk }
    private var off: Bool { shell.state.view == "loading" || shell.state.kiosk }

    var body: some Commands {
        // About: the page's own 정보 dialog, as a sheet
        CommandGroup(replacing: .appInfo) {
            Button(shell.t(.about)) { shell.showAbout() }.disabled(off)
        }
        CommandGroup(replacing: .newItem) {
            Button(shell.t(.open)) { shell.openPanel() }.keyboardShortcut("o").disabled(off)
            Menu(shell.t(.openRecent)) {
                ForEach(shell.recents, id: \.self) { url in Button(url.lastPathComponent) { shell.open(url) } }
                Divider()
                Button(shell.t(.clearMenu)) { shell.clearRecents() }.disabled(shell.recents.isEmpty)
            }
            .disabled(off)
            Button(shell.t(.openExample)) { shell.openExample() }.disabled(off)
            Divider()
            Button(shell.t(.addImage)) { shell.command("addImage") }.keyboardShortcut("i", modifiers: [.command, .shift]).disabled(noDoc)
            // Continuity Camera: the pages go into the open document, or a new one from the 보관함 (the page decides)
            Button(shell.t(.scanFromDeviceMenu)) { shell.scanFromMenu() }.disabled(off)
            Divider()
            Button(shell.t(.library)) { shell.command("home") }.keyboardShortcut("h", modifiers: [.command, .shift]).disabled(noDoc)
        }
        // replacing the save group takes the system's Close with it: Close is put back
        CommandGroup(replacing: .saveItem) {
            Button(shell.t(.close)) { (NSApp.keyWindow ?? NSApp.mainWindow)?.performClose(nil) }.keyboardShortcut("w")
            Divider()
            Button(shell.t(.saveAsFile)) { shell.command("export") }.keyboardShortcut("s").disabled(noDoc)
            Button(shell.t(.saveForm)) { shell.pageCommand("saveForm") }.disabled(noDoc)
        }
        // the finished document (PrintDocument), not the web view
        CommandGroup(replacing: .printItem) {
            Button(shell.t(.print)) { shell.printDocument() }.keyboardShortcut("p").disabled(noDoc)
        }
        CommandGroup(replacing: .undoRedo) {
            Button(shell.t(.undo)) { shell.editUndo(redo: false) }.keyboardShortcut("z")
            Button(shell.t(.redo)) { shell.editUndo(redo: true) }.keyboardShortcut("z", modifiers: [.command, .shift])
        }
        CommandGroup(after: .pasteboard) {
            Divider()
            Button(shell.t(.duplicate)) { shell.command("duplicate") }.keyboardShortcut("d").disabled(noDoc)
        }
        CommandGroup(replacing: .textEditing) {
            Button(shell.t(.find)) { shell.find() }.keyboardShortcut("f").disabled(off || (!shell.inEditor && shell.home.search == nil))
            Button(shell.t(.findNext)) { shell.find(next: true) }.keyboardShortcut("g").disabled(noDoc)
            Button(shell.t(.findPrevious)) { shell.find(next: false) }.keyboardShortcut("g", modifiers: [.command, .shift]).disabled(noDoc)
        }
        CommandGroup(before: .sidebar) {
            Button(shell.t(.zoomIn)) { shell.command("zoomIn") }.keyboardShortcut("=").disabled(noDoc)
            Button(shell.t(.zoomOut)) { shell.command("zoomOut") }.keyboardShortcut("-").disabled(noDoc)
            Button(shell.t(.actualSize)) { shell.command("actual") }.keyboardShortcut("0").disabled(noDoc)
            Button(shell.t(.fitWidth)) { shell.command("fitWidth") }.keyboardShortcut("9").disabled(noDoc)
            Button(shell.t(.fitPage)) { shell.command("fitPage") }.keyboardShortcut("8").disabled(noDoc)
            Divider()
            Button(shell.rail.hidden ? shell.t(.showRail) : shell.t(.hideRail)) { shell.setRailShown(shell.rail.hidden) }
                .keyboardShortcut("\\").disabled(noDoc)
            Button(shell.inspectorShown ? shell.t(.hideInspector) : shell.t(.showInspector)) { shell.inspectorShown.toggle() }
                .keyboardShortcut("i", modifiers: [.command, .option]).disabled(noDoc)
            Divider()
        }
        CommandMenu(shell.t(.modes)) {
            // there from the start (the page names them once it is up): a menu is only filled in again when it is opened,
            // and ⌘1–4 must work before that
            ForEach(Array(["sign", "cover", "pages", "check"].enumerated()), id: \.element) { i, id in
                let m = shell.state.modes.first { $0.id == id } ?? .init(id: id, label: id)
                // a checkmark on the current one
                Toggle(m.label, isOn: Binding(get: { shell.inEditor && shell.state.mode == m.id }, set: { _ in shell.setMode(m.id) }))
                    .keyboardShortcut(KeyEquivalent(Character(String(i + 1))), modifiers: .command)
                    .disabled(noDoc)
            }
        }
        // what the page offers beyond the four modes, where the menu bar can be searched for it
        CommandMenu(shell.t(.tools)) {
            Button(shell.t(.findCover)) { shell.pageCommand("findCover") }.disabled(noDoc)
            Button(shell.t(.presend)) { shell.pageCommand("presend") }.disabled(noDoc)
            Button(shell.t(.kit)) { shell.pageCommand("kit") }.disabled(off)
            Button(shell.t(.makeMany)) { shell.pageCommand("makeMany") }.disabled(noDoc)
            Divider()
            Button(shell.t(.verify)) { shell.pageCommand("verify") }.disabled(off)
            Button(shell.t(.sealer)) { shell.pageCommand("sealer") }.disabled(off)
        }
        // Help: the support page in the browser (the app has no help book)
        CommandGroup(replacing: .help) {
            Button(shell.t(.help)) { Self.link("support") }.keyboardShortcut("?")
            Divider()
            Button(shell.t(.privacy)) { Self.link("privacy") }
        }
    }

    private static func link(_ key: String) {
        if let s = SystemPlugin.links[key], let url = URL(string: s) { NSWorkspace.shared.open(url) }
    }
}
