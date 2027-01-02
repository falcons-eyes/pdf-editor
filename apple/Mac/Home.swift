import AppKit
import SwiftUI
import UniformTypeIdentifiers

// 보관함 (the home view) drawn natively: header with search and filter, the document list, the empty state, 제출용 사본
// 만들기 and the example cards. Same pattern as the inspector: the page renders its home as always, a script reads it
// into a model, native draws it on top, and every button presses the page's own (hidden) one.

struct HomeMirror: Codable, Equatable {
    struct Btn: Codable, Equatable { var ref: String?; var label: String; var primary: Bool?; var on: Bool?; var disabled: Bool? }
    struct Field: Codable, Equatable { var ref: String?; var label: String; var value: String }
    struct Doc: Codable, Equatable {
        var ref: String?; var name: String; var src: String; var srcWarn: Bool; var thumb: String?
        var work: String; var workOn: Bool; var saved: String
        var file: String; var fileCls: String; var fileSub: String; var sealed: String?
        var current: Bool; var acts: [Btn]
    }
    struct Card: Codable, Equatable {
        var ref: String?; var icon: String?; var seal: Bool; var title: String; var text: String
        var tool: String; var rest: String; var go: String; var busy: Bool; var disabled: Bool?
    }
    struct Group: Codable, Equatable { var title: String; var cards: [Card] }
    struct Empty: Codable, Equatable { var title: String; var text: String; var buttons: [Btn] }

    var view = ""
    var title = ""
    var sub = ""
    var search: Field?
    var filters: [Btn] = []
    var explain: [String] = []
    var docs: [Doc]?
    var noMatch: String?
    var empty: Empty?
    var kit: Card?
    var exTitle = ""
    var exCount: String?
    var exToggle: Btn?
    var exSub: String?
    var groups: [Group] = []
}

extension Shell {
    func receiveHome(_ json: String) {
        guard let h = try? JSONDecoder().decode(HomeMirror.self, from: Data(json.utf8)), h != home else { return }
        if h.view == "home" && (h.docs?.count != home.docs?.count || h.groups.count != home.groups.count) {
            print("home: docs=\(h.docs.map { String($0.count) } ?? "-") examples=\(h.groups.map(\.cards.count)) empty=\(h.empty != nil)"); fflush(stdout)
        }
        home = h
    }

