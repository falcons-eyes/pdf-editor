import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// One scanned page as the page takes it (`desktop.scanPages()`, docs/superpowers/specs/2026-12-16-scan-camera-design.md):
/// a JPEG (quality 0.9, long side at most 2400 px, upright, sRGB) and its size in pixels. Every Apple path ends here:
/// VisionKit's pages (iPhone/iPad), Continuity Camera's photos and scanned PDFs (Mac), and the debug test hook.
struct ScanPage: Sendable {
    static let maxSide = 2400
    static let quality = 0.9

    let jpeg: Data
    let width: Int
    let height: Int

    /// What the bridge hands the page: `{ jpeg: base64, w, h }`.
    var bridged: [String: Any] { ["jpeg": jpeg.base64EncodedString(), "w": width, "h": height] }
}

enum ScanEncoder {
    struct Failure: Error, CustomStringConvertible { let description: String }

    /// An image already drawn upright (VisionKit's page, a rendered PDF page): scaled down to 2400 px on its long side
    /// if it is larger, then JPEG.
    static func page(_ image: CGImage) throws -> ScanPage {
        let (w, h) = fit(image.width, image.height)
        let flat = try draw(image, width: w, height: h)
        return try encode(flat)
    }

    /// Image file bytes (a JPEG or HEIC from a phone, a PNG, a TIFF from the pasteboard): EXIF orientation applied,
    /// scaled down to 2400 px, JPEG. ImageIO does the turning and the scaling in one pass.
    static func page(data: Data) throws -> ScanPage {
        guard let src = CGImageSourceCreateWithData(data as CFData, nil), CGImageSourceGetCount(src) > 0 else {
            throw Failure(description: "not an image")
        }
        let props = CGImageSourceCopyPropertiesAtIndex(src, 0, nil) as? [CFString: Any] ?? [:]
        let pw = (props[kCGImagePropertyPixelWidth] as? NSNumber)?.intValue ?? 0
        let ph = (props[kCGImagePropertyPixelHeight] as? NSNumber)?.intValue ?? 0
        guard pw > 0, ph > 0 else { throw Failure(description: "an image without a size") }
        let opts: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true, // EXIF orientation: the page comes out upright
            kCGImageSourceThumbnailMaxPixelSize: min(max(pw, ph), ScanPage.maxSide), // never made larger
            kCGImageSourceShouldCacheImmediately: true,
        ]
        guard let upright = CGImageSourceCreateThumbnailAtIndex(src, 0, opts as CFDictionary) else {
            throw Failure(description: "the image could not be read")
        }
        return try page(upright)
    }

    /// Every page of a PDF (Continuity Camera's "Scan Documents" on the Mac), each drawn on white at 2400 px on its
    /// long side: the scanner's PDF pages are one photo each, so this is the photo at about its own resolution.
    static func pages(pdf: Data) throws -> [ScanPage] {
        guard let provider = CGDataProvider(data: pdf as CFData), let doc = CGPDFDocument(provider), doc.numberOfPages > 0 else {
            throw Failure(description: "not a PDF")
        }
        var out: [ScanPage] = []
        for i in 1...doc.numberOfPages {
            guard let p = doc.page(at: i) else { continue }
            let box = p.getBoxRect(.cropBox)
            let turned = p.rotationAngle % 180 != 0
            let bw = turned ? box.height : box.width, bh = turned ? box.width : box.height
            guard bw > 0, bh > 0 else { continue }
            let scale = CGFloat(ScanPage.maxSide) / max(bw, bh)
            let w = max(1, Int((bw * scale).rounded())), h = max(1, Int((bh * scale).rounded()))
            let ctx = try context(width: w, height: h)
            ctx.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
            ctx.fill(CGRect(x: 0, y: 0, width: w, height: h))
            ctx.interpolationQuality = .high
            // not getDrawingTransform: it never scales a page up, and a scanner's page is often smaller in points
            // than its photo in pixels. The page's /Rotate turns it clockwise as shown.
            ctx.translateBy(x: CGFloat(w) / 2, y: CGFloat(h) / 2)
            ctx.rotate(by: -CGFloat(p.rotationAngle) * .pi / 180)
            ctx.scaleBy(x: scale, y: scale)
            ctx.translateBy(x: -box.midX, y: -box.midY)
            ctx.clip(to: box)
            ctx.drawPDFPage(p)
            guard let img = ctx.makeImage() else { throw Failure(description: "page \(i) could not be drawn") }
            out.append(try encode(img))
        }
        return out
    }

    // MARK: -

    /// The size for a long side of at most 2400 px, never larger than the image itself.
    static func fit(_ w: Int, _ h: Int) -> (Int, Int) {
        let long = max(w, h)
        guard long > ScanPage.maxSide else { return (w, h) }
        let s = Double(ScanPage.maxSide) / Double(long)
        return (max(1, Int((Double(w) * s).rounded())), max(1, Int((Double(h) * s).rounded())))
    }

    private static func context(width: Int, height: Int) throws -> CGContext {
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let ctx = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                                  bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else {
            throw Failure(description: "no memory for a \(width)×\(height) page")
        }
        return ctx
    }

    /// The image on white (a JPEG has no transparency) in sRGB at the given size.
    private static func draw(_ image: CGImage, width: Int, height: Int) throws -> CGImage {
        let ctx = try context(width: width, height: height)
        ctx.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1))
        ctx.fill(CGRect(x: 0, y: 0, width: width, height: height))
        ctx.interpolationQuality = .high
        ctx.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        guard let out = ctx.makeImage() else { throw Failure(description: "the page could not be drawn") }
        return out
    }

    private static func encode(_ image: CGImage) throws -> ScanPage {
        let data = NSMutableData()
        guard let dest = CGImageDestinationCreateWithData(data as CFMutableData, UTType.jpeg.identifier as CFString, 1, nil) else {
            throw Failure(description: "no JPEG encoder")
        }
        CGImageDestinationAddImage(dest, image, [kCGImageDestinationLossyCompressionQuality: ScanPage.quality] as CFDictionary)
        guard CGImageDestinationFinalize(dest) else { throw Failure(description: "the page could not be saved as JPEG") }
        return ScanPage(jpeg: data as Data, width: image.width, height: image.height)
    }
}
