import Foundation

/// `desktop.ocrPage(png, words)` (apple-desktop.js): a PNG of a page in, `{ engine, width, height, text, boxes }` out,
/// read with Apple's Vision on this device ([VisionReader]). The same shape as the desktop addon
/// (rust/crates/sw-ocr-bridge, `read_png`) and Android's SealworksOcrPlugin: `text` is the page's lines in reading
/// order (rows joined with "\n", lines in a row with " " or "\t"), `boxes` one per Unicode scalar of `text`, each the
/// char's four corners clockwise from the top-left in the PNG's pixels `[x0,y0,x1,y1,x2,y2,x3,y3]`, or null for the
/// separators between lines. Reads run one at a time, off the main thread. Rejections: "unavailable: …" (no Vision
/// with Korean here), "failed: …" (this page could not be read).
@MainActor final class OcrPlugin: BridgePlugin {
    static let maxPNG = 64 * 1024 * 1024
    private let queue = DispatchQueue(label: "com.falconoon.sealworks.ocr", qos: .userInitiated)

    func call(_ method: String, _ a: Args) async throws -> Any? {
        guard method == "readPage" else { throw BridgeError("EINVAL", "unknown method Ocr.\(method)") }
        guard let s = a.raw["png"] as? String, let png = Data(base64Encoded: s), !png.isEmpty else {
            throw BridgeError("EINVAL", "ocr: png must be bytes")
        }
        if png.count > Self.maxPNG { throw BridgeError("failed", "the page image is too large (more than 64 MB)") }
        let words = Array(a.strings("words").prefix(30).map { String($0.prefix(200)) })
        let result: Result<VisionReader.Page, VisionReader.Failure> = await withCheckedContinuation { c in
            queue.async { c.resume(returning: Result { try VisionReader.read(png: png, words: words) }.mapError { $0 as? VisionReader.Failure ?? .failed("\($0)") }) }
        }
        switch result {
        case .success(let p):
            return [
                "engine": "vision",
                "width": p.width,
                "height": p.height,
                "text": p.text,
                "boxes": p.boxes.map { b -> Any in if let b { return b.map { Double($0) } } else { return NSNull() } },
            ] as [String: Any]
        case .failure(.unavailable(let m)): throw BridgeError("unavailable", m)
        case .failure(.failed(let m)): throw BridgeError("failed", m)
        }
    }
}
