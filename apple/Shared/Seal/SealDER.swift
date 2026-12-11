import CryptoKit
import Foundation
import Security

/// Just enough DER to take the seal's keys apart: PKCS#8 (PrivateKeyInfo) and SPKI (SubjectPublicKeyInfo), the forms
/// the seal worker hands to the key store (`desktop/src/seal.js` through `mobile/src/seal/entry.js`).
enum SealDER {
    struct Node { let tag: UInt8; let value: Data }

    static let rsaEncryption = Data([0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01])
    static let ecPublicKey = Data([0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01])

    /// The TLVs of `data`, in order (one level).
    static func children(_ data: Data) -> [Node]? {
        var out: [Node] = []
        var i = data.startIndex
        while i < data.endIndex {
            let tag = data[i]; i += 1
            guard i < data.endIndex else { return nil }
            var len = Int(data[i]); i += 1
            if len & 0x80 != 0 {
                let n = len & 0x7f
                guard n >= 1, n <= 4, data.endIndex - i >= n else { return nil }
                len = 0
                for _ in 0..<n { len = (len << 8) | Int(data[i]); i += 1 }
            }
            guard len >= 0, data.endIndex - i >= len else { return nil }
            out.append(Node(tag: tag, value: Data(data[i..<(i + len)])))
            i += len
        }
        return out
    }

    /// The one SEQUENCE `data` is, opened.
    static func sequence(_ data: Data) -> [Node]? {
        guard let top = children(data), top.count == 1, top[0].tag == 0x30 else { return nil }
        return children(top[0].value)
    }

    /// PrivateKeyInfo -> (algorithm OID TLV, privateKey OCTET STRING contents)
    static func pkcs8(_ der: Data) -> (alg: Data, key: Data)? {
        guard let s = sequence(der), s.count >= 3, s[0].tag == 0x02, s[1].tag == 0x30, s[2].tag == 0x04,
              let alg = children(s[1].value)?.first, alg.tag == 0x06 else { return nil }
        return (Data([0x06, UInt8(alg.value.count)]) + alg.value, s[2].value)
    }

    /// SubjectPublicKeyInfo -> (algorithm OID TLV, subjectPublicKey BIT STRING contents without the unused-bits byte)
    static func spki(_ der: Data) -> (alg: Data, key: Data)? {
        guard let s = sequence(der), s.count == 2, s[0].tag == 0x30, s[1].tag == 0x03, s[1].value.first == 0,
              let alg = children(s[0].value)?.first, alg.tag == 0x06 else { return nil }
        return (Data([0x06, UInt8(alg.value.count)]) + alg.value, Data(s[1].value.dropFirst()))
    }
}

/// A sealer's private key: RSA (Security framework, PKCS#1 v1.5) or EC P-256/384/521 (CryptoKit, DER ECDSA), the key
/// types SealKeys.kt accepts (Java's KeyFactory "RSA" then "EC"). Signatures are those of Java's
/// `SHA<n>withRSA` / `SHA<n>withECDSA`.
enum SealKey {
    case rsa(SecKey)
    case p256(P256.Signing.PrivateKey)
    case p384(P384.Signing.PrivateKey)
    case p521(P521.Signing.PrivateKey)

    var isEC: Bool { if case .rsa = self { return false } else { return true } }

    /// From PKCS#8; nil when it is neither an RSA nor an EC (P-256/384/521) key.
    init?(pkcs8 der: Data) {
        guard let (alg, inner) = SealDER.pkcs8(der) else { return nil }
        if alg == SealDER.rsaEncryption {
            // Security takes RSA private keys as PKCS#1 (RSAPrivateKey), the PKCS#8 wrapper's contents
            let attrs: [CFString: Any] = [kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeyClass: kSecAttrKeyClassPrivate]
            guard let k = SecKeyCreateWithData(inner as CFData, attrs as CFDictionary, nil) else { return nil }
            self = .rsa(k)
        } else if alg == SealDER.ecPublicKey {
            if let k = try? P256.Signing.PrivateKey(derRepresentation: der) { self = .p256(k) }
            else if let k = try? P384.Signing.PrivateKey(derRepresentation: der) { self = .p384(k) }
            else if let k = try? P521.Signing.PrivateKey(derRepresentation: der) { self = .p521(k) }
            else { return nil }
        } else {
            return nil
        }
    }

