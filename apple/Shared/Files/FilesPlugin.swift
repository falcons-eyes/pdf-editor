import Foundation
import UniformTypeIdentifiers

/// The system's file UI, drawn by each platform (MacPickers, IOSPickers). Every URL handed back is one the user chose,
/// with the sandbox access that comes with that choice.
@MainActor protocol Pickers: AnyObject {
    /// Files (or one folder for kind "folder") to open; empty when cancelled.
    func pick(kind: String, multiple: Bool, start: URL?, title: String?, ok: String?) async -> [URL]
    /// Where to save a new file called `name`; nil when cancelled. On iOS the picker creates the (empty) file.
    func save(name: String, types: [UTType], start: URL?, title: String?) async -> URL?
    func openPath(_ url: URL) async throws
    func showInFolder(_ url: URL) async throws
    func trash(_ url: URL) async throws
}

/// desktop.fs, desktop.dialog, desktop.access, desktop.shell and documents handed to the app (apple-desktop.js).
@MainActor final class FilesPlugin: BridgePlugin {
    let places: Places
    let pickers: Pickers
    weak var bridge: Bridge?
    private var opened: [String] = []
    /// Files a save picker made this launch and nothing has written yet: the only ones `discard` may remove.
    private var unwrittenSaves = Set<String>()
    private var pageReady = false
    private let fm = FileManager.default

    init(places: Places, pickers: Pickers) {
        self.places = places
        self.pickers = pickers
    }

    /// The bytes of a file for the scheme handler's `/_files/read?path=` (apple-desktop.js's readFile).
    func readRoute(_ url: URL) async -> (status: Int, body: Data, type: String) {
        // the page builds the query with URLSearchParams (form encoding: a space is "+", a "+" is "%2B"), which
        // URLComponents doesn't decode: "~/Library/Application+Support/…" would not be found
        var c = URLComponents(url: url, resolvingAgainstBaseURL: false)
        let query = c?.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%20")
        c?.percentEncodedQuery = query
        let page = c?.queryItems?.first(where: { $0.name == "path" })?.value ?? ""
        do {
            let u = try places.readable(page)
            let data = try places.withAccess(u) { try Data(contentsOf: u, options: .mappedIfSafe) }
            return (200, data, "application/octet-stream")
        } catch {
            return AppSchemeHandler.failure(error, path: page)
        }
    }

    /// A document handed over by the system (Finder, the Dock, "Open in", the share sheet, a drop on the window).
    func open(_ page: String) {
        if pageReady { bridge?.emit("openFile", ["path": page]) } else { opened.append(page) }
    }

