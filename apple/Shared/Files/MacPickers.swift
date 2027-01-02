#if os(macOS)
import AppKit
import UniformTypeIdentifiers

/// The Mac's open and save panels, as window sheets, and Finder for the rest.
@MainActor final class MacPickers: Pickers {
    /// The window the panels hang from (the app's one document window).
    var window: () -> NSWindow? = { NSApp.keyWindow ?? NSApp.mainWindow ?? NSApp.windows.first(where: { $0.isVisible }) }

    static func types(_ kind: String) -> [UTType] {
        switch kind {
        case "image": return [.png, .jpeg, .webP, .gif, .bmp]
        case "cert": return [UTType(filenameExtension: "p12"), UTType(filenameExtension: "pfx")].compactMap { $0 }
        case "folder": return []
        default: return [.pdf]
        }
    }

    private func run(_ panel: NSSavePanel) async -> Bool {
        if let w = window() {
            return await withCheckedContinuation { c in panel.beginSheetModal(for: w) { c.resume(returning: $0 == .OK) } }
        }
        return panel.runModal() == .OK
    }

    func pick(kind: String, multiple: Bool, start: URL?, title: String?, ok: String?) async -> [URL] {
        let panel = NSOpenPanel()
        if kind == "folder" {
            panel.canChooseDirectories = true
            panel.canChooseFiles = false
            panel.canCreateDirectories = true
        } else {
            panel.allowedContentTypes = Self.types(kind)
            panel.allowsMultipleSelection = multiple
        }
        if let title { panel.message = title }
        if let ok { panel.prompt = ok }
        if let start { panel.directoryURL = start.hasDirectoryPath ? start : start.deletingLastPathComponent() }
        return await run(panel) ? panel.urls : []
    }

    func save(name: String, types: [UTType], start: URL?, title: String?) async -> URL? {
        let panel = NSSavePanel()
        panel.allowedContentTypes = types
        panel.nameFieldStringValue = name
        panel.canCreateDirectories = true
        panel.canSelectHiddenExtension = true
        if let title { panel.message = title }
        if let start { panel.directoryURL = start }
        return await run(panel) ? panel.url : nil
    }

    func openPath(_ url: URL) async throws {
        guard FileManager.default.fileExists(atPath: url.path) else { throw BridgeError("ENOENT", "no such file or directory: \(url.lastPathComponent)") }
        let config = NSWorkspace.OpenConfiguration()
        _ = try await NSWorkspace.shared.open(url, configuration: config)
    }

    func showInFolder(_ url: URL) async throws {
        NSWorkspace.shared.activateFileViewerSelecting([url])
    }

    func trash(_ url: URL) async throws {
        do { try FileManager.default.trashItem(at: url, resultingItemURL: nil) } catch { throw BridgeError.from(error, path: url.lastPathComponent) }
    }
}
#endif
