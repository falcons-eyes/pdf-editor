import UIKit
import SwiftUI

/// One control or line of the page's side panel, as the mirror script read it from the DOM.
/// The page builds its panel differently for every kind of item (stamp, cover box, 간인, sign slot, …); instead of
/// re-writing each one in Swift, the frame reads whatever the page rendered and draws native controls for it.
/// Every action goes back to the hidden web element (`ref`), so the page's own logic, undo and validation still run.
struct PanelNode: Codable {
    var t: String
    var ref: String?
    var title: String?, hint: String?, text: String?
    var label: String?, value: String?, unit: String?, meta: String?
    var min: Double?, max: Double?, step: Double?, num: Double?
    var on: Bool?, disabled: Bool?, danger: Bool?, primary: Bool?, sample: Bool?, cancel: Bool?, multi: Bool?
    var src: String?, color: String?, key: String?, alt: String?, altLabel: String?
    /// the keyboard the page's field asks for: its inputmode, or an <input> type other than text (password, number, …)
    var kb: String?
    var items: [PanelNode]?
    var options: [PanelNode]?
}

extension Shell {
    /// Native → page: a control acts on its hidden web element (`__shellAct`, from the shared web/native-frame/panel.js),
    /// so the page's own logic, undo and validation run.
    func act(_ ref: String?, _ op: String, _ value: Any? = nil) {
        guard let ref else { return }
        webView?.callAsyncJavaScript("window.__shellAct?.(r, o, v)", arguments: ["r": ref, "o": op, "v": value ?? NSNull()], in: nil, in: .page) { _ in }
    }

    /// The shared panel.js post: the open bottom sheet (the editor's #ed-side or home's #home-side), else the editor's
    /// side panel. Home's sheet goes to `home`, the editor's to the inspector / mode sheet.
    struct PanelMessage: Codable { var side: String; var open: Bool; var mode: String; var title: String; var nodes: [PanelNode] }

    func receivePanel(_ json: String) {
        guard let data = json.data(using: .utf8), let m = try? JSONDecoder().decode(PanelMessage.self, from: data) else { return }
        if m.side == "home-side" {
            home = HomePanel(open: m.open, title: m.title, nodes: m.nodes)
        } else {
            if home.open { home = HomePanel() }
            panel = m.nodes
        }
    }
}

// MARK: - Native inspector

struct InspectorView: View {
    @Bindable var shell: Shell
    /// what to draw: the editor's panel by default, or another of the page's side panels (home's library sheet)
    var nodes: [PanelNode]? = nil

    private struct Group: Identifiable { let id: Int; var head: PanelNode?; var nodes: [PanelNode] }

    private var groups: [Group] {
        var out: [Group] = []
        for n in nodes ?? shell.panel {
            if n.t == "head" || out.isEmpty { out.append(Group(id: out.count, head: n.t == "head" ? n : nil, nodes: [])) }
            if n.t != "head" { out[out.count - 1].nodes.append(n) }
        }
        return out
    }

