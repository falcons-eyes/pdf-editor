import Foundation

/// What a write may do, as desktop/src/writeguard.js names it: "write" (create or overwrite a file), "mkdir",
/// "remove" (rm, trash, the source of a rename), "replace" (the target of a rename or copy).
enum WriteOp { case write, mkdir, remove, replace }

/// Where the page's paths point, and what the page may do there. The Mac maps real paths (MacPlaces), iPhone and iPad
/// map the store and the documents the user handed over (IOSPlaces). Everything outside is EPERM: the page treats that
/// as "needs permission", never as "missing".
@MainActor protocol Places: AnyObject {
    /// The page's data store, `~/Library/Application Support/PDF Editor`.
    var store: URL { get }
    /// A page path to read (or list, or stat).
    func readable(_ page: String) throws -> URL
    /// A page path to change; `exclusive`: the file must be created new (next to an opened file on the Mac).
    func writable(_ page: String, _ op: WriteOp, tree: Bool) throws -> (url: URL, exclusive: Bool)
    /// An app URL in the page's words, or nil when the page has no way to name it.
    func page(for url: URL) -> String?
    /// Runs `body` with the security-scoped access that covers `url`, if any.
    func withAccess<T>(_ url: URL, _ body: () throws -> T) throws -> T
    /// The user handed the app this file (a panel, a picker, Finder, the share sheet): its page path.
    func adoptFile(_ url: URL, siblings: Bool) throws -> String
    /// The user handed the app this folder.
    func adoptFolder(_ url: URL) throws -> String
    /// A file this session made (a save panel's choice that was written): it may be written again.
    func grantWritten(_ url: URL)
}

extension Places {
    /// The page's own data folder in the page's words.
    static var storePage: String { "~/Library/Application Support/PDF Editor" }
}

/// Grants for this launch, as desktop/src/writeguard.js keeps them: exact files, folders (everything below), and the
/// folders of opened files (a new .pdf only). Paths are compared after resolving symlinks and in NFC, case-folded
/// (APFS and HFS+ are case-insensitive by default).
struct WriteGuard {
    private(set) var roots: [String] = []
    private var files = Set<String>()
    private var folders = Set<String>()
    private var siblings = Set<String>()

    init(roots: [URL]) { self.roots = roots.map { Self.canon($0) } }

    static func canon(_ url: URL) -> String {
        // resolve symlinks of the longest existing prefix
        var probe = url.standardizedFileURL
        var rest: [String] = []
        let fm = FileManager.default
        while !fm.fileExists(atPath: probe.path), probe.path != "/" {
            rest.insert(probe.lastPathComponent, at: 0)
            probe = probe.deletingLastPathComponent()
        }
        var resolved = probe.resolvingSymlinksInPath()
        for r in rest { resolved.appendPathComponent(r) }
        return resolved.path.precomposedStringWithCanonicalMapping.lowercased()
    }

    private static func inside(_ base: String, _ c: String) -> Bool { c.hasPrefix(base.hasSuffix("/") ? base : base + "/") }

    mutating func grantFile(_ url: URL, siblings alsoSiblings: Bool = false) {
        let c = Self.canon(url)
        files.insert(c)
        if alsoSiblings { siblings.insert((c as NSString).deletingLastPathComponent) }
    }
    mutating func grantFolder(_ url: URL) { folders.insert(Self.canon(url)) }

    /// May `op` land at url? -> exclusive (create new only). Throws EPERM.
    func check(_ url: URL, _ op: WriteOp, label: String) throws -> Bool {
        // writing through a dangling symlink would create its target, wherever that is
        if let dest = try? FileManager.default.destinationOfSymbolicLink(atPath: url.path),
           !FileManager.default.fileExists(atPath: url.path) {
            _ = dest
            throw BridgeError("EPERM", "refusing to write through a broken symbolic link: \(label)")
        }
        let c = Self.canon(url)
        let under = { (base: String) in Self.inside(base, c) || (op == .mkdir && c == base) }
        if roots.contains(where: under) { return false }
        if folders.contains(where: under) { return false }
        if op != .mkdir && files.contains(c) { return false }
        if op == .write, siblings.contains((c as NSString).deletingLastPathComponent), c.hasSuffix(".pdf") { return true }
        throw BridgeError("EPERM", "the app may only write into its own data folder or where you chose in this session (save panel, opened file or folder): \(label)")
    }
}

/// Security-scoped bookmarks kept across launches (the app's private file, never reachable from the page).
/// The Mac keeps them by path; iPhone/iPad by document id (IOSPlaces' table).
struct BookmarkFile<Key: Hashable & Codable> {
    let file: URL
    private(set) var entries: [Key: Data] = [:]

    init(file: URL) {
        self.file = file
        if let data = try? Data(contentsOf: file), let e = try? PropertyListDecoder().decode([Key: Data].self, from: data) { entries = e }
    }

    mutating func set(_ key: Key, _ bookmark: Data?) {
        entries[key] = bookmark
        save()
    }

    func save() {
        try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
        if let data = try? PropertyListEncoder().encode(entries) { try? data.write(to: file, options: .atomic) }
    }
}
