#if os(iOS)
import Foundation

/// iPhone and iPad follow the Android app's rule: documents come through the system's picker, "Open in" or the share
/// sheet, never by path (mobile/src/android-desktop.js). The page sees
///   "~/Library/Application Support/PDF Editor/…"  the app's private store (Application Support/PDF Editor)
///   "/ios/<id>/<name>"                            a document the user picked, created or shared (or a file in a folder)
///   "/ios/<id>"                                   a picked folder (or the document itself)
/// and anything else is EPERM. A small table keeps each id's security-scoped bookmark, so access survives a relaunch.
@MainActor final class IOSPlaces: Places {
    struct Doc: Codable { var name: String; var folder: Bool; var bookmark: Data }

    let store: URL
    private let tableFile: URL
    private var docs: [String: Doc] = [:]

    init(fileManager fm: FileManager = .default) {
        let appSupport = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        store = appSupport.appendingPathComponent("PDF Editor", isDirectory: true)
        let own = appSupport.appendingPathComponent("Sealworks", isDirectory: true)
        tableFile = own.appendingPathComponent("documents.plist")
        try? fm.createDirectory(at: store, withIntermediateDirectories: true)
        try? fm.createDirectory(at: own, withIntermediateDirectories: true)
        if let data = try? Data(contentsOf: tableFile), let t = try? PropertyListDecoder().decode([String: Doc].self, from: data) { docs = t }
        // nothing of the app's own is backed up to iCloud by accident: the store is the person's, the table is not
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var ownURL = own
        try? ownURL.setResourceValues(values)
    }