    func call(_ method: String, _ a: Args) async throws -> Any? {
        switch method {
        case "writeFile":
            let page = try a.string("path"), data = try a.data("data")
            let (u, exclusive) = try places.writable(page, .write, tree: false)
            do {
                try places.withAccess(u) {
                    if exclusive && fm.fileExists(atPath: u.path) { throw BridgeError("EPERM", "replacing an existing file needs the save panel: \(page)") }
                    try data.write(to: u, options: .atomic)
                }
            } catch { throw BridgeError.from(error, path: page) }
            places.grantWritten(u)
            unwrittenSaves.remove(page)
            return nil

        case "readdir":
            let page = try a.string("path")
            let u = try places.readable(page)
            let entries: [[String: Any]] = try wrap(page) {
                try places.withAccess(u) {
                    try fm.contentsOfDirectory(at: u, includingPropertiesForKeys: [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey], options: [])
                        .map { e -> [String: Any] in
                            let v = try? e.resourceValues(forKeys: [.isDirectoryKey, .isRegularFileKey, .isSymbolicLinkKey])
                            let link = v?.isSymbolicLink ?? false
                            let target = link ? (try? e.resolvingSymlinksInPath().resourceValues(forKeys: [.isDirectoryKey, .isRegularFileKey])) : v
                            return ["name": e.lastPathComponent, "isFile": target?.isRegularFile ?? false, "isDirectory": target?.isDirectory ?? false, "isSymbolicLink": link]
                        }
                        .sorted { ($0["name"] as! String) < ($1["name"] as! String) }
                }
            }
            return ["entries": entries]

        case "stat":
            let page = try a.string("path")
            return try wrap(page) { try stat(places.readable(page)) }

        case "exists":
            let page = try a.string("path")
            let ok = (try? wrap(page) { _ = try stat(places.readable(page)) }) != nil
            return ["exists": ok]

        case "mkdir":
            let page = try a.string("path")
            let (u, _) = try places.writable(page, .mkdir, tree: false)
            try wrap(page) { try places.withAccess(u) { try fm.createDirectory(at: u, withIntermediateDirectories: a.bool("recursive")) } }
            return nil

        case "rename":
            let from = try a.string("from"), to = try a.string("to")
            let (src, _) = try places.writable(from, .remove, tree: true), (dst, _) = try places.writable(to, .replace, tree: true)
            try wrap(from) {
                try places.withAccess(src) {
                    try places.withAccess(dst) {
                        if fm.fileExists(atPath: dst.path) { _ = try fm.replaceItemAt(dst, withItemAt: src) } else { try fm.moveItem(at: src, to: dst) }
                    }
                }
            }
            return nil

        case "rm":
            let page = try a.string("path")
            let (u, _) = try places.writable(page, .remove, tree: false)
            try wrap(page) {
                try places.withAccess(u) {
                    var dir: ObjCBool = false
                    guard fm.fileExists(atPath: u.path, isDirectory: &dir) else {
                        if a.bool("force") { return }
                        throw BridgeError("ENOENT", "no such file or directory: \(page)")
                    }
                    // the page only deletes its own single files: a folder is never removed
                    if dir.boolValue { throw BridgeError("EPERM", "refusing to delete a folder: \(page)") }
                    try fm.removeItem(at: u)
                }
            }
            return nil

        case "copyFile":
            let from = try a.string("from"), to = try a.string("to")
            let src = try places.readable(from), (dst, _) = try places.writable(to, .replace, tree: true)
            try wrap(from) {
                let data = try places.withAccess(src) { try Data(contentsOf: src) }
                try places.withAccess(dst) { try data.write(to: dst, options: .atomic) }
            }
            return nil

        case "pick":
            let kind = a.optString("kind") ?? "pdf"
            let start = a.optString("start").flatMap { try? places.readable($0) }
            let urls = await pickers.pick(kind: kind, multiple: a.bool("multiple"), start: start, title: a.optString("title"), ok: a.optString("ok"))
            if urls.isEmpty { return ["paths": [String]()] }
            let paths = try urls.map { kind == "folder" ? try places.adoptFolder($0) : try places.adoptFile($0, siblings: kind == "pdf") }
            return ["paths": paths]

        case "save", "saveBackup":
            let name = try a.string("name")
            let types: [UTType] = method == "saveBackup" ? [UTType(filenameExtension: "p12") ?? .data] : [.pdf]
            let start = a.optString("start").flatMap { try? places.readable($0) }
            guard let u = await pickers.save(name: name, types: types, start: start, title: a.optString("title")) else { return ["path": NSNull()] }
            let page = try places.adoptFile(u, siblings: false)
            unwrittenSaves.insert(page)
            return ["path": page]

        case "access":
            let page = try a.string("path")
            let folder = a.optString("kind") == "folder"
            let start = (try? places.readable(page))?.deletingLastPathComponent()
            guard let u = await pickers.pick(kind: folder ? "folder" : "pdf", multiple: false, start: start, title: nil, ok: nil).first else { return ["path": NSNull()] }
            return ["path": folder ? try places.adoptFolder(u) : try places.adoptFile(u, siblings: true)]

        case "discard":
            // the empty file a save picker made for a write that failed
            // only the exact file a save picker returned this launch, only while it is still an empty regular file
            let page = try a.string("path")
            guard unwrittenSaves.remove(page) != nil else { throw BridgeError("EPERM", "only an unwritten file from a save panel can be discarded: \(page)") }
            let u = try places.writable(page, .remove, tree: false).url
            try? places.withAccess(u) {
                let at = try fm.attributesOfItem(atPath: u.path)
                if at[.type] as? FileAttributeType == .typeRegular, (at[.size] as? Int) == 0 { try fm.removeItem(at: u) }
            }
            #if os(iOS)
            (places as? IOSPlaces)?.forget(page)
            #endif
            return nil

        case "openPath":
            // only folders and documents or images, never programs, bundles or scripts (desktop/src/main.js OPENABLE)
            let page = try a.string("path")
            let u = try places.readable(page)
            // judge what a link points at, and open that same target: a "x.pdf" link to an app is not a document
            let (target, v) = try wrap(page) {
                try places.withAccess(u) {
                    let t = u.resolvingSymlinksInPath()
                    return (t, try t.resourceValues(forKeys: [.isDirectoryKey, .isPackageKey, .isSymbolicLinkKey, .contentTypeKey]))
                }
            }
            let folder = v.isDirectory == true && v.isPackage != true
            let document = v.isDirectory != true && v.isSymbolicLink != true
                && ["pdf", "png", "jpg", "jpeg", "webp", "gif", "bmp", "heic", "tif", "tiff"].contains(target.pathExtension.lowercased())
                && (v.contentType.map { $0.conforms(to: .pdf) || $0.conforms(to: .image) } ?? false)
            guard folder || document else { throw BridgeError("EPERM", "not a document: \(page)") }
            try await pickers.openPath(target)
            return nil

        case "showItemInFolder":
            let page = try a.string("path")
            try await pickers.showInFolder(places.readable(page))
            return nil

        case "trashItem":
            let page = try a.string("path")
            let (u, _) = try places.writable(page, .remove, tree: true)
            let dir = try wrap(page) { try places.withAccess(u) { try u.resourceValues(forKeys: [.isDirectoryKey]).isDirectory == true } }
            if dir { throw BridgeError("EPERM", "refusing to trash a folder: \(page)") }
            try await pickers.trash(u)
            return nil

        case "openReady":
            pageReady = true
            defer { opened.removeAll() }
            return ["paths": opened]

        default:
            throw BridgeError("EINVAL", "unknown method Files.\(method)")
        }
    }

    private func stat(_ u: URL) throws -> [String: Any] {
        try places.withAccess(u) {
            let attrs = try fm.attributesOfItem(atPath: u.path)
            let link = (attrs[.type] as? FileAttributeType) == .typeSymbolicLink
            let target = link ? ((try? fm.attributesOfItem(atPath: u.resolvingSymlinksInPath().path)) ?? attrs) : attrs
            let type = target[.type] as? FileAttributeType
            // the sandbox lets anyone read metadata: open it to learn whether the app may actually read it (EPERM)
            if type == .typeDirectory { _ = try fm.contentsOfDirectory(atPath: u.path) }
            else { let h = try FileHandle(forReadingFrom: u); try h.close() }
            let mtime = (target[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0
            return [
                "size": (target[.size] as? NSNumber)?.intValue ?? 0,
                "mtimeMs": (mtime * 1000).rounded(),
                "isFile": type == .typeRegular,
                "isDirectory": type == .typeDirectory,
                "isSymbolicLink": link,
            ]
        }
    }

    /// Foundation's errors in the page's words, naming the page's path.
    private func wrap<T>(_ page: String, _ body: () throws -> T) throws -> T {
        do { return try body() } catch { throw BridgeError.from(error, path: page) }
    }
}
