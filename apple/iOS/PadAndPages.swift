import UIKit
import SwiftUI
import UniformTypeIdentifiers

// The two page dialogs that are more than a form: drawing a signature and 쪽 정리 (arranging pages).
// Both stay driven by the page: the pad hands its points to the page's canvas, the grid's buttons and drops go to the
// page's own cards. Native only draws and takes the input.

extension Shell {
    /// Points of a native stroke, in the page canvas's CSS pixels, each with its time in ms. `up` answers with the
    /// page's redrawn pad; `drop` takes the stroke under way back (a palm that came before the Pencil).
    func padPoints(_ ref: String?, _ phase: String, _ pts: [PadStroke.Pt], _ kind: PadStroke.Kind, done: ((String?) -> Void)? = nil) {
        guard let ref else { return }
        webView?.callAsyncJavaScript("return window.__shellPad?.(r, p, 0, 0, k, q) ?? null",
                                     arguments: ["r": ref, "p": phase, "k": kind.rawValue, "q": phase == "drop" ? NSNull() : pts.map { [$0.p.x, $0.p.y, $0.t] } as Any],
                                     in: nil, in: .page) { r in
            if case .success(let v) = r { done?(v as? String) } else { done?(nil) }
        }
    }

    /// A card dropped on another one: the page moves the page as its own drag and drop would.
    func dropPage(_ from: String, on to: String, before: Bool) {
        webView?.callAsyncJavaScript("return window.__shellPageDrop?.(a, b, c) ?? false", arguments: ["a": from, "b": to, "c": before],
                                     in: nil, in: .page) { r in
            if case .success(let v) = r { self.log("pages: drop \(from) on \(to) before=\(before) → \(v)") }
        }
    }
}

// MARK: - Signature pad

/// The page's signature pad, drawn and taken natively. The stroke being drawn is painted here with the page's own
/// line (quadratic segments, thinner when fast) so nothing lags behind the pointer; once it ends, the page's canvas,
/// which got every point, is what shows. Undo, clear, ink and weight are the page's buttons.
struct SignaturePad: View {
    let shell: Shell
    let node: PanelNode

    private typealias Pt = PadStroke.Pt
    @State private var live: PadStroke?
    @State private var ending: [[Pt]] = [] // ended, until the page's picture with them comes back
    @State private var picture: String?
    @State private var size: CGSize = .zero

    private var pageW: CGFloat { max(1, node.num ?? 440) }
    private var pageH: CGFloat { max(1, node.max ?? 180) }
    private var ink: Color { node.color.flatMap(NodeView.cssColor) ?? Color(red: 0.11, green: 0.25, blue: 0.72) }

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 10).fill(Color.white)
            // the baseline a signature sits on, as on the page
            Rectangle().fill(Color.black.opacity(0.12)).frame(height: 1)
                .padding(.horizontal, 24).frame(maxHeight: .infinity, alignment: .bottom).padding(.bottom, pageScale * pageH * 0.28)
            if let hint = node.hint, live == nil, ending.isEmpty, picture == nil {
                Text(hint).font(.callout).foregroundStyle(Color.black.opacity(0.6))
            }
            Thumb(src: picture ?? node.src).allowsHitTesting(false)
            Canvas { g, _ in
                let k = pageScale
                for s in ending + [live?.pts ?? []] { Self.stroke(s, in: &g, scale: k, color: ink, base: node.step ?? 2.6) }
            }
            .allowsHitTesting(false)
        }
        .aspectRatio(pageW / pageH, contentMode: .fit)
        .clipShape(.rect(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.separator))
        .onGeometryChange(for: CGSize.self) { $0.size } action: { size = $0 }
        .contentShape(.rect)
        // a finger or the Pencil, every point of it (PadTouch), and never a scroll of the sheet under it
        .overlay(PadTouch { phase, kind, at in
            let pts = at.map { Pt(p: CGPoint(x: $0.p.x / pageScale, y: $0.p.y / pageScale), t: $0.t) }
            switch phase {
            case .down:
                guard let p = pts.first else { return }
                live = PadStroke(kind: kind, first: p)
                shell.padPoints(node.ref, "down", [p], kind)
            case .move:
                guard live != nil else { return }
                for p in pts { live?.add(p) }
                shell.padPoints(node.ref, "move", pts, kind)
            case .up:
                guard var s = live else { return }
                s.end()
                shell.log("pad: \(kind) stroke of \(s.pts.count) points")
                ending.append(s.pts); live = nil
                shell.padPoints(node.ref, "up", pts, kind) { src in
                    if let src { picture = src }
                    ending.removeAll()
                }
            case .drop:
                live = nil
                shell.padPoints(node.ref, "drop", [], kind)
            }
        })
        .onChange(of: node.src) { picture = nil } // undo, clear, a new ink: the page redrew its pad
        .accessibilityElement()
        .accessibilityLabel(node.hint ?? shell.w("서명 칸", "Signature pad"))
        .accessibilityValue(picture != nil || node.src != nil && node.hint == nil ? shell.w("그린 것 있음", "Signed") : shell.w("비어 있음", "Empty"))
        .accessibilityAddTraits(.allowsDirectInteraction)
    }

    private var pageScale: CGFloat { size.width > 0 ? size.width / pageW : 1 }

    /// The page's `strokePath`: each segment a quadratic curve between midpoints, its width by the pointer's speed.
    private static func stroke(_ pts: [Pt], in g: inout GraphicsContext, scale k: CGFloat, color: Color, base: Double) {
        guard let p0 = pts.first else { return }
        if pts.count == 1 {
            let r = base * k * 0.6
            g.fill(Path(ellipseIn: CGRect(x: p0.p.x * k - r, y: p0.p.y * k - r, width: r * 2, height: r * 2)), with: .color(color))
            return
        }
        for i in 1..<pts.count {
            let a = pts[i - 1], b = pts[i]
            let v = hypot(b.p.x - a.p.x, b.p.y - a.p.y) / max(1, b.t - a.t)
            let w = base * min(1.35, max(0.55, 1.35 - v * 0.35))
            let m0 = i > 1 ? CGPoint(x: (pts[i - 2].p.x + a.p.x) / 2, y: (pts[i - 2].p.y + a.p.y) / 2) : a.p
            let m1 = CGPoint(x: (a.p.x + b.p.x) / 2, y: (a.p.y + b.p.y) / 2)
            var path = Path()
            path.move(to: CGPoint(x: m0.x * k, y: m0.y * k))
            path.addQuadCurve(to: CGPoint(x: m1.x * k, y: m1.y * k), control: CGPoint(x: a.p.x * k, y: a.p.y * k))
            g.stroke(path, with: .color(color), style: StrokeStyle(lineWidth: w * k, lineCap: .round, lineJoin: .round))
        }
    }
}

