#if os(macOS)
import AppKit

/// Continuity Camera on the Mac: "Scan Documents" (or "Take Photo") on a nearby iPhone or iPad signed in to the same
/// Apple Account. AppKit offers those items in a menu that holds a placeholder with `NSMenuItem.importFromDeviceIdentifier`,
/// as long as something in the responder chain takes images back (`validRequestor(forSendType: nil, returnType:)`):
/// the page's web view answers with this object (FrameWebView in apple/Mac/Shell.swift). The phone scans with its own
/// corner finding and flattening; the result comes back as a PDF (a scan) or an image (a photo) through
/// `readSelection(from:)`.
///
/// `scan()` pops the frame's menu (`presentMenu`, apple/Mac) at the button. Nothing picked: `[]`. Something picked: it
/// waits for the pages. AppKit says nothing when the person cancels on the phone, so a call that is still waiting when
/// the next one starts is answered `[]`, and pages that arrive with no call waiting go to `unasked` (the page's
/// `pdfe:scanned` event), never lost. This object answers the responder chain only while a scan of ours is under way
/// (the menu is up, or a `scan()` waits): the rest of the time "Import from iPhone or iPad" aimed at the page (a text
/// field's context menu, say) is the web view's own, and its picture never turns into pages.
@MainActor final class MacScanner: NSObject, @preconcurrency NSServicesMenuRequestor {
    static let jpeg = NSPasteboard.PasteboardType("public.jpeg")
    static let heic = NSPasteboard.PasteboardType("public.heic")
    /// What Continuity Camera may hand back: a scan as PDF, a photo as JPEG/HEIC, or what AppKit converts to.
    static let returnTypes: [NSPasteboard.PasteboardType] = [.pdf, jpeg, heic, .png, .tiff]

    var unasked: (([ScanPage]) -> Void)?
    /// Pops the menu with the Continuity Camera items at the button: true when an item was picked (the frame's).
    var presentMenu: (() -> Bool)?
    /// Whether the page takes scans now (not while it loads, not in sign here mode): the frame's.
    var accepting: () -> Bool = { true }
    private var pending: CheckedContinuation<[ScanPage], Error>?
    /// The scan menu is up (`presentMenu` is running): AppKit asks who takes images back while it fills it in.
    private var menuOpen = false
    /// Whether a scan of ours is under way: the menu is up, or a `scan()` waits for the pages.
    var scanning: Bool { menuOpen || pending != nil }

    func scan() async throws -> [ScanPage] {
        if let old = pending { pending = nil; old.resume(returning: []) }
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
        return try await withCheckedThrowingContinuation { pending = $0 }
    }

    /// The responder chain's question (FrameWebView): this object takes images back, nothing is sent; only while a
    /// scan of ours is under way (`scanning`), so Continuity Camera aimed at anything else in the page isn't taken.
    func requestor(sendType: NSPasteboard.PasteboardType?, returnType: NSPasteboard.PasteboardType?) -> Any? {
        guard scanning, sendType == nil || sendType?.rawValue.isEmpty == true, let r = returnType, Self.returnTypes.contains(r), accepting() else { return nil }
        return self
    }

    func readSelection(from pasteboard: NSPasteboard) -> Bool {
        // read now: the pasteboard is only ours during this call
        var files: [Data] = []
        if let pdf = pasteboard.data(forType: .pdf) {
            files = [pdf]
        } else {
            for item in pasteboard.pasteboardItems ?? [] {
                if let t = [Self.jpeg, Self.heic, .png, .tiff].first(where: { item.types.contains($0) }), let d = item.data(forType: t) { files.append(d) }
            }
        }
        print("scan: received \(files.count) file(s) \(pasteboard.types?.map(\.rawValue) ?? [])"); fflush(stdout)
        guard !files.isEmpty else { return false }
        Task {
            let result: Result<[ScanPage], Error>
            do { result = .success(try await ScanPlugin.encode(files: files)) } catch { result = .failure(error) }
            if let c = pending {
                pending = nil
                c.resume(with: result)
            } else if case .success(let pages) = result, !pages.isEmpty {
                unasked?(pages)
            }
        }
        return true
    }
}
#endif