    var body: some View {
        Form {
            ForEach(groups) { g in
                Section {
                    ForEach(Array(g.nodes.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
                } header: {
                    if let h = g.head {
                        HStack {
                            Text(h.title ?? "")
                            Spacer()
                            if let hint = h.hint { Text(hint).foregroundStyle(.secondary).fontWeight(.regular) }
                        }
                    }
                }
            }
        }
        .formStyle(.grouped)
        .scrollContentBackground(.hidden)
    }
}

struct NodeView: View {
    let shell: Shell
    let node: PanelNode
    /// the accessibility text sizes: one thing a line, nothing cut
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        switch node.t {
        case "sel":
            HStack(spacing: 12) {
                Thumb(src: node.src).frame(width: 44, height: 44)
                VStack(alignment: .leading, spacing: 2) {
                    if node.ref != nil { CommitField(shell: shell, ref: node.ref, value: node.value ?? "", prompt: "").font(.headline) }
                    else { Text(node.value ?? "").font(.headline) }
                    Text(node.meta ?? "").font(.caption).foregroundStyle(.secondary)
                }
            }
        case "fields":
            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 8) {
                let items = node.items ?? [], per = type.isAccessibilitySize ? 1 : 2
                ForEach(Array(stride(from: 0, to: items.count, by: per)), id: \.self) { i in
                    GridRow {
                        FieldView(shell: shell, f: items[i])
                        if per == 2, i + 1 < items.count { FieldView(shell: shell, f: items[i + 1]) }
                    }
                }
            }
        case "slider":
            SliderRow(shell: shell, node: node).id(node.ref)
        case "swatches" where (node.label ?? "").isEmpty:
            SwatchRow(shell: shell, items: node.items ?? [])
        case "swatches":
            LabeledContent(node.label ?? "") {
                // whole chips wrap to the next line; a squeezed HStack broke their words ("Origi-nal") in the inspector
                FlowLayout(spacing: 10) {
                    ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, s in
                        Button { shell.act(s.ref, "click") } label: {
                            HStack(spacing: 4) {
                                if s.on == true { Image(systemName: "checkmark").font(.caption.weight(.bold)) }
                                if let c = s.color.flatMap(Self.cssColor) { Circle().fill(c).frame(width: 9, height: 9) }
                                Text(s.label ?? "").lineLimit(1).fixedSize()
                            }
                        }
                        .buttonStyle(.bordered)
                        .tint(s.on == true ? .accentColor : nil)
                        .overlay(Capsule().strokeBorder(Color.accentColor, lineWidth: s.on == true ? 1.5 : 0))
                        .accessibilityAddTraits(s.on == true ? .isSelected : [])
                        .disabled(s.disabled == true)
                    }
                }
            }
        case "toggle":
            Toggle(isOn: Binding(get: { node.on == true }, set: { shell.act(node.ref, "check", $0) })) {
                if let l = node.label, !l.isEmpty { Text(l) } else { Text(node.text ?? "") }
                if let h = node.hint, !h.isEmpty { Text(h) } // the system draws it as the toggle's secondary line
            }
            .disabled(node.disabled == true)
        case "group":
            // a disclosure row (DisclosureGroup's own binding didn't fire from an accessibility press, so a plain button)
            Button { shell.act(node.ref, "open", !(node.on == true)) } label: {
                HStack {
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.bold)).foregroundStyle(.secondary)
                        .rotationEffect(.degrees(node.on == true ? 90 : 0))
                    Text(node.title ?? "")
                    Spacer()
                    if let h = node.hint, !h.isEmpty { Text(h).foregroundStyle(.secondary) }
                }
                .frame(minHeight: 44)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityValue(node.on == true ? shell.w("펼쳐짐", "Expanded") : shell.w("접힘", "Collapsed"))
            if node.on == true {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
            }
        case "dir":
            LabeledContent {
                Button(node.label ?? "") { shell.act(node.ref, "click") }
            } label: {
                Label(node.text ?? "", systemImage: "folder").lineLimit(1).truncationMode(.middle)
            }
        case "button":
            ActionButton(shell: shell, b: node)
        case "buttons":
            let items = node.items ?? []
            if node.key == "inline" {
                HStack(spacing: 8) {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, b in
                        Button { shell.act(b.ref, "click") } label: {
                            if let sym = ActionButton.symbol(b) { Label(b.label ?? "", systemImage: sym) } else { Text(b.label ?? "") }
                        }
                        .disabled(b.disabled == true)
                    }
                    Spacer(minLength: 0)
                }
            } else if (2...4).contains(items.count), items.allSatisfy({ ActionButton.symbol($0) != nil && ($0.label ?? "").count <= 8 }) {
                // iPhone: a row of icon tiles (이미지 · 직접 서명 · 글자·날짜) instead of a stack of wide buttons
                let tiles = type.isAccessibilitySize ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(spacing: 8))
                tiles {
                    ForEach(Array(items.enumerated()), id: \.offset) { _, b in
                        Button(role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") } label: {
                            VStack(spacing: 6) {
                                Image(systemName: ActionButton.symbol(b) ?? "circle").font(.system(size: 20))
                                Text(b.label ?? "").font(.footnote).lineLimit(1).minimumScaleFactor(0.8)
                            }
                            .frame(maxWidth: .infinity, minHeight: 58)
                        }
                        .buttonStyle(.bordered)
                        .disabled(b.disabled == true)
                    }
                }
            } else if items.count == 2, !type.isAccessibilitySize, items.allSatisfy({ ($0.label ?? "").count <= 6 }) {
                HStack { ForEach(Array(items.enumerated()), id: \.offset) { _, b in ActionButton(shell: shell, b: b) } }
            } else {
                // a row of the form each, as Settings lists actions
                ForEach(Array(items.enumerated()), id: \.offset) { _, b in ActionButton(shell: shell, b: b, row: true) }
            }
        case "assets":
            LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, a in AssetTile(shell: shell, a: a) }
            }
        case "keys":
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 5) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, k in
                    GridRow {
                        Text(k.label ?? "").font(.caption.monospaced()).padding(.horizontal, 5).padding(.vertical, 1)
                            .background(.quaternary, in: .rect(cornerRadius: 4))
                        Text(k.text ?? "").font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        case "input":
            if let l = node.label, !l.isEmpty {
                LabeledContent(l) {
                    HStack(spacing: 4) {
                        CommitField(shell: shell, ref: node.ref, value: node.value ?? "", prompt: node.text ?? "", multi: node.multi == true, kb: node.kb, label: node.label ?? "").fieldLook()
                        if let u = node.unit { Text(u).foregroundStyle(.secondary) }
                    }
                }
            } else {
                CommitField(shell: shell, ref: node.ref, value: node.value ?? "", prompt: node.text ?? "", multi: node.multi == true, kb: node.kb, label: node.label ?? "").fieldLook()
            }
        case "row":
            let items = node.items ?? []
            if items.count > 1, items.allSatisfy({ $0.t == "button" }) {
                // iPhone: the label over a row of buttons (side by side they squeeze to a letter a line)
                VStack(alignment: .leading, spacing: 8) {
                    Text(node.label ?? "").font(.subheadline).foregroundStyle(.secondary)
                    HStack(spacing: 8) { ForEach(Array(items.enumerated()), id: \.offset) { _, n in
                        Button { shell.act(n.ref, "click") } label: {
                            if let sym = ActionButton.symbol(n) { Label(n.label ?? "", systemImage: sym) } else { Text(n.label ?? "") }
                        }
                        .buttonStyle(.bordered).disabled(n.disabled == true)
                    } }
                }
            } else {
                LabeledContent {
                    VStack(alignment: .trailing, spacing: 6) {
                        ForEach(Array(items.enumerated()), id: \.offset) { _, n in NodeView(shell: shell, node: n) }
                    }
                } label: { Text(node.label ?? "") }
            }
        case "pad":
            SignaturePad(shell: shell, node: node)
        case "pages":
            PageGrid(shell: shell, items: node.items ?? [])
        case "seg":
            let items = node.items ?? []
            Picker("", selection: Binding(get: { items.firstIndex(where: { $0.on == true }) ?? -1 },
                                          set: { if items.indices.contains($0) { shell.act(items[$0].ref, "click") } })) {
                ForEach(Array(items.enumerated()), id: \.offset) { i, b in Text(b.label ?? "").tag(i) }
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            .fixedSize()
        case "chips":
            FlowLayout(spacing: 10) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, b in
                    Button { shell.act(b.ref, "click") } label: {
                        HStack(spacing: 4) {
                            if b.on == true { Image(systemName: "checkmark").font(.caption.weight(.bold)) }
                            Text(b.label ?? "")
                        }
                    }
                        .buttonStyle(.bordered)
                        .accessibilityAddTraits(b.on == true ? .isSelected : [])
                        .tint(b.on == true ? .accentColor : nil)
                        .disabled(b.disabled == true)
                }
            }
        case "image":
            HStack {
                Spacer(minLength: 0)
                Thumb(src: node.src)
                    .frame(maxWidth: min(node.num ?? 300, 440), maxHeight: min(node.max ?? 120, 220))
                Spacer(minLength: 0)
            }
            .padding(8)
            .background(.background.secondary, in: .rect(cornerRadius: 8))
        case "pre":
            ScrollView {
                Text(node.text ?? "").font(.caption.monospaced()).textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .frame(height: 300)
        case "list":
            ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, li in
                VStack(alignment: .leading, spacing: 3) {
                    Text(li.title ?? "").fontWeight(.medium)
                    if let t = li.text { Text(t).font(.callout).foregroundStyle(.secondary).italic() }
                }
                .opacity(li.hint != nil ? 0.7 : 1) // the page's "maybe" findings are lighter too
            }
        case "links":
            FlowLayout(spacing: 12, leading: true) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, l in
                    Button(l.label ?? "") { shell.act(l.ref, "click") }.buttonStyle(.borderless)
                }
            }
        case "link":
            Button(node.label ?? "") { shell.act(node.ref, "click") }.buttonStyle(.borderless)
        case "subhead":
            Text(node.text ?? "").font(.headline)
        case "radio":
            Button { shell.act(node.ref, "check", true) } label: {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: node.on == true ? "largecircle.fill.circle" : "circle")
                        .foregroundStyle(node.on == true ? AnyShapeStyle(.tint) : AnyShapeStyle(.secondary))
                    VStack(alignment: .leading, spacing: 2) {
                        Text(node.label ?? node.text ?? "")
                        if let h = node.hint, !h.isEmpty { Text(h).font(.callout).foregroundStyle(.secondary) }
                    }
                    Spacer(minLength: 0)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .disabled(node.disabled == true)
            .accessibilityAddTraits(node.on == true ? [.isSelected] : [])
        case "spacer":
            EmptyView()
        case "work":
            WorkRow(node: node)
        case "table":
            // the page's small grid (여러 개 만들기: column names, then one line per file)
            Grid(alignment: .leading, horizontalSpacing: 8, verticalSpacing: 6) {
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, tr in
                    GridRow {
                        ForEach(Array((tr.items ?? []).enumerated()), id: \.offset) { _, c in
                            switch c.t {
                            case "input":
                                CommitField(shell: shell, ref: c.ref, value: c.value ?? "", prompt: c.text ?? "", kb: c.kb, label: c.text ?? "").fieldLook()
                            case "button":
                                Button { shell.act(c.ref, "click") } label: { Image(systemName: Self.tableSymbol(c.label ?? "")).frame(minWidth: 44, minHeight: 44).contentShape(.rect) }
                                    .buttonStyle(.borderless)
                                    .help(c.label ?? "")
                                    .accessibilityLabel(c.label ?? "")
                                    .disabled(c.disabled == true)
                            default:
                                Text(c.text ?? "").font(.callout.monospacedDigit()).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        case "select":
            Picker(node.label ?? "", selection: Binding(get: { node.value ?? "" }, set: { shell.act(node.ref, "commit", $0) })) {
                ForEach(Array((node.options ?? []).enumerated()), id: \.offset) { _, o in Text(o.label ?? "").tag(o.value ?? "") }
            }
        default:
            VStack(alignment: .leading, spacing: 4) {
                Text(node.text ?? "")
                    .font(node.hint != nil ? .callout : .body)
                    .foregroundStyle(node.hint == "err" ? AnyShapeStyle(.red) : node.hint != nil ? AnyShapeStyle(.secondary) : AnyShapeStyle(.primary))
                    .fixedSize(horizontal: false, vertical: true)
                    .textSelection(.enabled) // an error, a fingerprint or a path can be copied
                ForEach(Array((node.items ?? []).enumerated()), id: \.offset) { _, l in
                    Button(l.label ?? "") { shell.act(l.ref, "click") }.buttonStyle(.borderless)
                }
            }
        }
    }

    static func tableSymbol(_ label: String) -> String {
        if label.contains("추가") || label.contains("Add") { return "plus.circle" }
        if label.contains("지우기") || label.contains("빼기") || label.contains("Remove") || label.contains("Delete") { return "minus.circle" }
        return "ellipsis.circle"
    }

    static func cssColor(_ s: String) -> Color? {
        let nums = s.split(whereSeparator: { !"0123456789.".contains($0) }).compactMap { Double($0) }
        guard nums.count >= 3 else { return nil }
        if nums.count >= 4, nums[3] == 0 { return nil }
        return Color(red: nums[0] / 255, green: nums[1] / 255, blue: nums[2] / 255)
    }
}

private struct FieldView: View {
    let shell: Shell
    let f: PanelNode
    var body: some View {
        HStack(spacing: 6) {
            Text(f.label ?? "").foregroundStyle(.secondary).frame(minWidth: 12, alignment: .leading)
            CommitField(shell: shell, ref: f.ref, value: f.value ?? "", prompt: "", kb: f.kb, label: f.label ?? "")
                .fieldLook()
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
            if let u = f.unit, !u.isEmpty { Text(u).font(.caption).foregroundStyle(.secondary) }
        }
    }
}

/// A text field that hands its value to the page on Return or when focus leaves, like the page's own `change`.
private struct CommitField: View {
    let shell: Shell
    let ref: String?
    let value: String
    let prompt: String
    var multi = false
    /// what the page's field is for (PanelNode.kb): a password is typed into a secure field
    var kb: String? = nil
    /// for VoiceOver: the field's title, which is drawn beside it
    var label = ""
    @State private var text = ""
    @FocusState private var focused: Bool
    @Environment(\.dialogSubmit) private var submit

    @ViewBuilder private var field: some View {
        if kb == "password" {
            SecureField("", text: $text, prompt: prompt.isEmpty ? nil : Text(prompt))
                .textContentType(.password)
        } else {
            TextField("", text: $text, prompt: prompt.isEmpty ? nil : Text(prompt), axis: multi ? .vertical : .horizontal)
                .lineLimit(multi ? 2...5 : 1...1)
                .keyboardType(Self.keyboard(kb))
                .autocorrectionDisabled(kb != nil)
                .textInputAutocapitalization(kb != nil ? .never : nil)
        }
    }

    /// 쪽 범위 ("1-3, 5") is a numeric field too, so "numeric" keeps the punctuation (and a Return key)
    private static func keyboard(_ kb: String?) -> UIKeyboardType {
        switch kb {
        case "decimal": .decimalPad
        case "numeric", "number": .numbersAndPunctuation
        case "email": .emailAddress
        case "tel": .phonePad
        case "url": .URL
        default: .default
        }
    }

    var body: some View {
        field
            .labelsHidden()
            .accessibilityLabel(label.isEmpty ? prompt : label)
            .focused($focused)
            .onAppear { text = value }
            .onChange(of: value) { _, v in if !focused { text = v } }
            .onChange(of: text) { _, v in if submit != nil, v != value { shell.act(ref, "input", v) } }
            .onSubmit { if let submit { submit() } else { shell.act(ref, "commit", text) } }
            .onChange(of: focused) { _, f in if submit == nil, !f, text != value { shell.act(ref, "commit", text) } }
            // the number pads have no Return key
            .toolbar {
                if focused, kb == "decimal" || kb == "tel" {
                    ToolbarItemGroup(placement: .keyboard) {
                        Spacer()
                        Button(shell.w("완료", "Done")) { focused = false }.fontWeight(.semibold)
                    }
                }
            }
    }
}

/// Work under way (찾아서 가리기 reading pages): the page being read, what is happening, how far it is.
private struct WorkRow: View {
    let node: PanelNode
    var body: some View {
        HStack(spacing: 14) {
            if node.src != nil {
                Thumb(src: node.src).frame(width: 44, height: 58).background(Color.white).clipShape(.rect(cornerRadius: 3))
                    .shadow(color: .black.opacity(0.18), radius: 2, y: 1).accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 6) {
                Text(node.text ?? "")
                if let n = node.num { ProgressView(value: Swift.min(1, Swift.max(0, n))) } else { ProgressView().controlSize(.small) }
                if let h = node.hint { Text(h).font(.callout).foregroundStyle(.secondary).monospacedDigit() }
            }
        }
        .accessibilityElement(children: .combine)
    }
}

private struct SliderRow: View {
    let shell: Shell
    let node: PanelNode
    @State private var v: Double = 0
    @State private var editing = false

    var body: some View {
        LabeledContent(node.label ?? "") {
            HStack {
                Slider(value: $v, in: (node.min ?? 0)...(node.max ?? 100), step: node.step ?? 1) { e in
                    editing = e
                    shell.act(node.ref, e ? "begin" : "commit", e ? nil : String(Int(v)))
                }
                .onChange(of: v) { _, nv in
                    if editing { shell.act(node.ref, "input", String(Int(nv))); return }
                    // the arrow keys and VoiceOver change it without a drag: one whole change, one undo step
                    guard nv != node.num ?? 0 else { return }
                    shell.act(node.ref, "begin"); shell.act(node.ref, "commit", String(Int(nv)))
                }
                .accessibilityLabel(node.label ?? "")
                .accessibilityValue(node.value ?? "")
                // "100%" is wider than 44 pt in larger type: never narrower than its value, never wrapped
                Text(node.value ?? "").monospacedDigit().foregroundStyle(.secondary).lineLimit(1).fixedSize()
                    .frame(minWidth: 44, alignment: .trailing)
                    .accessibilityHidden(true) // the slider says it
            }
        }
        .onAppear { v = node.num ?? 0 }
        .onChange(of: node.num) { _, n in if !editing { v = n ?? 0 } }
    }
}

/// a form's icon keeps the accent colour in a destructive row: make it the row's red
private struct RowLabel: LabelStyle {
    let red: Bool
    func makeBody(configuration: Configuration) -> some View {
        Label { configuration.title } icon: { if red { configuration.icon.foregroundStyle(.red) } else { configuration.icon } }
    }
}

struct ActionButton: View {
    let shell: Shell
    let b: PanelNode
    var row = false
    var body: some View {
        if row, b.primary != true {
            Button(role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") } label: {
                HStack {
                    if let sym = Self.symbol(b) { Label(b.label ?? "", systemImage: sym).labelStyle(RowLabel(red: b.danger == true)) } else { Text(b.label ?? "") }
                    Spacer(minLength: 0)
                    if b.on == true { Image(systemName: "checkmark").fontWeight(.semibold) }
                }
                .contentShape(.rect)
            }
            .accessibilityAddTraits(b.on == true ? .isSelected : [])
            .disabled(b.disabled == true)
        } else { pill }
    }

    private var pill: some View {
        Button(role: b.danger == true ? .destructive : nil) { shell.act(b.ref, "click") } label: {
            Group {
                if let sym = Self.symbol(b) { Label(b.label ?? "", systemImage: sym) } else { Text(b.label ?? "") }
            }
            .frame(maxWidth: .infinity)
        }
        .buttonStyle(.bordered)
        .controlSize(.large)
        .tint(b.on == true ? .accentColor : (b.danger == true ? .red : nil))
        .accessibilityAddTraits(b.on == true ? .isSelected : [])
        .disabled(b.disabled == true)
    }

    /// The page's buttons carry SVG icons; the frame picks the nearest SF Symbol from the button's id or label.
    static func symbol(_ b: PanelNode) -> String? {
        let key = (b.key ?? "") + " " + (b.label ?? "")
        let map: [(String, String)] = [
            ("pg-add-pdf", "doc.badge.plus"), ("pg-add-img", "photo.badge.plus"),
            ("mp-cover-box", "rectangle.fill"), ("mp-find", "text.magnifyingglass"), ("mp-kit", "person.text.rectangle"),
            ("mp-pages-open", "square.grid.2x2"), ("mp-pages-add-pdf", "doc.badge.plus"), ("mp-pages-add-img", "photo.badge.plus"),
            ("mp-presend", "checkmark.shield"), ("mp-hidden", "eye"), ("mp-verify", "checkmark.seal"),
            ("mp-slot-sign", "signature"), ("mp-slot-check", "checkmark.square"), ("mp-slot-photo", "camera"), ("mp-kiosk", "person.2.wave.2"),
            // scanning paper (the camera, Continuity Camera): any button whose id says scan, or that says 스캔
            ("-scan", "doc.viewfinder"), ("스캔", "doc.viewfinder"), ("Scan", "doc.viewfinder"),
            ("f-ganin", "seal"), ("복제", "plus.square.on.square"), ("Duplicate", "plus.square.on.square"),
            ("가운데", "scope"), ("Center", "scope"), ("모든 쪽", "square.stack.3d.up"), ("every page", "square.stack.3d.up"),
            ("옮기기", "arrow.right.doc.on.clipboard"), ("Move", "arrow.right.doc.on.clipboard"), ("간인", "seal"),
            ("지우기", "trash"), ("삭제", "trash"), ("Remove", "trash"), ("Delete", "trash"),
            ("이미지", "photo"), ("Image", "photo"), ("직접 서명", "signature"), ("Draw", "signature"), ("글자", "textformat"), ("Text", "textformat"),
        ]
        return map.first(where: { key.contains($0.0) })?.1 // none rather than a made-up one
    }
}

private struct AssetTile: View {
    let shell: Shell
    let a: PanelNode
    var body: some View {
        Button { shell.act(a.ref, "click") } label: {
            VStack(alignment: .leading, spacing: 6) {
                Thumb(src: a.src)
                    .frame(maxWidth: .infinity).frame(height: 64)
                    .padding(6)
                    .background(.background.secondary, in: .rect(cornerRadius: 8))
                HStack(spacing: 4) {
                    Text(a.label ?? "").lineLimit(1)
                    Spacer(minLength: 0)
                    Text(a.meta ?? "").font(.caption2).foregroundStyle(.secondary)
                        .padding(.horizontal, 5).padding(.vertical, 1)
                        .background(.quaternary, in: .capsule)
                }
                .font(.callout)
            }
            .padding(6)
            .contentShape(.rect(cornerRadius: 10))
            .contentShape(.hoverEffect, .rect(cornerRadius: 10))
            .hoverEffect(.lift)
        }
        .buttonStyle(.plain)
        .contextMenu {
            Button(shell.w("문서에 놓기", "Place on the document")) { shell.act(a.ref, "click") }
            if a.alt != nil { Button(a.altLabel ?? shell.w("보관함에서 빼기", "Remove from the Library"), role: .destructive) { shell.act(a.alt, "click") } }
        }
    }
}

struct Thumb: View {
    let src: String?
    var body: some View {
        if let src, let comma = src.firstIndex(of: ","), let data = Data(base64Encoded: String(src[src.index(after: comma)...])),
           let img = UIImage(data: data) {
            Image(uiImage: img).resizable().scaledToFit() // PNG/JPEG thumbnails (UIImage reads no SVG: see Thumb.svg)
        } else if let src, src.hasPrefix("data:image/svg") {
            Image(systemName: "seal").resizable().scaledToFit().foregroundStyle(.tint).padding(6) // inline SVG icons
        } else {
            RoundedRectangle(cornerRadius: 6).fill(.quaternary)
        }
    }
}

/// Return in a mirrored dialog's text field: press the dialog's default button. Compared by dialog, not by closure
/// (a closure in the environment can't be compared, so every update would invalidate the fields that read it); the
/// closure reads the live dialog when it runs.
struct DialogSubmit: Equatable {
    let dialog: String
    let run: () -> Void
    func callAsFunction() { run() }
    static func == (a: Self, b: Self) -> Bool { a.dialog == b.dialog }
}

extension EnvironmentValues {
    /// Set inside a mirrored dialog: text fields hand every keystroke to the page and Return presses the dialog's
    /// default button, as in the page's own form.
    @Entry var dialogSubmit: DialogSubmit? = nil
}

/// The page's colour swatches without a label of their own (the row around them has it).
private struct SwatchRow: View {
    let shell: Shell
    let items: [PanelNode]
    var body: some View {
        FlowLayout(spacing: 10) {
            ForEach(Array(items.enumerated()), id: \.offset) { _, s in
                Button { shell.act(s.ref, "click") } label: {
                    HStack(spacing: 4) {
                        if s.on == true { Image(systemName: "checkmark").font(.caption.weight(.bold)) }
                        if let c = s.color.flatMap(NodeView.cssColor) { Circle().fill(c).frame(width: 9, height: 9) }
                        if let l = s.label, !l.isEmpty { Text(l).lineLimit(1).fixedSize() }
                    }
                }
                .buttonStyle(.bordered)
                .overlay(Capsule().strokeBorder(Color.accentColor, lineWidth: s.on == true ? 1.5 : 0))
                .accessibilityLabel(s.label ?? "")
                .accessibilityAddTraits(s.on == true ? .isSelected : [])
                .disabled(s.disabled == true)
                .help(s.label ?? "")
            }
        }
    }
}

/// Chips that wrap onto the next line, like the page's `flex-wrap` rows.
struct FlowLayout: Layout {
    var spacing: CGFloat = 6
    var leading = true // iPhone: chips start at the left, under their label
    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(width: proposal.width ?? .infinity, subviews)
        return CGSize(width: rows.map(\.width).max() ?? 0, height: rows.last.map { $0.y + $0.height } ?? 0)
    }
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for row in arrange(width: bounds.width, subviews) {
            var x = leading ? bounds.minX : bounds.maxX - row.width // trailing by default: chips sit on the right of a LabeledContent
            for i in row.items {
                let sz = subviews[i].sizeThatFits(.unspecified)
                subviews[i].place(at: CGPoint(x: x, y: bounds.minY + row.y), proposal: .init(sz))
                x += sz.width + spacing
            }
        }
    }
    private struct Row { var items: [Int] = []; var width: CGFloat = 0; var y: CGFloat = 0; var height: CGFloat = 0 }
    private func arrange(width: CGFloat, _ subviews: Subviews) -> [Row] {
        var rows: [Row] = [Row()]
        for i in subviews.indices {
            let sz = subviews[i].sizeThatFits(.unspecified)
            if !rows[rows.count - 1].items.isEmpty, rows[rows.count - 1].width + spacing + sz.width > width {
                let last = rows[rows.count - 1]
                rows.append(Row(y: last.y + last.height + spacing))
            }
            var r = rows[rows.count - 1]
            r.width += (r.items.isEmpty ? 0 : spacing) + sz.width
            r.height = max(r.height, sz.height)
            r.items.append(i)
            rows[rows.count - 1] = r
        }
        return rows
    }
}

extension View {
    /// An iOS text field inside a Form row: a filled rounded box (the system's inset look), not the bordered macOS one.
    func fieldLook() -> some View {
        textFieldStyle(.plain)
            .padding(.horizontal, 10).padding(.vertical, 7)
            .background(Color(.tertiarySystemFill), in: .rect(cornerRadius: 9))
    }
}
