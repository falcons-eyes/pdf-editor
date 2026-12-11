import CryptoKit
import Foundation
import Security

/// The sealer's private key, a port of Android's SealKeys.kt (mobile/android/.../plugins/SealKeys.kt). It is kept here,
/// never in the page:
///
///   <store>/seal/key.bin = "PDFEK1O\n" "SWKS2\n" u16 len | public key (SPKI) | IV (12) | AES-256-GCM(PKCS#8) (ciphertext + tag)
///
/// encrypted with a random AES-256 key kept in the Keychain (a generic password, this device only, never synced; the
/// data-protection keychain on the Mac). The seal worker (desktop/src/seal.js, bundled; mobile/src/seal) reaches it with
/// synchronous GET requests to app://sealworks/_sealworks/<op>, answered by the app's scheme handler:
///
///   store  ?path=seal/key.bin[.<x>.tmp]&k=<PKCS#8>&p=<SPKI>   new identity (create/import): checks the pair, encrypts, writes
///   sign   ?alg=sha256|sha384|sha512&d=<CMS signed attributes>&fp=<sha256(SPKI) hex>   -> base64 signature
///   export ?fp=…                                              -> base64 PKCS#8, once, within 2 minutes after
///                                                                the user picked where a .p12 backup goes ([grantExport])
///
/// Binary parameters are base64url. Errors: status 400/403/404/409/500, body "CODE: message".
final class SealKeys: @unchecked Sendable {
    static let service = "com.falconoon.sealworks.seal"
    static let account = "sealworks.seal.kek.v1"
    private static let magicOS = Data("PDFEK1O\n".utf8)
    private static let stored = Data("SWKS2\n".utf8)
    private static let ticket: Duration = .seconds(120)
    private static let pathRE = try! NSRegularExpression(pattern: "^seal/key\\.bin(\\.[A-Za-z0-9]{1,32}\\.tmp)?$")
    private static let oidMessageDigest = Data([0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04])

    struct KeyError: Error { let status: Int; let code: String; let message: String
        init(_ status: Int, _ code: String, _ message: String) { self.status = status; self.code = code; self.message = message }
    }

    /// The folder key.bin's path is relative to (`<store>`, so "seal/key.bin" is `<store>/seal/key.bin`).
    let root: URL
    private let lock = NSLock()
    private var exportUntil: ContinuousClock.Instant?
    #if os(macOS)
    private var dataProtection = true
    #endif

    init(root: URL) { self.root = root }

    /// The user just picked where a .p12 backup goes: one export may follow.
    func grantExport() {
        lock.withLock { exportUntil = ContinuousClock.now.advanced(by: Self.ticket) }
    }

    /// One request of the seal worker. Runs off the main thread.
    func handle(_ url: URL) -> (status: Int, body: Data, type: String) {
        let type = "text/plain; charset=utf-8"
        do {
            // the worker's URLSearchParams: a space is "+" (form encoding), which URLComponents leaves as is
            var c = URLComponents(url: url, resolvingAgainstBaseURL: false)
            let form = c?.percentEncodedQuery?.replacingOccurrences(of: "+", with: "%20")
            c?.percentEncodedQuery = form
            let q = c?.queryItems ?? []
            let param = { (k: String) in q.first(where: { $0.name == k })?.value }
            let op = url.path.hasPrefix("/_sealworks/") ? String(url.path.dropFirst("/_sealworks/".count)) : ""
            let body: String
            switch op {
            case "store":
                try store(path: param("path"), pkcs8: try b64(param, "k"), spki: try b64(param, "p"))
                body = "ok"
            case "sign":
                body = try sign(hash: param("alg") ?? "sha256", data: try b64(param, "d"), fp: param("fp")).base64EncodedString()
            case "export":
                body = try export(fp: param("fp"))
            default:
                throw KeyError(404, "EINVAL", "unknown operation")
            }
            return (200, Data(body.utf8), type)
        } catch let e as KeyError {
            return (e.status, Data("\(e.code): \(e.message)".utf8), type)
        } catch {
            return (500, Data("EIO: \(Swift.type(of: error)): \(error.localizedDescription)".utf8), type)
        }
    }

