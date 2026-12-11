#if os(macOS)
import Foundation

/// The Mac's page paths, as the Electron store build maps them (desktop/src/paths.js with mapAppSupport):
/// "~" is the real home (so the paths the Library records point at the user's real files), "~/Library/Application
/// Support/…" is the container's Application Support, anything else is absolute. The sandbox decides what may be read;
/// the write guard (desktop/src/writeguard.js) narrows what the page may change.
@MainActor final class MacPlaces: Places {
    let home: URL
    let appSupport: URL
    let store: URL
    /// The seal's key folder and the app's own files: never the page's to read or change.
    private let privateDirs: [(url: URL, inside: String, holds: String)]
    private var guardRules: WriteGuard
    private var bookmarks: BookmarkFile<String>

    init(fileManager fm: FileManager = .default) {
        // inside the sandbox NSHomeDirectory() is the container; the page's "~" is the person's real home
        let real = getpwuid(getuid()).flatMap { String(validatingCString: $0.pointee.pw_dir) } ?? NSHomeDirectory()
        home = URL(fileURLWithPath: real, isDirectory: true)
        appSupport = fm.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        store = appSupport.appendingPathComponent("PDF Editor", isDirectory: true)
        let own = appSupport.appendingPathComponent("Sealworks", isDirectory: true)
        privateDirs = [
            (store.appendingPathComponent("seal", isDirectory: true), "the sealer key folder is private", "this folder holds the sealer key"),
            (own, "this file is private to the app", "this folder holds private app data"),
        ]
        guardRules = WriteGuard(roots: [store])
        bookmarks = BookmarkFile(file: own.appendingPathComponent("bookmarks.plist"))
        try? fm.createDirectory(at: store, withIntermediateDirectories: true)
    }

    // MARK: page path <-> URL

    func url(_ page: String) throws -> URL {
        guard !page.isEmpty, !page.contains("\0") else { throw BridgeError("EINVAL", "invalid path: \(page)") }
        let parts = { (s: Substring) in s.split(separator: "/", omittingEmptySubsequences: true).map(String.init) }
        if page == "~" || page.hasPrefix("~/") {
            let rest = page == "~" ? [] : parts(page.dropFirst(2))
            if rest.count >= 2, rest[0] == "Library", rest[1] == "Application Support" {
                return rest.dropFirst(2).reduce(appSupport) { $0.appendingPathComponent($1) }.standardizedFileURL
            }
            return rest.reduce(home) { $0.appendingPathComponent($1) }.standardizedFileURL
        }
        if page.hasPrefix("/") { return URL(fileURLWithPath: page).standardizedFileURL }
        return parts(Substring(page)).reduce(home) { $0.appendingPathComponent($1) }.standardizedFileURL
    }

    func page(for url: URL) -> String? {
        let p = url.standardizedFileURL.path
        let within = { (base: URL) -> String? in
            let b = base.standardizedFileURL.path
            if p == b { return "" }
            return p.hasPrefix(b + "/") ? String(p.dropFirst(b.count + 1)) : nil
        }
        if let rel = within(appSupport) { return "~/Library/Application Support" + (rel.isEmpty ? "" : "/" + rel) }
        if let rel = within(home) { return rel.isEmpty ? "~" : "~/" + rel }
        return p
    }

    // MARK: checks

    private func checkPrivate(_ u: URL, tree: Bool, label: String) throws {
        let c = WriteGuard.canon(u)
        for priv in privateDirs {
            let k = WriteGuard.canon(priv.url)
            if c == k || c.hasPrefix(k + "/") { throw BridgeError("EPERM", "\(priv.inside): \(label)") }
            if tree, k.hasPrefix(c.hasSuffix("/") ? c : c + "/") { throw BridgeError("EPERM", "\(priv.holds): \(label)") }
        }
    }

    func readable(_ page: String) throws -> URL {
        let u = try url(page)
        // the seal folder may be listed (the page shows whether a key exists), never read
        if u.standardizedFileURL != privateDirs[0].url.standardizedFileURL { try checkPrivate(u, tree: false, label: page) }
        return u
    }

    func writable(_ page: String, _ op: WriteOp, tree: Bool) throws -> (url: URL, exclusive: Bool) {
        let u = try url(page)
        try checkPrivate(u, tree: tree, label: page)
        return (u, try guardRules.check(u, op, label: page))
    }

    // MARK: access

    /// The bookmark that covers url: its own, or its nearest granted folder's.
    private func bookmarkKey(for url: URL) -> String? {
        var probe = url.standardizedFileURL
        while true {
            if bookmarks.entries[probe.path] != nil { return probe.path }
            let up = probe.deletingLastPathComponent()
            if up.path == probe.path { return nil }
            probe = up
        }
    }

    func withAccess<T>(_ url: URL, _ body: () throws -> T) throws -> T {
        guard let key = bookmarkKey(for: url), let data = bookmarks.entries[key] else { return try body() }
        var stale = false
        guard let scoped = try? URL(resolvingBookmarkData: data, options: [.withSecurityScope], relativeTo: nil, bookmarkDataIsStale: &stale) else {
            bookmarks.set(key, nil)
            return try body()
        }
        let started = scoped.startAccessingSecurityScopedResource()
        defer { if started { scoped.stopAccessingSecurityScopedResource() } }
        if stale, let fresh = try? scoped.bookmarkData(options: [.withSecurityScope], includingResourceValuesForKeys: nil, relativeTo: nil) {
            bookmarks.set(key, fresh)
        }
        return try body()
    }

    private func remember(_ url: URL) {
        // an app-scoped bookmark, so access survives the next launch (panels and Finder grants only last this one)
        if let data = try? url.bookmarkData(options: [.withSecurityScope], includingResourceValuesForKeys: nil, relativeTo: nil) {
            bookmarks.set(url.standardizedFileURL.path, data)
        }
    }

    func adoptFile(_ url: URL, siblings: Bool) throws -> String {
        remember(url)
        guardRules.grantFile(url, siblings: siblings)
        return page(for: url) ?? url.path
    }

    func adoptFolder(_ url: URL) throws -> String {
        remember(url)
        guardRules.grantFolder(url)
        return page(for: url) ?? url.path
    }

    func grantWritten(_ url: URL) {
        guardRules.grantFile(url)
        remember(url)
    }

    /// Opened from Finder, the Dock or a drop: readable for this launch, and a new .pdf may be saved next to it.
    func adoptOpened(_ url: URL) -> String {
        remember(url)
        guardRules.grantFile(url, siblings: true)
        return page(for: url) ?? url.path
    }
}
#endif
