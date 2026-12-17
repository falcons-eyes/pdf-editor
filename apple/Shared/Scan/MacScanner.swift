#if os(macOS)
import AppKit

/// Continuity Camera on the Mac: "Scan Documents" (or "Take Photo") on a nearby iPhone or iPad signed in to the same
/// Apple Account. AppKit offers those items in a menu that holds a placeholder with `NSMenuItem.importFromDeviceIdentifier`,
/// as long as something in the responder chain takes images back (`validRequestor(forSendType: nil, returnType:)`):
/// the page's web view answers with this scan's receiver (FrameWebView in apple/Mac/Shell.swift). The phone scans with
/// its own corner finding and flattening; the result comes back as a PDF (a scan) or an image (a photo) through the
/// receiver's `readSelection(from:)`.
///
/// `scan()` pops the frame's menu (`presentMenu`, apple/Mac) at the button. Nothing picked: `[]`. Something picked: it
/// waits for the pages. AppKit says nothing when the person cancels on the phone, so a call that is still waiting when
/// the next one starts is answered `[]` (given up). Each scan takes a turn (`ScanTurns`) and hands AppKit a receiver of
/// its own carrying its token, so pages that arrive for a scan given up (the phone's pages from the first scan, after
/// the person started another) are dropped: never answered to the scan now waiting, never turned into pages. This
/// object answers the responder chain only while a scan of ours is under way (the menu is up, or a `scan()` waits):
/// the rest of the time "Import from iPhone or iPad" aimed at the page (a text field's context menu, say) is the web
/// view's own, and its picture never turns into pages.
@MainActor final class MacScanner: NSObject {
    static let jpeg = NSPasteboard.PasteboardType("public.jpeg")
    static let heic = NSPasteboard.PasteboardType("public.heic")
    /// What Continuity Camera may hand back: a scan as PDF, a photo as JPEG/HEIC, or what AppKit converts to.
    static let returnTypes: [NSPasteboard.PasteboardType] = [.pdf, jpeg, heic, .png, .tiff]

    /// Pops the menu with the Continuity Camera items at the button: true when an item was picked (the frame's).
    var presentMenu: (() -> Bool)?
    /// Whether the page takes scans now (not while it loads, not in sign here mode): the frame's.
    var accepting: () -> Bool = { true }
    private var turns = ScanTurns<CheckedContinuation<[ScanPage], Error>>()
    /// The receiver AppKit is handed for the scan under way (kept here: AppKit is not relied on to keep it).
    private var receiver: Receiver?
    /// The scan menu is up (`presentMenu` is running): AppKit asks who takes images back while it fills it in.
    private var menuOpen = false
    /// Whether a scan of ours is under way: the menu is up, or a `scan()` waits for the pages.
    var scanning: Bool { menuOpen || turns.waiting }

    func scan() async throws -> [ScanPage] {
        let turn = turns.begin()
        turn.givenUp?.resume(returning: [])
        receiver = Receiver(self, token: turn.token)
        guard let presentMenu else { throw BridgeError("unavailable", "no window to scan into") }
        // the menu runs its own event loop: start it from the run loop, not from inside WebKit's message callback
        let picked = await withCheckedContinuation { c in
            DispatchQueue.main.async {
                MainActor.assumeIsolated {
                    self.menuOpen = true
                    defer { self.menuOpen = false }
                    c.resume(returning: presentMenu())
                }
            }
        }
        guard picked else { return [] }
        print("scan: waiting for the device"); fflush(stdout)
        return try await withCheckedThrowingContinuation { c in
            // a later scan began while this menu was up: this one is over
            if !turns.wait(c, for: turn.token) { c.resume(returning: []) }
        }
    }

    /// The responder chain's question (FrameWebView): this scan's receiver takes images back, nothing is sent; only
    /// while a scan of ours is under way (`scanning`), so Continuity Camera aimed at anything else in the page isn't taken.
    func requestor(sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Any? {
        guard scanning, sendType == nil || sendType?.rawValue.isEmpty == true, let r = returnType, Self.returnTypes.contains(r), accepting() else { return nil }
        return receiver
    }

    /// Files from the receiver of the scan with `token`: answered to that scan if it still waits, dropped otherwise.
    fileprivate func received(_ files: [Data], token: Int) {
        guard turns.isCurrent(token) else { print("scan: dropped \(files.count) file(s) of a scan given up"); fflush(stdout); return }
        Task {
            let result: Result<[ScanPage], Error>
            do { result = .success(try await ScanPlugin.encode(files: files)) } catch { result = .failure(error) }
            // checked again: another scan may have begun while these were encoded
            guard let c = turns.claim(token) else { print("scan: dropped the pages of a scan given up"); fflush(stdout); return }
            c.resume(with: result)
        }
    }

    /// What AppKit hands the pages to: one per scan, carrying its turn's token.
    @MainActor private final class Receiver: NSObject, @preconcurrency NSServicesMenuRequestor {
        weak var scanner: MacScanner?
        let token: Int
        init(_ scanner: MacScanner, token: Int) { self.scanner = scanner; self.token = token }

        func readSelection(from pasteboard: NSPasteboard) -> Bool {
            // read now: the pasteboard is only ours during this call
            var files: [Data] = []
            if let pdf = pasteboard.data(forType: .pdf) {
                files = [pdf]
            } else {
                for item in pasteboard.pasteboardItems ?? [] {
                    if let t = [MacScanner.jpeg, MacScanner.heic, .png, .tiff].first(where: { item.types.contains($0) }), let d = item.data(forType: t) { files.append(d) }
                }
            }
            print("scan: received \(files.count) file(s) \(pasteboard.types?.map(\.rawValue) ?? [])"); fflush(stdout)
            guard !files.isEmpty, let scanner else { return false }
            scanner.received(files, token: token)
            return true
        }
    }
}
#endif
