import SwiftUI
#if os(macOS)
import AppKit
#else
import UIKit
#endif

/// How the frame moves. With Reduce Motion on, what would slide or spring in only fades.
@MainActor enum Motion {
    static var reduced: Bool {
        #if os(macOS)
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        #else
        UIAccessibility.isReduceMotionEnabled
        #endif
    }
    /// a bar or a panel coming in from an edge
    static func from(_ edge: Edge) -> AnyTransition { reduced ? .opacity : .move(edge: edge).combined(with: .opacity) }
    static var smooth: Animation { reduced ? .easeOut(duration: 0.15) : .smooth }
    static var quick: Animation { reduced ? .easeOut(duration: 0.15) : .smooth(duration: 0.25) }
}

/// The blur under the bar that the page scrolls beneath. It fades out downwards; with Reduce Transparency or
/// Increase Contrast it is a plain bar with an edge, so the title never sits on page text.
struct BarBackdrop: View {
    /// the bar's own height, and how far below it the blur fades
    let bar: CGFloat
    let fade: CGFloat
    let material: Material
    let plain: Color
    @Environment(\.accessibilityReduceTransparency) private var solid
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        if solid || contrast == .increased {
            VStack(spacing: 0) { plain; Divider() }.frame(height: bar)
        } else {
            Rectangle().fill(material)
                .mask(LinearGradient(stops: [.init(color: .black, location: 0), .init(color: .black, location: 0.55),
                                             .init(color: .clear, location: 1)], startPoint: .top, endPoint: .bottom))
                .frame(height: bar + fade)
        }
    }
}

/// "This page has signatures": a small signature mark on the thumbnail (a red dot reads as an error or as unread).
struct SignedBadge: View {
    var body: some View {
        Image(systemName: "signature")
            .font(.system(size: 9, weight: .bold))
            .foregroundStyle(.white)
            .padding(.horizontal, 4).padding(.vertical, 3)
            .background(Capsule().fill(Color.accentColor))
            .overlay(Capsule().strokeBorder(.white, lineWidth: 1))
            .padding(3)
            .accessibilityHidden(true) // the thumbnail's own label says it
    }
}

/// The page couldn't be loaded: what happened and a way on.
struct LoadFailed: View {
    let title: String
    let message: String
    let retry: String
    let again: () -> Void
    var body: some View {
        ContentUnavailableView {
            Label(title, systemImage: "exclamationmark.triangle")
        } description: {
            Text(message).textSelection(.enabled)
        } actions: {
            Button(retry, action: again).buttonStyle(.borderedProminent)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(.background)
    }
}