    private func saveTable() {
        if let data = try? PropertyListEncoder().encode(docs) { try? data.write(to: tableFile, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication]) }
    }

    // MARK: page path -> place

    private enum Place { case store(URL); case doc(id: String, child: String?) }

    private func place(_ page: String) throws -> Place {
        guard !page.isEmpty, !page.contains("\0") else { throw BridgeError("EINVAL", "invalid path: \(page)") }
        var q = page.replacingOccurrences(of: "//", with: "/")
        if q.count > 1, q.hasSuffix("/") { q.removeLast() }
        let storePage = Self.storePage
        if q == storePage || q.hasPrefix(storePage + "/") {
            let rel = q.dropFirst(storePage.count).split(separator: "/").map(String.init)
            if rel.contains(where: { $0 == "." || $0 == ".." }) { throw BridgeError("EINVAL", "invalid path: \(page)") }
            if rel.first == "seal" { throw BridgeError("EPERM", "the sealer key folder is private: \(page)") }
            return .store(rel.reduce(store) { $0.appendingPathComponent($1) })
        }
        let parts = q.split(separator: "/").map(String.init)
        if parts.count >= 2, parts.count <= 3, parts[0] == "ios", parts[1].range(of: "^[a-z0-9]{4,40}$", options: .regularExpression) != nil {
            let child = parts.count == 3 ? parts[2] : nil
            if let c = child, c == "." || c == ".." { throw BridgeError("EINVAL", "invalid path: \(page)") }
            return .doc(id: parts[1], child: child)
        }
        throw BridgeError("EPERM", "this app only reaches documents you pick or share with it: \(page)")
    }

    private func resolve(_ id: String) throws -> URL {
        guard let d = docs[id] else { throw BridgeError("EPERM", "access to this document was not kept: /ios/\(id)") }
        var stale = false
        guard let u = try? URL(resolvingBookmarkData: d.bookmark, options: [], relativeTo: nil, bookmarkDataIsStale: &stale) else {
            throw BridgeError("EPERM", "access to this document was lost: /ios/\(id)")
        }
        if stale, u.startAccessingSecurityScopedResource() {
            defer { u.stopAccessingSecurityScopedResource() }
            if let fresh = try? u.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil) {
                docs[id]?.bookmark = fresh
                saveTable()
            }
        }
        return u
    }

    private func url(of p: Place) throws -> URL {
        switch p {
        case .store(let u): return u
        case .doc(let id, let child):
            let root = try resolve(id)
            guard let child, docs[id]?.folder == true else { return root }
            return root.appendingPathComponent(child)
        }
    }

    func readable(_ page: String) throws -> URL { try url(of: place(page)) }

    func writable(_ page: String, _ op: WriteOp, tree: Bool) throws -> (url: URL, exclusive: Bool) {
        let p = try place(page)
        // the store itself holds the sealer key folder: it may be made, never replaced, removed or renamed (as MacPlaces)
        if case .store(let u) = p, u.standardizedFileURL.path == store.standardizedFileURL.path, op != .mkdir {
            throw BridgeError("EPERM", "this folder holds the sealer key: \(page)")
        }
        if case .doc(let id, let child) = p, child == nil, docs[id]?.folder == true, op != .mkdir {
            throw BridgeError("EPERM", "a folder you picked can't be replaced or removed: \(page)")
        }
        return (try url(of: p), false)
    }

    func page(for url: URL) -> String? {
        let p = url.standardizedFileURL.path, s = store.standardizedFileURL.path
        if p == s { return Self.storePage }
        if p.hasPrefix(s + "/") { return Self.storePage + "/" + p.dropFirst(s.count + 1) }
        return nil
    }

    // MARK: access

    /// The scoped root of a document URL: the document itself, or the folder it was reached through.
    private func scopedRoot(for url: URL) -> URL? {
        let path = url.standardizedFileURL.path
        for (id, d) in docs {
            guard let root = try? resolve(id) else { continue }
            let r = root.standardizedFileURL.path
            if path == r || (d.folder && path.hasPrefix(r + "/")) { return root }
        }
        return nil
    }

    func withAccess<T>(_ url: URL, _ body: () throws -> T) throws -> T {
        if url.standardizedFileURL.path.hasPrefix(store.standardizedFileURL.path) { return try body() }
        guard let root = scopedRoot(for: url) else { return try body() }
        let started = root.startAccessingSecurityScopedResource()
        defer { if started { root.stopAccessingSecurityScopedResource() } }
        var result: Result<T, Error>!
        var coordError: NSError?
        NSFileCoordinator().coordinate(readingItemAt: url, options: [], error: &coordError) { _ in
            result = Result { try body() }
        }
        if let coordError { throw BridgeError.from(coordError, path: url.lastPathComponent) }
        return try result.get()
    }

    // MARK: documents handed over

    private func newId() -> String {
        let chars = Array("abcdefghijklmnopqrstuvwxyz0123456789")
        while true {
            let id = String((0..<12).map { _ in chars.randomElement()! })
            if docs[id] == nil { return id }
        }
    }

    /// Adopts a security-scoped URL; the same document picked again keeps its id (and the Library's record).
    private func adopt(_ url: URL, folder: Bool) throws -> String {
        let started = url.startAccessingSecurityScopedResource()
        defer { if started { url.stopAccessingSecurityScopedResource() } }
        let bookmark = try url.bookmarkData(options: [], includingResourceValuesForKeys: nil, relativeTo: nil)
        let path = url.standardizedFileURL.path
        let id = docs.first(where: { (try? resolve($0.key))?.standardizedFileURL.path == path })?.key ?? newId()
        docs[id] = Doc(name: url.lastPathComponent, folder: folder, bookmark: bookmark)
        saveTable()
        return folder ? "/ios/\(id)" : "/ios/\(id)/\(url.lastPathComponent)"
    }

    func adoptFile(_ url: URL, siblings: Bool) throws -> String { try adopt(url, folder: false) }
    func adoptFolder(_ url: URL) throws -> String { try adopt(url, folder: true) }
    func grantWritten(_ url: URL) {}

    /// Forgets a document (a save that was cancelled after the picker made it).
    func forget(_ page: String) {
        if case .doc(let id, _)? = try? place(page) { docs[id] = nil; saveTable() }
    }
}
#endif
