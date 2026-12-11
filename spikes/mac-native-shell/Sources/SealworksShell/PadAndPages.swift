import AppKit
import SwiftUI
import UniformTypeIdentifiers

// The two page dialogs that are more than a form: drawing a signature and 쪽 정리 (arranging pages).
// Both stay driven by the page: the pad hands its points to the page's canvas, the grid's buttons and drops go to the
// page's own cards. Native only draws and takes the input.

extension Shell {
    /// One point of a native stroke, in the page canvas's CSS pixels. `up` answers with the page's redrawn pad.
    func padPoint(_ ref: String?, _ phase: String, _ p: CGPoint, done: ((String?) -> Void)? = nil) {
        guard let ref else { return }
        webView?.callAsyncJavaScript("return window.__shellPad?.(r, p, x, y) ?? null", arguments: ["r": ref, "p": phase, "x": p.x, "y": p.y],
                                     in: nil, in: .page) { r in
            if case .success(let v) = r { done?(v as? String) } else { done?(nil) }
        }
    }

    /// A card dropped on another one: the page moves the page as its own drag and drop would.
    func dropPage(_ from: String, on to: String, before: Bool) {
        webView?.callAsyncJavaScript("return window.__shellPageDrop?.(a, b, c) ?? false", arguments: ["a": from, "b": to, "c": before],
                                     in: nil, in: .page) { r in
            if case .success(let v) = r { print("pages: drop \(from) on \(to) before=\(before) → \(v)"); fflush(stdout) } // spike log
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

    private struct Pt { var p: CGPoint; var t: TimeInterval }
    @State private var live: [Pt] = []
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
            if let hint = node.hint, live.isEmpty, ending.isEmpty, picture == nil {
                Text(hint).font(.callout).foregroundStyle(Color.black.opacity(0.35))
            }
            Thumb(src: picture ?? node.src).allowsHitTesting(false)
            Canvas { g, _ in
                let k = pageScale
                for s in ending + [live] { Self.stroke(s, in: &g, scale: k, color: ink, base: node.step ?? 2.6) }
            }
            .allowsHitTesting(false)
        }
        .aspectRatio(pageW / pageH, contentMode: .fit)
        .clipShape(.rect(cornerRadius: 10))
        .overlay(RoundedRectangle(cornerRadius: 10).strokeBorder(.separator))
        .onGeometryChange(for: CGSize.self) { $0.size } action: { size = $0 }
        .contentShape(.rect)
        // AppKit takes the pointer: the first click already draws (acceptsFirstMouse), even in an inactive window
        .overlay(PadInput { phase, at, t in
            let p = CGPoint(x: at.x / pageScale, y: at.y / pageScale)
            switch phase {
            case .down:
                live = [Pt(p: p, t: t)]
                shell.padPoint(node.ref, "down", p)
            case .move:
                guard !live.isEmpty else { return }
                live.append(Pt(p: p, t: t))
                shell.padPoint(node.ref, "move", p)
            case .up:
                guard !live.isEmpty else { return }
                let s = live
                print("pad: stroke of \(s.count) points"); fflush(stdout) // spike log
                ending.append(s); live = []
                shell.padPoint(node.ref, "up", p) { src in
                    if let src { picture = src }
                    ending.removeAll()
                }
            }
        })
        .onChange(of: node.src) { picture = nil } // undo, clear, a new ink: the page redrew its pad
        .accessibilityElement()
        .accessibilityLabel(node.hint ?? "서명 칸")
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
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 124, maximum: 168), spacing: 14)], spacing: 16) {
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
                        if p.on == true { Circle().fill(Color.accentColor).frame(width: 8, height: 8).padding(6) }
                    }
                    .frame(height: 150)
            }
            .buttonStyle(.plain)
            .help(p.alt ?? "")
            .accessibilityLabel(p.alt ?? p.label ?? "")
            .draggable(p.ref ?? "") {
                Thumb(src: p.src).aspectRatio(p.num ?? 0.707, contentMode: .fit).frame(height: 90).background(Color.white)
            }

            Text(p.label ?? "").font(.caption).foregroundStyle(.secondary).monospacedDigit()

            HStack(spacing: 2) {
                ForEach(Array((p.items ?? []).enumerated()), id: \.offset) { _, b in
                    Button { shell.act(b.ref, "click") } label: {
                        Image(systemName: Self.symbol(b.key)).frame(width: 22, height: 18)
                    }
                    .buttonStyle(.borderless)
                    .foregroundStyle(b.danger == true ? Color.red : Color.secondary)
                    .opacity(b.disabled == true ? 0.3 : 1)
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
            ForEach(Array((p.items ?? []).enumerated()), id: \.offset) { _, b in
                Button(b.label ?? "", systemImage: Self.symbol(b.key), role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") }
                    .disabled(b.disabled == true)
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

/// The pad's pointer: mouse, trackpad or tablet, in view points from the top left, with the event's time in ms.
private struct PadInput: NSViewRepresentable {
    enum Phase { case down, move, up }
    let on: (Phase, CGPoint, TimeInterval) -> Void

    func makeNSView(context: Context) -> V { V() }
    func updateNSView(_ v: V, context: Context) { v.on = on }

    final class V: NSView {
        var on: ((Phase, CGPoint, TimeInterval) -> Void)?
        override var isFlipped: Bool { true }
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
        override func resetCursorRects() { addCursorRect(bounds, cursor: .crosshair) }
        private func send(_ p: Phase, _ e: NSEvent) { on?(p, convert(e.locationInWindow, from: nil), e.timestamp * 1000) }
        override func mouseDown(with e: NSEvent) { send(.down, e) }
        override func mouseDragged(with e: NSEvent) { send(.move, e) }
        override func mouseUp(with e: NSEvent) { send(.up, e) }
    }
}