    static let homeScript = #"""
    (() => {
      let last = "";
      const q = (s, r = document) => r.querySelector(s), qa = (s, r = document) => [...r.querySelectorAll(s)];
      const shown = (el) => !!el && !el.hidden && !el.closest("[hidden]");
      const icons = new WeakMap();
      const snap = () => {
        const K = window.__shellKit, P = window.__pdfe; if (!K || !P || !P.S) return;
        const { R, T, svgSrc, thumb } = K;
        const icon = (svg) => { if (!svg) return null; if (!icons.has(svg)) icons.set(svg, svgSrc(svg)); return icons.get(svg); };
        const b = (x) => ({ ref: R(x), label: T(x) || x.dataset.tip || x.getAttribute("aria-label") || "", primary: x.classList.contains("primary") || null,
          on: x.getAttribute("aria-pressed") === "true" || x.getAttribute("aria-expanded") === "true" || null, disabled: x.disabled || null });
        const card = (c) => {
          const use = q(".ex-use", c), tool = T(q(".ex-use b", c));
          return { ref: R(c), icon: icon(q(".ex-ic svg", c)), seal: !!q(".ex-ic.seal", c), title: T(q(".ex-txt strong", c)),
            text: T(q(".ex-txt > span:not(.ex-use)", c)), tool, rest: T(use).slice(tool.length).replace(/^\s*·\s*/, ""),
            go: T(q(".ex-go .lbl", c)), busy: c.getAttribute("aria-busy") === "true", disabled: c.disabled || null };
        };
        let st = { view: P.S.view || "" };
        if (P.S.view === "home") {
          const si = q("#doc-search"), tog = q("#ex-toggle");
          Object.assign(st, {
            title: T(q(".home-head h1")), sub: T(q("#home-sub")),
            search: si ? { ref: R(si), label: si.placeholder || si.getAttribute("aria-label") || "", value: si.value } : null,
            filters: qa("#doc-filter button").map(b),
            explain: shown(q("#explain")) ? qa("#explain > span").filter(shown).map(T).filter(Boolean) : [],
            docs: shown(q("#doc-list")) ? qa("#doc-list .doc-row").map((r) => {
              const fc = q(".c-file .chip:not(.sealed)", r);
              return { ref: R(q(".doc-open", r)), name: T(q(".doc-title strong", r)), src: T(q(".doc-title > span", r)), srcWarn: !!q(".src-warn", r),
                thumb: thumb(q(".doc-thumb img", r)), work: T(q(".c-work .chip", r)), workOn: !!q(".c-work .chip.work", r), saved: T(q(".c-work small", r)),
                file: T(fc), fileCls: fc ? [...fc.classList].filter((c) => c !== "chip").join(" ") : "", fileSub: T(q(".c-file small", r)),
                sealed: T(q(".chip.sealed", r)) || null, current: r.classList.contains("current"),
                acts: qa(".doc-acts .btn:not(.more)", r).map(b) };
            }) : null,
            noMatch: T(q("#doc-list .no-match")) || null,
            empty: shown(q("#home-empty")) ? { title: T(q("#home-empty h2")), text: T(q("#home-empty > p")),
              buttons: qa("#home-empty .row-btns .btn").filter((x) => x.getClientRects().length).map(b) } : null,
            kit: q("#kit-entry-btn") ? card(q("#kit-entry-btn")) : null,
            exTitle: tog ? T(q("span:not(.n)", tog)) : T(q("#ex-h")), exCount: tog ? T(q(".n", tog)) : null, exToggle: tog ? b(tog) : null,
            exSub: T(q("#examples .ex-sub")) || null,
            groups: shown(q("#ex-list")) ? qa("#examples .ex-group").map((g) => ({ title: T(q("h3", g)), cards: qa(".ex-card", g).map(card) })) : [],
          });
        }
        const j = JSON.stringify(st);
        if (j !== last) { last = j; window.webkit.messageHandlers.home.postMessage(j); }
      };
      setInterval(snap, 250);
    })();
    """#
}

/// The native 보관함. Drawn over the page's home (which keeps running underneath); a PDF dropped on it opens like a
/// Finder "Open With".
struct HomeView: View {
    @Bindable var shell: Shell
    @State private var query = ""
    @State private var dropping = false
    @FocusState private var searchFocused: Bool

    private var h: HomeMirror { shell.home }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 22) {
                if h.docs != nil { header }
                if let docs = h.docs { docList(docs) }
                if let e = h.empty { emptyState(e) }
                if let k = h.kit { KitCard(card: k) { shell.act(k.ref, "click") } }
                examples
            }
            .frame(maxWidth: 920)
            .padding(.horizontal, 32)
            .padding(.bottom, 40)
            .frame(maxWidth: .infinity)
        }
        // SwiftUI only claims the mouse where something takes it: without this, a click on an empty part of the home
        // (or just beside a small button) went through to the page's own home underneath and opened an example
        .background(Color(nsColor: .windowBackgroundColor).contentShape(.rect).onTapGesture {})
        .overlay {
            if dropping {
                RoundedRectangle(cornerRadius: 14).strokeBorder(Color.accentColor, style: StrokeStyle(lineWidth: 2, dash: [7, 5]))
                    .padding(10).allowsHitTesting(false)
            }
        }
        .onDrop(of: [.fileURL], isTargeted: $dropping) { providers in
            guard !shell.state.kiosk, let p = providers.first(where: { $0.registeredContentTypes.contains { $0.conforms(to: .pdf) } }) ?? providers.first else { return false }
            _ = p.loadObject(ofClass: URL.self) { url, _ in
                guard let url, url.pathExtension.lowercased() == "pdf" else { Task { @MainActor in NSSound.beep() }; return }
                Task { @MainActor in print("home: dropped \(url.lastPathComponent)"); fflush(stdout); shell.open(url) }
            }
            return true
        }
        .onChange(of: h.search?.value, initial: true) { _, v in if let v, v != query { query = v } }
    }

    // MARK: header: 보관함, its counts, search and filter
    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(alignment: .firstTextBaseline) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(h.title).font(.largeTitle.bold()).accessibilityAddTraits(.isHeader)
                    Text(h.sub).font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                if let s = h.search {
                    HStack(spacing: 5) {
                        Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                        TextField(s.label, text: $query, prompt: Text(s.label)).textFieldStyle(.plain).focused($searchFocused)
                            .onKeyPress(.escape) { if query.isEmpty { return .ignored }; query = ""; return .handled }
                        if !query.isEmpty {
                            Button { query = "" } label: { Image(systemName: "xmark.circle.fill").frame(width: 20, height: 20).contentShape(.rect) }
                                .buttonStyle(.plain).foregroundStyle(.secondary).accessibilityLabel(shell.lang == "ko" ? "검색어 지우기" : "Clear")
                        }
                    }
                        .padding(.horizontal, 10).frame(width: 220, height: 30)
                        .background(Capsule().fill(.quaternary.opacity(0.6)))
                        .overlay(Capsule().strokeBorder(Color.accentColor, lineWidth: searchFocused ? 2 : 0))
                        .onChange(of: shell.searching) { _, on in if on { searchFocused = true; shell.searching = false } }
                        .onChange(of: query) { _, v in if v != s.value { shell.act(s.ref, "input", v) } }
                }
                if !h.filters.isEmpty {
                    Picker("", selection: Binding(get: { h.filters.first(where: { $0.on == true })?.ref ?? "" },
                                                  set: { r in shell.act(r, "click") })) {
                        ForEach(h.filters, id: \.ref) { f in Text(f.label).tag(f.ref ?? "") }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                }
            }
            if !h.explain.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    ForEach(h.explain, id: \.self) { Text($0) }
                }
                .font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    // MARK: the documents
    private func docList(_ docs: [HomeMirror.Doc]) -> some View {
        VStack(spacing: 0) {
            if let m = h.noMatch {
                Text(m).foregroundStyle(.secondary).frame(maxWidth: .infinity).padding(24)
            }
            ForEach(Array(docs.enumerated()), id: \.offset) { i, d in
                if i > 0 { Divider().padding(.leading, 72) }
                DocRow(shell: shell, d: d)
            }
        }
        .background(RoundedRectangle(cornerRadius: 12).fill(Color(nsColor: .controlBackgroundColor)))
        .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(.separator))
    }

    // MARK: an empty 보관함
    private func emptyState(_ e: HomeMirror.Empty) -> some View {
        ContentUnavailableView {
            Label(e.title, systemImage: "signature")
        } description: {
            Text(e.text)
        } actions: {
            HStack {
                ForEach(e.buttons, id: \.ref) { b in
                    if b.primary == true {
                        Button(b.label) { shell.act(b.ref, "click") }.buttonStyle(.borderedProminent).controlSize(.large)
                    } else {
                        Button(b.label) { shell.act(b.ref, "click") }.buttonStyle(.bordered).controlSize(.large)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 28)
        .background(RoundedRectangle(cornerRadius: 14).fill(Color(nsColor: .controlBackgroundColor)))
        .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(.separator, style: StrokeStyle(lineWidth: 1, dash: [6, 4])))
    }

    // MARK: 예시로 해 보기
    @ViewBuilder private var examples: some View {
        if !h.exTitle.isEmpty {
            VStack(alignment: .leading, spacing: 12) {
                if let tog = h.exToggle {
                    Button { shell.act(tog.ref, "click") } label: {
                        HStack(spacing: 6) {
                            Image(systemName: "chevron.right").font(.caption.bold()).rotationEffect(.degrees(tog.on == true ? 90 : 0))
                            Text(h.exTitle).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                            if let n = h.exCount { Text(n).font(.callout).foregroundStyle(.secondary) }
                        }
                    }
                    .buttonStyle(.plain)
                    .accessibilityValue(tog.on == true ? shell.t(.expanded) : shell.t(.collapsed))
                } else {
                    Text(h.exTitle).font(.title2.bold()).accessibilityAddTraits(.isHeader)
                }
                if let s = h.exSub { Text(s).font(.callout).foregroundStyle(.secondary) }
                ForEach(h.groups, id: \.title) { g in
                    Text(g.title).font(.headline).foregroundStyle(.secondary).padding(.top, 4).accessibilityAddTraits(.isHeader)
                    LazyVGrid(columns: [GridItem(.adaptive(minimum: 340), spacing: 12)], spacing: 12) {
                        ForEach(g.cards, id: \.ref) { c in ExampleCard(card: c) { shell.act(c.ref, "click") } }
                    }
                }
            }
        }
    }
}

private struct DocRow: View {
    let shell: Shell
    let d: HomeMirror.Doc
    @State private var hover = false
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        HStack(spacing: 14) {
            Button { shell.act(d.ref, "click") } label: {
                HStack(spacing: 14) {
                    Group {
                        if let t = d.thumb { Thumb(src: t) } else { Image(systemName: "doc").font(.title2).foregroundStyle(.secondary) }
                    }
                    .frame(width: 40, height: 52)
                    .background(Color.white)
                    .clipShape(.rect(cornerRadius: 3))
                    .shadow(color: .black.opacity(0.15), radius: 2, y: 1)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(d.name).fontWeight(.semibold).lineLimit(1).help(d.name)
                        Text(d.src).font(.subheadline).foregroundStyle(d.srcWarn ? Color.red : .secondary).lineLimit(1).help(d.src)
                    }
                    Spacer(minLength: 12)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)

            VStack(alignment: .leading, spacing: 3) {
                Chip(text: d.work, tint: d.workOn ? .accentColor : .secondary)
                Text(d.saved).font(.subheadline).foregroundStyle(.secondary)
            }
            .frame(width: 150, alignment: .leading)

            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 4) {
                    Chip(text: d.file, tint: Self.tint(d.fileCls), lock: d.fileCls.contains("perm"))
                    if let s = d.sealed { Chip(text: s, tint: .primary, lock: true, outline: true) }
                }
                Text(d.fileSub).font(.subheadline).foregroundStyle(d.fileCls.contains("warn") ? Color.red : .secondary).lineLimit(1).help(d.fileSub)
            }
            .frame(width: 190, alignment: .leading)

            HStack(spacing: 2) {
                ForEach(d.acts, id: \.ref) { a in
                    Button { shell.act(a.ref, "click") } label: { Image(systemName: Self.symbol(a.label)).frame(width: 26, height: 26).contentShape(.rect) }
                        .buttonStyle(.borderless)
                        .help(a.label)
                        .accessibilityLabel(a.label)
                }
            }
            .foregroundStyle(hover ? AnyShapeStyle(.primary) : AnyShapeStyle(.secondary))
        }
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(d.current ? Color.accentColor.opacity(contrast == .increased ? 0.25 : 0.08) : hover ? Color.primary.opacity(0.03) : .clear)
        .onHover { hover = $0 }
        .contextMenu {
            Button(shell.lang == "ko" ? "열기" : "Open", systemImage: "doc") { shell.act(d.ref, "click") }
            ForEach(d.acts, id: \.ref) { a in Button(a.label, systemImage: Self.symbol(a.label)) { shell.act(a.ref, "click") } }
        }
    }

    static func tint(_ cls: String) -> Color {
        if cls.contains("ok") { return .green }
        if cls.contains("work") { return .accentColor }
        if cls.contains("warn") { return .red }
        if cls.contains("perm") { return .orange }
        return .secondary
    }

    /// The page's row buttons carry only their words (their icons are inline SVG): pick a symbol by what they say.
    static func symbol(_ label: String) -> String {
        let l = label.lowercased()
        // first: 보관함에서 빼기's words also say Finder ("Finder의 파일은 지우지 않습니다")
        if l.contains("빼") || l.contains("remove") { return "minus.circle" }
        if l.contains("finder") || l.contains("reveal") || l.contains("보기") && l.contains("폴더") { return "folder" }
        if l.contains("권한") || l.contains("access") { return "key" }
        if l.contains("다시 연결") || l.contains("relink") || l.contains("찾") { return "link" }
        if l.contains("열기") || l.contains("open") { return "arrow.up.forward.app" }
        return "ellipsis"
    }
}

private struct Chip: View {
    let text: String
    let tint: Color
    var lock = false
    var outline = false
    var body: some View {
        HStack(spacing: 4) {
            // the state by shape as well as colour; the words in the text colour (green or orange on its own tint is too faint)
            Image(systemName: lock ? "lock.fill" : tint == .green ? "checkmark.circle.fill" : tint == .red ? "exclamationmark.triangle.fill" : "circle.fill")
                .imageScale(.small).font(tint == .green || tint == .red || lock ? .caption : .system(size: 6)).foregroundStyle(tint)
            Text(text).font(.subheadline.weight(.medium)).lineLimit(1)
        }
        .padding(.horizontal, 7).padding(.vertical, 2)
        .background(Capsule().fill(outline ? Color.clear : tint.opacity(0.12)))
        .overlay(Capsule().strokeBorder(outline ? Color.secondary.opacity(0.4) : .clear))
    }
}

/// 예시로 해 보기's cards: the page's icon, what it is for, the tool it uses (and what else that tool does), 시작.
private struct ExampleCard: View {
    let card: HomeMirror.Card
    let action: () -> Void
    @State private var hover = false

    var body: some View {
        Button(action: action) {
            HStack(alignment: .top, spacing: 12) {
                CardIcon(src: card.icon, seal: card.seal)
                VStack(alignment: .leading, spacing: 4) {
                    Text(card.title).fontWeight(.semibold).multilineTextAlignment(.leading).fixedSize(horizontal: false, vertical: true)
                    Text(card.text).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    Text("\(Text(card.tool).foregroundStyle(Color.accentColor).fontWeight(.semibold))\(Text(card.rest.isEmpty ? "" : " · " + card.rest).foregroundStyle(.secondary))")
                        .font(.caption)
                }
                Spacer(minLength: 6)
                if card.busy { ProgressView().controlSize(.small) } else {
                    HStack(spacing: 2) { Text(card.go); Image(systemName: "chevron.right") }
                        .font(.callout.weight(.medium)).foregroundStyle(Color.accentColor)
                }
            }
            .padding(14)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading) // the cards of a row are one height
            .background(RoundedRectangle(cornerRadius: 12).fill(Color(nsColor: .controlBackgroundColor)))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(hover ? Color.accentColor.opacity(0.5) : Color.secondary.opacity(0.2)))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(card.disabled == true)
        .onHover { hover = $0 }
    }
}

/// 제출용 사본 만들기: one wide card, set apart with the accent outline as on the page.
private struct KitCard: View {
    let card: HomeMirror.Card
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                CardIcon(src: card.icon, seal: false)
                VStack(alignment: .leading, spacing: 3) {
                    Text(card.title).fontWeight(.semibold)
                    Text(card.text).font(.callout).foregroundStyle(.secondary)
                }
                Spacer()
                Image(systemName: "chevron.right").foregroundStyle(.secondary)
            }
            .padding(14)
            .background(RoundedRectangle(cornerRadius: 12).fill(Color.accentColor.opacity(0.05)))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(Color.accentColor.opacity(0.6)))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
    }
}

private struct CardIcon: View {
    let src: String?
    let seal: Bool
    var body: some View {
        RoundedRectangle(cornerRadius: 9)
            .fill((seal ? Color.red : Color.accentColor).opacity(0.1))
            .frame(width: 38, height: 38)
            .overlay { if let src { Thumb(src: src).frame(width: 20, height: 20) } }
    }
}