    /// `hash`: "sha256" | "sha384" | "sha512" (lower-cased by the caller); nil for any other.
    func sign(_ data: Data, hash: String) throws -> Data? {
        func ec<K>(_ k: K, _ s256: (K, SHA256.Digest) throws -> Data, _ s384: (K, SHA384.Digest) throws -> Data,
                   _ s512: (K, SHA512.Digest) throws -> Data) throws -> Data? {
            switch hash {
            case "sha256": return try s256(k, SHA256.hash(data: data))
            case "sha384": return try s384(k, SHA384.hash(data: data))
            case "sha512": return try s512(k, SHA512.hash(data: data))
            default: return nil
            }
        }
        switch self {
        case .rsa(let k):
            let alg: SecKeyAlgorithm
            switch hash {
            case "sha256": alg = .rsaSignatureMessagePKCS1v15SHA256
            case "sha384": alg = .rsaSignatureMessagePKCS1v15SHA384
            case "sha512": alg = .rsaSignatureMessagePKCS1v15SHA512
            default: return nil
            }
            var error: Unmanaged<CFError>?
            guard let sig = SecKeyCreateSignature(k, alg, data as CFData, &error) else {
                throw error!.takeRetainedValue() as Error
            }
            return sig as Data
        case .p256(let k):
            return try ec(k, { try $0.signature(for: $1).derRepresentation }, { try $0.signature(for: $1).derRepresentation }, { try $0.signature(for: $1).derRepresentation })
        case .p384(let k):
            return try ec(k, { try $0.signature(for: $1).derRepresentation }, { try $0.signature(for: $1).derRepresentation }, { try $0.signature(for: $1).derRepresentation })
        case .p521(let k):
            return try ec(k, { try $0.signature(for: $1).derRepresentation }, { try $0.signature(for: $1).derRepresentation }, { try $0.signature(for: $1).derRepresentation })
        }
    }

    /// Does the SHA-256 signature `sig` of `data` verify under the SPKI `spki` (read as this key's kind)?
    /// nil: `spki` is not a public key of this kind.
    func verifies(_ sig: Data, of data: Data, spki: Data) -> Bool? {
        switch self {
        case .rsa:
            guard let (alg, inner) = SealDER.spki(spki), alg == SealDER.rsaEncryption else { return nil }
            let attrs: [CFString: Any] = [kSecAttrKeyType: kSecAttrKeyTypeRSA, kSecAttrKeyClass: kSecAttrKeyClassPublic]
            guard let pub = SecKeyCreateWithData(inner as CFData, attrs as CFDictionary, nil) else { return nil }
            return SecKeyVerifySignature(pub, .rsaSignatureMessagePKCS1v15SHA256, data as CFData, sig as CFData, nil)
        case .p256:
            guard let pub = try? P256.Signing.PublicKey(derRepresentation: spki) else { return nil }
            return (try? P256.Signing.ECDSASignature(derRepresentation: sig)).map { pub.isValidSignature($0, for: SHA256.hash(data: data)) } ?? false
        case .p384:
            guard let pub = try? P384.Signing.PublicKey(derRepresentation: spki) else { return nil }
            return (try? P384.Signing.ECDSASignature(derRepresentation: sig)).map { pub.isValidSignature($0, for: SHA256.hash(data: data)) } ?? false
        case .p521:
            guard let pub = try? P521.Signing.PublicKey(derRepresentation: spki) else { return nil }
            return (try? P521.Signing.ECDSASignature(derRepresentation: sig)).map { pub.isValidSignature($0, for: SHA256.hash(data: data)) } ?? false
        }
    }
}
