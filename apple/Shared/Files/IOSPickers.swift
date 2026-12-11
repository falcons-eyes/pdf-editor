#if os(iOS)
import QuickLook
import UIKit
import UniformTypeIdentifiers

/// The Files app's pickers (open, a folder, export for a new file), Quick Look and the share sheet.
@MainActor final class IOSPickers: NSObject, Pickers, UIDocumentPickerDelegate, QLPreviewControllerDataSource {
    /// The view controller the pickers are presented from: the top of the app's key window.
    var presenter: () -> UIViewController? = {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first { $0.activationState == .foregroundActive }
            ?? UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        var top = scene?.keyWindow?.rootViewController
        while let next = top?.presentedViewController, !next.isBeingDismissed { top = next }
        return top
    }
    private var pending: CheckedContinuation<[URL], Never>?
    private var previewURL: URL?

    static func types(_ kind: String) -> [UTType] {
        switch kind {
        case "image": return [.png, .jpeg, .webP, .gif, .bmp, .heic]
        case "cert": return [UTType(filenameExtension: "p12"), UTType(filenameExtension: "pfx")].compactMap { $0 }
        case "folder": return [.folder]
        default: return [.pdf]
        }
    }

    private func present(_ picker: UIDocumentPickerViewController) async -> [URL] {
        guard let from = presenter() else { return [] }
        picker.delegate = self
        pending?.resume(returning: [])
        return await withCheckedContinuation { c in
            pending = c
            from.present(picker, animated: true)
        }
    }

    func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        pending?.resume(returning: urls)
        pending = nil
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        pending?.resume(returning: [])
        pending = nil
    }

    func pick(kind: String, multiple: Bool, start: URL?, title: String?, ok: String?) async -> [URL] {
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: Self.types(kind), asCopy: false)
        picker.allowsMultipleSelection = multiple && kind != "folder"
        if let start { picker.directoryURL = start.hasDirectoryPath ? start : start.deletingLastPathComponent() }
        return await present(picker)
    }

    /// Exports an empty file called `name` (moved, not copied): the picker puts it where the person chose, and the URL
    /// it hands back is the app's to write. The page then writes the document into it.
    func save(name: String, types: [UTType], start: URL?, title: String?) async -> URL? {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let tmp = dir.appendingPathComponent(name)
        guard FileManager.default.createFile(atPath: tmp.path, contents: Data()) else { return nil }
        defer { try? FileManager.default.removeItem(at: dir) }
        let picker = UIDocumentPickerViewController(forExporting: [tmp], asCopy: false)
        if let start { picker.directoryURL = start }
        return await present(picker).first
    }

    func openPath(_ url: URL) async throws {
        guard let from = presenter() else { return }
        previewURL = url
        let ql = QLPreviewController()
        ql.dataSource = self
        from.present(ql, animated: true)
    }

    nonisolated func numberOfPreviewItems(in controller: QLPreviewController) -> Int { 1 }
    nonisolated func previewController(_ controller: QLPreviewController, previewItemAt index: Int) -> any QLPreviewItem {
        MainActor.assumeIsolated { (previewURL ?? URL(fileURLWithPath: "/")) as NSURL }
    }

    /// There is no folder to show on iOS: the share sheet offers the file to other apps and to Files.
    func showInFolder(_ url: URL) async throws {
        guard let from = presenter() else { return }
        let share = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        if let pop = share.popoverPresentationController {
            pop.sourceView = from.view
            pop.sourceRect = CGRect(x: from.view.bounds.midX, y: from.view.safeAreaInsets.top + 8, width: 1, height: 1)
            pop.permittedArrowDirections = [.up]
        }
        from.present(share, animated: true)
    }

    func trash(_ url: URL) async throws {
        throw BridgeError("EPERM", "documents can't be moved to the trash from this app: \(url.lastPathComponent)")
    }
}
#endif
