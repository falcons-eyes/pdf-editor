import CoreGraphics
import Foundation
import ImageIO
import Vision

/// One page read with Vision (`VNRecognizeTextRequest`, accurate, Korean then English), laid out as the desktop addon
/// does it (rust/crates/sw-ocr: `vision.rs` for the boxes, `page_text.rs` for the text):
///
/// - each line's chars get boxes from `boundingBox(for:)`: per char when Vision measures chars apart, else the word's box
///   split by advance width (`split.rs`); a space spans the gap between its neighbours;
/// - lines whose vertical centres are within half a line height share a row; rows run top to bottom, lines in a row
///   left to right; within a row a gap wider than two line heights is "\t", otherwise " "; rows are joined with "\n";
///   these separators have no box;
/// - text is NFC (Hangul as composed syllables); a char made of several source chars gets their union box.
///
/// Vision's coordinates are normalised with the origin bottom-left; boxes are in the PNG's pixels, origin top-left.
enum VisionReader {
    enum Failure: Error { case unavailable(String), failed(String) }

    struct Page {
        let width: Int, height: Int
        let text: String
        /// one per Unicode scalar of `text`
        let boxes: [[Float]?]
    }

    typealias Point = SIMD2<Float>
    /// top-left, top-right, bottom-right, bottom-left
    typealias Quad = [Point]

    private struct Line { let text: String; let quad: Quad; let chars: [Quad] } // chars: one per Character of text

    /// Images are scaled down so their long side is at most this before they go to Vision; boxes stay in the PNG's pixels.
    static let maxSide = 4096
    static let languages = ["ko-KR", "en-US"]

    private static let korean: Result<Void, Failure> = {
        let r = VNRecognizeTextRequest()
        r.recognitionLevel = .accurate
        guard let langs = try? r.supportedRecognitionLanguages() else { return .failure(.unavailable("Vision has no text recognition here")) }
        return langs.contains("ko-KR") ? .success(()) : .failure(.unavailable("Vision has no Korean on this system"))
    }()

