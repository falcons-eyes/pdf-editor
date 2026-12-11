import Foundation

/// The sealer identity's plain files for the seal worker (desktop/src/seal.js bundled; mobile/src/seal/entry.js), a port
/// of Android's SealworksSealPlugin.kt: `<store>/seal/{identity.json, cert.pem, chain.pem}`, the same layout as
/// `<store>/seal/` on desktop. The page's own fs never reaches this folder (MacPlaces / IOSPlaces refuse it), and it is
/// kept out of device backups.
///
/// The private key file (key.bin) is written and read only by [SealKeys] (the Keychain); here it can be renamed into
/// place (seal.js writes through a temporary file) and removed, never written. Paths are "seal" or "seal/<file name>";
/// nothing else is reachable.
///
/// `saveBackup` is `Files.saveBackup` (the system's save panel for a .p12) plus the key store's one-time export ticket,
/// as Android's Files plugin grants it when the user picked where a sealer backup goes.
@MainActor final class SealPlugin: BridgePlugin {
    let root: URL
    let keys: SealKeys
    private weak var files: FilesPlugin?
    private let fm = FileManager.default
    private static let pathRE = try! NSRegularExpression(pattern: "^seal(?:/([A-Za-z0-9._-]{1,64}))?$")

    init(store: URL, files: FilesPlugin) {
        root = store
        keys = SealKeys(root: store)
        self.files = files
    }

    /// The seal worker's synchronous requests (`/_sealworks/<op>`), answered off the main thread.
    func keyRoute(_ url: URL) async -> (status: Int, body: Data, type: String) {
        let keys = self.keys
        return await Task.detached(priority: .userInitiated) { keys.handle(url) }.value
    }

    func call(_ method: String, _ a: Args) async throws -> Any? {
        switch method {
        case "readFile":
            let p = a.optString("path")
            let f = try file(p)
            guard isFile(f) else { throw BridgeError("ENOENT", "no such file: \(p ?? "")") }
            return ["data": try wrap { try Data(contentsOf: f) }.base64EncodedString()]

        case "writeFile":
            let f = try file(a.optString("path"))
            if isKey(f) { throw BridgeError("EPERM", "the key file is written by the Keychain code only") }
            guard isDir(f.deletingLastPathComponent()) else { throw BridgeError("ENOENT", "no seal folder") }
            guard let data = Data(base64Encoded: a.optString("data") ?? "", options: .ignoreUnknownCharacters) else {
                throw BridgeError("EINVAL", "data must be base64")
            }
            try wrap { try data.write(to: f) }
            return nil

        case "rename":
            let from = a.optString("from"), to = a.optString("to")
            let x = try file(from), y = try file(to)
            if isKey(x) != isKey(y) { throw BridgeError("EPERM", "key files stay key files") }
            guard isFile(x) else { throw BridgeError("ENOENT", "no such file: \(from ?? "")") }
            // rename(2) replaces the target in one step, as File.renameTo does
            if Darwin.rename(x.path, y.path) != 0 {
                let err = errno
                throw BridgeError("EIO", "rename failed: \(String(cString: strerror(err)))")
            }
            return nil

        case "rm":
            let p = a.optString("path")
            let f = try file(p)
            guard fm.fileExists(atPath: f.path) else { throw BridgeError("ENOENT", "no such file: \(p ?? "")") }
            if isDir(f) { throw BridgeError("EPERM", "the seal folder itself can't be removed") }
            try wrap { try fm.removeItem(at: f) }
            return nil

        case "mkdir":
            let f = try file(a.optString("path"))
            if !isDir(f) {
                do { try fm.createDirectory(at: f, withIntermediateDirectories: true) } catch { throw BridgeError("EIO", "can't make the seal folder") }
            }
            excludeFromBackup()
            return nil

        case "saveBackup":
            guard let files else { throw BridgeError("EIO", "no Files plugin") }
            let r = try await files.call("saveBackup", a)
            // the user picked where the .p12 goes: the key store may export the key once
            if let d = r as? [String: Any], d["path"] is String { keys.grantExport() }
            return r

        default:
            throw BridgeError("EINVAL", "unknown method Seal.\(method)")
        }
    }

    private func file(_ p: String?) throws -> URL {
        let s = p ?? ""
        guard let m = Self.pathRE.firstMatch(in: s, range: NSRange(s.startIndex..., in: s)) else {
            throw BridgeError("EINVAL", "bad seal path: \(s)")
        }
        let r = m.range(at: 1)
        let name = r.location == NSNotFound ? "" : (s as NSString).substring(with: r)
        if name == "." || name == ".." { throw BridgeError("EINVAL", "bad seal path: \(s)") }
        let dir = root.appendingPathComponent("seal", isDirectory: true)
        return name.isEmpty ? dir : dir.appendingPathComponent(name, isDirectory: false)
    }

    private func isKey(_ f: URL) -> Bool { f.lastPathComponent.hasPrefix("key.") }
    private func isDir(_ f: URL) -> Bool { var d: ObjCBool = false; return fm.fileExists(atPath: f.path, isDirectory: &d) && d.boolValue }
    private func isFile(_ f: URL) -> Bool { var d: ObjCBool = false; return fm.fileExists(atPath: f.path, isDirectory: &d) && !d.boolValue }

    /// The sealer identity stays on this device, like Android's noBackupFilesDir (the key could not be read elsewhere anyway).
    private func excludeFromBackup() {
        var dir = root.appendingPathComponent("seal", isDirectory: true)
        var v = URLResourceValues()
        v.isExcludedFromBackup = true
        try? dir.setResourceValues(v)
    }

    private func wrap<T>(_ body: () throws -> T) throws -> T {
        do { return try body() } catch let e as BridgeError { throw e } catch { throw BridgeError("EIO", "\(type(of: error)): \(error.localizedDescription)") }
    }
}