// MARK: - 쪽 정리

/// The page's page cards as a native grid: click a page to go to it, drag one onto another to move it (left half:
/// before, right half: after), and the page's move, rotate and delete buttons under each, also in a context menu.
struct PageGrid: View {
    let shell: Shell
    let items: [PanelNode]

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 148, maximum: 200), spacing: 10)], spacing: 16) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, p in
                PageCard(shell: shell, p: p)
            }
        }
        .padding(.vertical, 4)
    }
}

private struct PageCard: View {
    let shell: Shell
    let p: PanelNode
    @State private var target: Bool?   // nil: no drag over; true: drop before; false: drop after
    @State private var width: CGFloat = 0

    var body: some View {
        VStack(spacing: 6) {
            Button { shell.act(p.ref, "click") } label: {
                Thumb(src: p.src)
                    .aspectRatio(p.num ?? 0.707, contentMode: .fit)
                    .background(Color.white)
                    .clipShape(.rect(cornerRadius: 3))
                    .shadow(color: .black.opacity(0.18), radius: 3, y: 1)
                    .overlay(alignment: .topTrailing) {
                        if p.on == true { SignedBadge() }
                    }
                    .frame(height: 150)
            }
            .buttonStyle(.plain)
            .hoverEffect(.lift)
            .help(p.alt ?? "")
            .accessibilityLabel(p.alt ?? p.label ?? "")
            .draggable(p.ref ?? "") {
                Thumb(src: p.src).aspectRatio(p.num ?? 0.707, contentMode: .fit).frame(height: 90).background(Color.white)
            }

            Text(p.label ?? "").font(.caption).foregroundStyle(.secondary).monospacedDigit()

            HStack(spacing: 0) {
                ForEach(Array((p.items ?? []).enumerated()), id: \.offset) { _, b in
                    Button { shell.act(b.ref, "click") } label: {
                        Image(systemName: Self.symbol(b.key)).frame(maxWidth: .infinity, minHeight: 44).contentShape(.rect)
                    }
                    .buttonStyle(.borderless)
                    .foregroundStyle(b.disabled == true ? AnyShapeStyle(.tertiary) : b.danger == true ? AnyShapeStyle(.red) : AnyShapeStyle(.primary))
                    .disabled(b.disabled == true)
                    .help(b.label ?? "")
                    .accessibilityLabel(b.label ?? "")
                }
            }
        }
        .padding(8)
        .background(RoundedRectangle(cornerRadius: 10).fill(target == nil ? Color.clear : Color.accentColor.opacity(0.08)))
        // where the page will land, as the page's own line before or after the card
        .overlay(alignment: target == true ? .leading : .trailing) {
            if target != nil { Capsule().fill(Color.accentColor).frame(width: 3).padding(.vertical, 6).offset(x: target == true ? -8 : 8) }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .onDrop(of: [.plainText], delegate: CardDrop(width: width, target: $target) { from, before in
            guard let to = p.ref, from != to else { return }
            shell.dropPage(from, on: to, before: before)
        })
        .contextMenu {
            ForEach(Array((p.items ?? []).filter { $0.disabled != true }.enumerated()), id: \.offset) { _, b in
                Button(b.label ?? "", systemImage: Self.symbol(b.key), role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") }
            }
        }
    }

    static func symbol(_ key: String?) -> String {
        switch key {
        case "up": "arrow.left"
        case "down": "arrow.right"
        case "rot": "rotate.right"
        case "del": "trash"
        default: "ellipsis"
        }
    }
}

/// A drag over a card: which half it is over (the insertion line), and on drop the dragged card's ref.
private struct CardDrop: DropDelegate {
    let width: CGFloat
    @Binding var target: Bool?
    let drop: @MainActor (String, Bool) -> Void
    func dropUpdated(info: DropInfo) -> DropProposal? { target = info.location.x < width / 2; return DropProposal(operation: .move) }
    func dropExited(info: DropInfo) { target = nil }
    func performDrop(info: DropInfo) -> Bool {
        let before = info.location.x < width / 2
        target = nil
        guard let item = info.itemProviders(for: [.plainText]).first else { return false }
        _ = item.loadObject(ofClass: NSString.self) { s, _ in
            guard let ref = s as? String else { return }
            Task { @MainActor in drop(ref, before) }
        }
        return true
    }
}

/// The pad's touches: one stroke at a time, with the points the screen took between two frames (coalesced touches) and
/// each one's time. Once the Pencil has touched the pad, a finger is the hand resting on the screen; a stroke a palm
/// had started before the Pencil came down is taken back. A gesture recognizer, not plain touches: it claims the
/// touch at once, so neither the sheet nor the form under the pad scrolls away with a signature.
private struct PadTouch: UIViewRepresentable {
    enum Phase { case down, move, up, drop }
    let on: (Phase, PadStroke.Kind, [PadStroke.Pt]) -> Void

    func makeUIView(context: Context) -> UIView {
        let v = UIView()
        v.backgroundColor = .clear
        v.isMultipleTouchEnabled = true
        let r = Recognizer()
        v.addGestureRecognizer(r)
        r.on = on
        return v
    }
    func updateUIView(_ v: UIView, context: Context) { (v.gestureRecognizers?.first as? Recognizer)?.on = on }

    final class Recognizer: UIGestureRecognizer {
        var on: ((Phase, PadStroke.Kind, [PadStroke.Pt]) -> Void)?
        private var touch: UITouch?
        private var pencil = false

        private func kind(_ t: UITouch) -> PadStroke.Kind { t.type == .pencil ? .pen : t.type == .indirectPointer ? .mouse : .touch }
        private func pts(_ t: UITouch, _ e: UIEvent?) -> [PadStroke.Pt] {
            (e?.coalescedTouches(for: t) ?? [t]).map { .init(p: $0.preciseLocation(in: view), t: $0.timestamp * 1000) }
        }

        override func touchesBegan(_ touches: Set<UITouch>, with e: UIEvent) {
            for t in touches {
                let k = kind(t)
                if k == .pen {
                    pencil = true
                    if let old = touch, kind(old) == .touch { on?(.drop, .touch, []); touch = nil }
                }
                guard touch == nil, !(k == .touch && pencil) else { if state == .possible { ignore(t, for: e) }; continue }
                touch = t
                if state == .possible { state = .began }
                on?(.down, k, [.init(p: t.preciseLocation(in: view), t: t.timestamp * 1000)])
            }
        }
        override func touchesMoved(_ touches: Set<UITouch>, with e: UIEvent) {
            guard let t = touch, touches.contains(t) else { return }
            state = .changed
            on?(.move, kind(t), pts(t, e))
        }
        override func touchesEnded(_ touches: Set<UITouch>, with e: UIEvent) { finish(touches, e, .ended) }
        // the system took the touch (a call, a gesture from the edge): the line ends where it was
        override func touchesCancelled(_ touches: Set<UITouch>, with e: UIEvent) { finish(touches, e, .cancelled) }
        private func finish(_ touches: Set<UITouch>, _ e: UIEvent, _ end: UIGestureRecognizer.State) {
            guard let t = touch, touches.contains(t) else { return }
            touch = nil
            on?(.up, kind(t), [.init(p: t.preciseLocation(in: view), t: t.timestamp * 1000)])
            state = end
        }
        override func reset() { touch = nil }
    }
}