    private func b64(_ param: (String) -> String?, _ k: String) throws -> Data {
        guard let s = param(k) else { throw KeyError(400, "EINVAL", "\(k) missing") }
        // the URL-safe alphabet only (as Android's Base64.URL_SAFE); padding is optional
        if s.contains("+") || s.contains("/") { throw KeyError(400, "EINVAL", "\(k) is not base64url") }
        var t = s.replacingOccurrences(of: "=", with: "").replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        t += String(repeating: "=", count: (4 - t.count % 4) % 4)
        guard let d = Data(base64Encoded: t) else { throw KeyError(400, "EINVAL", "\(k) is not base64url") }
        return d
    }

    private var sealDir: URL { root.appendingPathComponent("seal", isDirectory: true) }

    // MARK: the Keychain key

    private func kek(create: Bool) throws -> SymmetricKey? {
        try lock.withLock {
            var q = baseQuery()
            q[kSecReturnData] = true
            q[kSecMatchLimit] = kSecMatchLimitOne
            var out: CFTypeRef?
            var st = SecItemCopyMatching(q as CFDictionary, &out)
            #if os(macOS)
            if st == errSecMissingEntitlement && dataProtection {
                // an ad-hoc signed build (debug builds, the GitHub DMG) has no application identifier, which the
                // data-protection keychain needs: it keeps the key in the login keychain instead. The store build is
                // signed with the team and uses the data-protection keychain.
                dataProtection = false
                q = baseQuery(); q[kSecReturnData] = true; q[kSecMatchLimit] = kSecMatchLimitOne
                st = SecItemCopyMatching(q as CFDictionary, &out)
            }
            #endif
            if st == errSecSuccess, let d = out as? Data, d.count == 32 { return SymmetricKey(data: d) }
            if st != errSecItemNotFound && st != errSecSuccess { throw KeyError(500, "EIO", "the Keychain did not answer (\(st))") }
            if !create { return nil }
            if st == errSecSuccess { SecItemDelete(baseQuery() as CFDictionary) } // a damaged item: nothing it encrypted can be read
            var bytes = Data(count: 32)
            let rs = bytes.withUnsafeMutableBytes { SecRandomCopyBytes(kSecRandomDefault, 32, $0.baseAddress!) }
            if rs != errSecSuccess { throw KeyError(500, "EIO", "no random bytes (\(rs))") }
            var add = baseQuery()
            add[kSecValueData] = bytes
            add[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            add[kSecAttrLabel] = "Sealworks sealer key protection"
            let as_ = SecItemAdd(add as CFDictionary, nil)
            if as_ != errSecSuccess { throw KeyError(500, "EIO", "the Keychain did not keep the key (\(as_))") }
            defer { bytes.resetBytes(in: 0..<bytes.count) }
            return SymmetricKey(data: bytes)
        }
    }

    private func baseQuery() -> [CFString: Any] {
        var q: [CFString: Any] = [
            kSecClass: kSecClassGenericPassword,
            kSecAttrService: Self.service,
            kSecAttrAccount: Self.account,
            kSecAttrSynchronizable: false,
        ]
        #if os(macOS)
        q[kSecUseDataProtectionKeychain] = dataProtection
        #endif
        return q
    }

    // MARK: operations

    private func privateKey(_ pkcs8: Data) throws -> SealKey {
        guard let k = SealKey(pkcs8: pkcs8) else { throw KeyError(400, "EINVAL", "unsupported key type (RSA or EC only)") }
        return k
    }

    private func signed(_ key: SealKey, _ hash: String, _ data: Data) throws -> Data {
        guard let sig = try key.sign(data, hash: hash.lowercased()) else { throw KeyError(400, "EINVAL", "unsupported hash \(hash)") }
        return sig
    }

    private func store(path: String?, pkcs8 inKey: Data, spki: Data) throws {
        var pkcs8 = inKey
        defer { pkcs8.resetBytes(in: 0..<pkcs8.count) }
        guard let path, Self.pathRE.firstMatch(in: path, range: NSRange(path.startIndex..., in: path)) != nil else {
            throw KeyError(400, "EINVAL", "bad key path")
        }
        let key = try privateKey(pkcs8)
        // the public key must belong to the private key
        let probe = Data("Sealworks key check".utf8)
        let sig = try signed(key, "sha256", probe)
        guard let ok = key.verifies(sig, of: probe, spki: spki) else { throw KeyError(400, "EINVAL", "bad public key") }
        if !ok { throw KeyError(400, "EINVAL", "the public key does not match the private key") }
        guard spki.count <= 0xffff else { throw KeyError(400, "EINVAL", "bad public key") }
        guard let kek = try kek(create: true) else { throw KeyError(500, "EIO", "no Keychain key") }
        let box = try AES.GCM.seal(pkcs8, using: kek, nonce: AES.GCM.Nonce())
        let iv = Data(box.nonce)
        if iv.count != 12 { throw KeyError(500, "EIO", "unexpected IV length") }
        let fm = FileManager.default
        var isDir: ObjCBool = false
        if !(fm.fileExists(atPath: sealDir.path, isDirectory: &isDir) && isDir.boolValue) {
            do { try fm.createDirectory(at: sealDir, withIntermediateDirectories: true) } catch { throw KeyError(500, "EIO", "no seal folder") }
        }
        var out = Self.magicOS + Self.stored
        out.append(contentsOf: [UInt8(spki.count >> 8), UInt8(spki.count & 0xff)])
        out += spki + iv + box.ciphertext + box.tag
        try out.write(to: sealDir.appendingPathComponent(String(path.dropFirst("seal/".count))), options: [.completeFileProtectionUntilFirstUserAuthentication])
    }

    /// key.bin -> (SPKI, PKCS#8); the caller zeroes the PKCS#8
    private func load(fp: String?) throws -> (spki: Data, pkcs8: Data) {
        let f = sealDir.appendingPathComponent("key.bin")
        var isDir: ObjCBool = false
        guard FileManager.default.fileExists(atPath: f.path, isDirectory: &isDir), !isDir.boolValue else {
            throw KeyError(404, "ENOENT", "there is no sealer key")
        }
        let b = try Data(contentsOf: f)
        let head = Self.magicOS + Self.stored
        guard b.count >= head.count + 2, b.prefix(head.count) == head else { throw KeyError(500, "EIO", "unknown key file format") }
        var i = b.startIndex + head.count
        let n = Int(b[i]) << 8 | Int(b[i + 1]); i += 2
        guard b.endIndex - i >= n + 12 + 16 else { throw KeyError(500, "EIO", "damaged key file") }
        let spki = Data(b[i..<(i + n)]); i += n
        let mine = Data(SHA256.hash(data: spki).map { String(format: "%02x", $0) }.joined().utf8)
        guard let fp, Self.constantTimeEqual(mine, Data(fp.lowercased().utf8)) else {
            throw KeyError(409, "EIO", "the sealer key changed")
        }
        let iv = Data(b[i..<(i + 12)]); i += 12
        let ct = Data(b[i..<(b.endIndex - 16)]), tag = Data(b[(b.endIndex - 16)...])
        guard let kek = try kek(create: false) else {
            throw KeyError(500, "EIO", "the Keychain key is gone (restore the identity from a .p12 backup)")
        }
        do {
            let box = try AES.GCM.SealedBox(nonce: AES.GCM.Nonce(data: iv), ciphertext: ct, tag: tag)
            return (spki, try AES.GCM.open(box, using: kek))
        } catch {
            throw KeyError(500, "EIO", "the Keychain key did not unlock the sealer key (\(Swift.type(of: error)))")
        }
    }

    private func sign(hash: String, data: Data, fp: String?) throws -> Data {
        // only CMS signed attributes (a DER SET with a messageDigest attribute): this signs seals, nothing else
        if data.count < 16 || data.count > 8192 || data.first != 0x31 || data.range(of: Self.oidMessageDigest) == nil {
            throw KeyError(400, "EINVAL", "only CMS signed attributes are signed")
        }
        var (_, pkcs8) = try load(fp: fp)
        defer { pkcs8.resetBytes(in: 0..<pkcs8.count) }
        return try signed(try privateKey(pkcs8), hash, data)
    }

    private func export(fp: String?) throws -> String {
        let ok = lock.withLock { () -> Bool in
            let t = exportUntil
            exportUntil = nil
            return t.map { $0 > ContinuousClock.now } ?? false
        }
        if !ok { throw KeyError(403, "EPERM", "a backup needs the user's save panel first") }
        var (_, pkcs8) = try load(fp: fp)
        defer { pkcs8.resetBytes(in: 0..<pkcs8.count) }
        return pkcs8.base64EncodedString()
    }

    private static func constantTimeEqual(_ a: Data, _ b: Data) -> Bool {
        guard a.count == b.count else { return false }
        return zip(a, b).reduce(UInt8(0)) { $0 | ($1.0 ^ $1.1) } == 0
    }
}
