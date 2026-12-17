import Foundation

/// `desktop.scanPages()` (apple-desktop.js): paper in through the platform's own scanner, out as flattened JPEGs the
/// page turns into pages (`scanToPages`, docs/superpowers/specs/2026-12-16-scan-camera-design.md).
///   iPhone/iPad: VisionKit's document camera (its own corner finding and flattening) [IOSScanner]. Only where
///     `VNDocumentCameraViewController.isSupported`: elsewhere System.info says `scan: false` and the page gets no
///     `scanPages` at all. (The iOS 27 Simulator says yes and shows the camera, with no picture: scan nothing there.)
///   Mac: Continuity Camera, "Scan Documents" / "Take Photo" on a nearby iPhone or iPad, from a menu the frame pops at
///     the button [MacScanner].
/// `pages` answers `[{ jpeg: base64, w, h }]`, `[]` when the person cancels. Pages scanned without a `scanPages()`
/// call waiting (the Mac's File menu, the iPad's menu) reach the page as the window event `pdfe:scanned` with `detail`
/// the same list (apple-desktop.js, from the `scanned` event). A Mac scan whose pages arrive after a later scan began
/// (its call was given up) is dropped (MacScanner, ScanTurns).
/// Rejections: "unavailable: …" (no scanner here), "EPERM: …" (camera access turned off), "EBUSY: …" (the scanner is
/// already up), "failed: …".
@MainActor final class ScanPlugin: BridgePlugin {
    weak var bridge: Bridge?
    #if os(iOS)
    let scanner = IOSScanner()
    #else
    let scanner = MacScanner()
    #endif

    /// Whether this device can scan at all (System.info's `scan`).
    static var supported: Bool {
        #if os(iOS)
        IOSScanner.supported
        #else
        true
        #endif
    }

    init() {
        #if os(iOS)
        scanner.unasked = { [weak self] pages in self?.deliver(pages) }
        #endif
    }

    func call(_ method: String, _ a: Args) async throws -> Any? {
        switch method {
        case "pages":
            guard Self.supported else { throw BridgeError("unavailable", "this device has no document camera") }
            return try await scanner.scan().map(\.bridged)
        #if DEBUG
        case "debugPages":
            // Debug builds only (window.__sealworksTest.Scan): image or PDF files through the same encoder as a real
            // scan, for the Simulator (no picture there) and scripts. `paths` are files the app can read (its container's
            // tmp, or anywhere in the Simulator); `deliver` sends them as the `scanned` event instead of answering them.
            var pages: [ScanPage] = []
            for p in a.strings("paths") {
                let data: Data
                do { data = try Data(contentsOf: URL(fileURLWithPath: p)) } catch { throw BridgeError.from(error, path: p) }
                pages += try await Self.encode(files: [data])
            }
            if a.bool("deliver") { deliver(pages); return [] }
            return pages.map(\.bridged)
        #endif
        default:
            throw BridgeError("EINVAL", "unknown method Scan.\(method)")
        }
    }

    /// A scan the frame started itself (a menu item, not the page): its pages arrive as `pdfe:scanned`.
    func scanFromFrame() {
        guard Self.supported else { return }
        Task {
            do {
                let pages = try await scanner.scan()
                if !pages.isEmpty { deliver(pages) }
            } catch {
                print("scan: \(error)"); fflush(stdout)
            }
        }
    }

    /// Pages nobody's `scanPages()` is waiting for: the page hears them as `pdfe:scanned`.
    func deliver(_ pages: [ScanPage]) {
        print("scan: \(pages.count) page(s) to the page as an event"); fflush(stdout)
        bridge?.emit("scanned", ["pages": pages.map(\.bridged)])
    }

    /// Image files or PDFs (a pasteboard's, a test's) through the encoder, off the main thread.
    nonisolated static func encode(files: [Data]) async throws -> [ScanPage] {
        let result: Result<[ScanPage], Error> = await Task.detached(priority: .userInitiated) {
            Result {
                try files.flatMap { d -> [ScanPage] in
                    d.starts(with: Array("%PDF".utf8)) ? try ScanEncoder.pages(pdf: d) : [try ScanEncoder.page(data: d)]
                }
            }
        }.value
        do { return try result.get() } catch { throw BridgeError("failed", "\(error)") }
    }
}
