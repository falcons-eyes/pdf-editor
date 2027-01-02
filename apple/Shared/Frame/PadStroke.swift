import SwiftUI

/// A stroke on the signature pad as the page will keep it, so what is under the finger is what is saved: the page
/// takes only a share of each new touch point (PAD_SMOOTH in the page: less jitter), drops steps under ¾ of a point
/// and ends the line where the finger lifted.
struct PadStroke {
    enum Kind: String { case mouse, touch, pen }
    struct Pt { var p: CGPoint; var t: TimeInterval }
    var kind: Kind
    var pts: [Pt] = []
    private var raw: Pt?

    init(kind: Kind, first: Pt) { self.kind = kind; pts = [first] }

    mutating func add(_ n: Pt) {
        let k: CGFloat = kind == .touch ? 0.42 : kind == .pen ? 0.6 : 1
        guard k < 1, let last = pts.last else { pts.append(n); return }
        raw = n
        let s = CGPoint(x: last.p.x + (n.p.x - last.p.x) * k, y: last.p.y + (n.p.y - last.p.y) * k)
        if hypot(s.x - last.p.x, s.y - last.p.y) >= 0.75 { pts.append(Pt(p: s, t: n.t)) }
    }
    mutating func end() { if let r = raw { pts.append(r); raw = nil } }
}