    static func read(png: Data, words: [String]) throws -> Page {
        guard let src = CGImageSourceCreateWithData(png as CFData, nil), let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
            throw Failure.failed("not an image")
        }
        let (w, h) = (img.width, img.height)
        if w == 0 || h == 0 { return Page(width: w, height: h, text: "", boxes: []) }
        try korean.get()
        let input = try fit(img)
        let lines = try autoreleasepool { try recognise(input, width: Float(w), height: Float(h), words: words) }
        return layout(lines, width: w, height: h)
    }

    private static func fit(_ img: CGImage) throws -> CGImage {
        let (w, h) = (img.width, img.height)
        guard max(w, h) > maxSide else { return img }
        let k = Double(maxSide) / Double(max(w, h))
        let (sw, sh) = (max(1, Int((Double(w) * k).rounded())), max(1, Int((Double(h) * k).rounded())))
        guard let ctx = CGContext(data: nil, width: sw, height: sh, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { throw Failure.failed("out of memory") }
        ctx.interpolationQuality = .medium
        ctx.draw(img, in: CGRect(x: 0, y: 0, width: sw, height: sh))
        guard let out = ctx.makeImage() else { throw Failure.failed("out of memory") }
        return out
    }

    private static func recognise(_ img: CGImage, width w: Float, height h: Float, words: [String]) throws -> [Line] {
        let req = VNRecognizeTextRequest()
        req.recognitionLevel = .accurate
        req.recognitionLanguages = languages
        req.usesLanguageCorrection = true
        if !words.isEmpty { req.customWords = words }
        let handler = VNImageRequestHandler(cgImage: img, options: [:])
        do { try handler.perform([req]) } catch {
            // one image Vision could not take: this page is unread, the reader stays on for the next one
            throw Failure.failed("Vision: \(error.localizedDescription)")
        }
        let px = { (p: CGPoint) -> Point in Point(Float(p.x) * w, (1 - Float(p.y)) * h) }
        let quadOf = { (o: VNRectangleObservation) -> Quad in [px(o.topLeft), px(o.topRight), px(o.bottomRight), px(o.bottomLeft)] }
        var lines: [Line] = []
        for obs in req.results ?? [] {
            guard let top = obs.topCandidates(1).first else { continue }
            let text = top.string
            if text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { continue }
            let quad = quadOf(obs)
            lines.append(Line(text: text, quad: quad, chars: charBoxes(top, text, quad, quadOf)))
        }
        return lines
    }

    /// A box per Character of `text`: words measured with `boundingBox(for:)`, then their chars (when Vision tells
    /// them apart) or the word split by advance width; spaces fill the gap between their neighbours. The line's box
    /// split by advance width when a word can't be measured.
    private static func charBoxes(_ t: VNRecognizedText, _ text: String, _ line: Quad, _ quadOf: (VNRectangleObservation) -> Quad) -> [Quad] {
        let idx = Array(text.indices)
        let chars = Array(text)
        var out = [Quad?](repeating: nil, count: chars.count)
        var i = 0
        while i < chars.count {
            if chars[i].isWhitespace { i += 1; continue }
            let start = i
            while i < chars.count && !chars[i].isWhitespace { i += 1 }
            let end = i < idx.count ? idx[i] : text.endIndex
            guard let o = try? t.boundingBox(for: idx[start]..<end) else { return split(line, chars) }
            let word = quadOf(o)
            let each = i - start > 1 ? measured(t, text, idx, start..<i, word, quadOf) : nil
            for (k, q) in (each ?? split(word, Array(chars[start..<i]))).enumerated() { out[start + k] = q }
        }
        for k in 0..<chars.count where out[k] == nil {
            let prev = (0..<k).reversed().lazy.compactMap { out[$0] }.first
            let next = (k + 1..<chars.count).lazy.compactMap { out[$0] }.first
            switch (prev, next) {
            case let (p?, n?): out[k] = [p[1], n[0], n[3], p[2]]
            case let (p?, nil): out[k] = [p[1], p[1], p[2], p[2]]
            case let (nil, n?): out[k] = [n[0], n[0], n[3], n[3]]
            default: out[k] = line
            }
        }
        return out.map { $0! }
    }

    /// The chars of one word measured one by one, when Vision gives each its own box (narrower than the word, left to
    /// right along it); nil when it answers with the word's box or nothing.
    private static func measured(_ t: VNRecognizedText, _ text: String, _ idx: [String.Index], _ r: Range<Int>, _ word: Quad,
                                 _ quadOf: (VNRectangleObservation) -> Quad) -> [Quad]? {
        let ww = dist(word[0], word[1])
        guard ww > 0 else { return nil }
        let dir = (word[1] - word[0]) / ww
        var out: [Quad] = []
        var last = -Float.infinity
        for k in r {
            let end = k + 1 < idx.count ? idx[k + 1] : text.endIndex
            guard let o = try? t.boundingBox(for: idx[k]..<end) else { return nil }
            let q = quadOf(o)
            if dist(q[0], q[1]) > 0.9 * ww { return nil }
            let along = ((q[0] + q[1]) / 2 - word[0]) * dir
            let pos = along.x + along.y
            if pos < last { return nil }
            last = pos
            out.append(q)
        }
        return out
    }

    private static func dist(_ a: Point, _ b: Point) -> Float { ((a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y)).squareRoot() }

    /// Rough advance of a char in ems (rust/crates/sw-ocr/src/split.rs): digits are tabular, Hangul and CJK one em.
    private static func units(_ ch: Character) -> Float {
        guard let s = ch.unicodeScalars.first else { return 1 }
        switch s {
        case "0"..."9": return 0.6
        case " ", "i", "l", "I", "j", ".", ",", ":", ";", "!", "|", "'": return 0.3
        case "-", "(", ")", "[", "]", "f", "t", "r": return 0.4
        case "m", "w", "M", "W", "@": return 0.9
        case "A"..."Z": return 0.7
        case "a"..."z": return 0.55
        default: return s.isASCII ? 0.6 : 1.0
        }
    }

    /// One box per char of `chars`, slicing `q` along its top and bottom edges by advance width.
    private static func split(_ q: Quad, _ chars: [Character]) -> [Quad] {
        let u = chars.map(units)
        let total = max(u.reduce(0, +), 1e-6)
        let lerp = { (a: Point, b: Point, t: Float) in a + (b - a) * t }
        var acc: Float = 0
        return u.map { w in
            let t0 = acc / total, t1 = min(1, (acc + w) / total)
            acc += w
            return [lerp(q[0], q[1], t0), lerp(q[0], q[1], t1), lerp(q[3], q[2], t1), lerp(q[3], q[2], t0)]
        }
    }

    private static func minX(_ q: Quad) -> Float { q.map(\.x).min()! }
    private static func maxX(_ q: Quad) -> Float { q.map(\.x).max()! }
    private static func centreHeight(_ q: Quad) -> (Float, Float) {
        let (y0, y1) = (q.map(\.y).min()!, q.map(\.y).max()!)
        return ((y0 + y1) / 2, y1 - y0)
    }

    /// Lines → the page's text and a box per Unicode scalar (page_text.rs `to_page_text`, at scale 1: pixels).
    private static func layout(_ lines: [Line], width: Int, height: Int) -> Page {
        let order = lines.sorted { $0.quad.map(\.y).min()! < $1.quad.map(\.y).min()! }
        var rows: [[Line]] = []
        for l in order {
            let (c, h) = centreHeight(l.quad)
            if let row = rows.last, case let (rc, rh) = centreHeight(row[0].quad), abs(c - rc) < 0.5 * min(h, rh) {
                rows[rows.count - 1].append(l)
            } else {
                rows.append([l])
            }
        }
        var text = String.UnicodeScalarView()
        var boxes: [[Float]?] = []
        func push(_ s: Unicode.Scalar, _ q: Quad?) {
            text.append(s)
            boxes.append(q.map { q in q.flatMap { [($0.x * 100).rounded() / 100, ($0.y * 100).rounded() / 100] } })
        }
        for (ri, unsorted) in rows.enumerated() {
            if ri > 0 { push("\n", nil) }
            let row = unsorted.sorted { minX($0.quad) < minX($1.quad) }
            for (li, l) in row.enumerated() {
                if li > 0 {
                    let prev = row[li - 1].quad
                    let gap = minX(l.quad) - maxX(prev)
                    let h = min(centreHeight(prev).1, centreHeight(l.quad).1)
                    push(gap > 2 * h ? "\t" : " ", nil)
                }
                for (ch, q) in zip(l.text, l.chars) {
                    for s in String(ch).precomposedStringWithCanonicalMapping.unicodeScalars { push(s, q) }
                }
            }
        }
        return Page(width: width, height: height, text: String(text), boxes: boxes)
    }
}
