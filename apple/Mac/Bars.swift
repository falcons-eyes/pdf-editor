import SwiftUI

// The page's notice bars over the document (`.sample-bar` in the stage): 예시 문서로 둘러보는 중 [새 PDF 열기], the Finder
// warnings (원본이 바뀌었습니다 [다시 불러오기] ✕) and the 제출용 사본 bar. A script reads the visible ones; native draws
// them as a glass info bar under the toolbar, and each button presses the page's own (the web bars stay, unseen).

struct InfoBar: Codable, Equatable, Identifiable {
    struct Btn: Codable, Equatable { var ref: String?; var label: String; var primary: Bool; var dismiss: Bool }
    var id: String
    var kind: String   // sample | warn | kit | kit-good | kit-bad
    var bold: String
    var text: String
    var buttons: [Btn]
}

extension Shell {
    func receiveBars(_ json: String) {
        guard let b = try? JSONDecoder().decode([InfoBar].self, from: Data(json.utf8)), b != bars else { return }
        if b.map(\.id) != bars.map(\.id) { print("bars: \(b.map { "\($0.id) \($0.bold) \($0.buttons.map(\.label))" })"); fflush(stdout) }
        bars = b
    }

    static let barsScript = #"""
    (() => {
      let last = "";
      const snap = () => {
        const K = window.__shellKit; if (!K) return;
        const { R, T } = K;
        const out = [...document.querySelectorAll("#stage > .sample-bar")].filter((b) => !b.hidden && b.childElementCount).map((b) => {
          const span = b.querySelector(":scope > span") || b, bold = T(span.querySelector("b")), all = T(span);
          const cl = b.classList;
          return { id: b.id || "bar", kind: cl.contains("kit-bar") ? (cl.contains("bad") ? "kit-bad" : cl.contains("good") ? "kit-good" : "kit") : cl.contains("warnbar") ? "warn" : "sample",
            bold, text: bold && all.startsWith(bold) ? all.slice(bold.length).trim() : all,
            buttons: [...b.querySelectorAll("button")].map((x) => ({ ref: R(x), label: T(x) || x.getAttribute("aria-label") || x.dataset.tip || "",
              primary: x.classList.contains("primary"), dismiss: x.classList.contains("icon") })) };
        });
        const j = JSON.stringify(out);
        if (j !== last) { last = j; window.webkit.messageHandlers.bars.postMessage(j); }
      };
      setInterval(snap, 200);
    })();
    """#

    /// The web bars keep their place in the page (so nothing below them moves) but are never seen or hit.
    static let barsCSS = """
    html.native-shell #stage > .sample-bar { visibility: hidden !important; pointer-events: none !important; }
    """
}

/// The page's notice bars as glass info bars, stacked under the toolbar over the document.
struct InfoBars: View {
    let shell: Shell

    var body: some View {
        VStack(spacing: 8) {
            ForEach(shell.bars) { bar in InfoBarView(shell: shell, bar: bar) }
        }
        .frame(maxWidth: 780)
        .padding(.horizontal, 20)
        .animation(Motion.smooth, value: shell.bars.map(\.id))
    }
}

private struct InfoBarView: View {
    let shell: Shell
    let bar: InfoBar

    private var tint: Color {
        switch bar.kind {
        case "warn", "kit-bad": .red
        case "kit-good": .green
        case "kit": .accentColor
        default: .secondary
        }
    }
    private var symbol: String {
        switch bar.kind {
        case "warn", "kit-bad": "exclamationmark.triangle.fill"
        case "kit-good": "checkmark.seal.fill"
        case "kit": "doc.badge.ellipsis"
        default: "doc.text"
        }
    }

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol).foregroundStyle(tint).font(.body)
            Group {
                if bar.bold.isEmpty { Text(bar.text) }
                else { Text("\(Text(bar.bold).fontWeight(.semibold).foregroundStyle(bar.kind == "sample" ? Color.primary : tint)) \(Text(bar.text))") }
            }
            .font(.callout)
            .foregroundStyle(.secondary)
            .lineLimit(2)
            .fixedSize(horizontal: false, vertical: true)
            ForEach(Array(bar.buttons.enumerated()), id: \.offset) { _, b in
                if b.dismiss {
                    Button { shell.act(b.ref, "click") } label: { Image(systemName: "xmark").font(.caption.weight(.semibold)).frame(width: 24, height: 24).contentShape(.rect) }
                        .buttonStyle(.borderless).foregroundStyle(.secondary).help(b.label).accessibilityLabel(b.label)
                } else if b.primary {
                    Button(b.label) { shell.act(b.ref, "click") }.buttonStyle(.borderedProminent).buttonBorderShape(.capsule).controlSize(.regular).fixedSize()
                } else {
                    Button(b.label) { shell.act(b.ref, "click") }.buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.regular).fixedSize()
                }
            }
        }
        .padding(.leading, 14).padding(.trailing, 8).padding(.vertical, 7)
        .fixedSize(horizontal: false, vertical: true)
        .contentShape(.rect)
        .onTapGesture {} // a click on the bar itself must not fall through to the page underneath
        .glassEffect(bar.kind == "warn" || bar.kind == "kit-bad" ? .regular.tint(.red.opacity(0.12)) : .regular, in: .rect(cornerRadius: 14))
        .transition(Motion.from(.top))
        .accessibilityElement(children: .contain)
    }
}
