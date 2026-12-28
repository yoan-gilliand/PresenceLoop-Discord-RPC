import SwiftUI
import UniformTypeIdentifiers

// On the left the statuses, each with a switch. In the middle the selected one the way Discord shows it. On the
// right everything that can be set, with its present value. Clicking there or on a part of the card opens a
// bubble about it, and changes go to Discord by themselves. Same layout as on Windows.
//
// Every gap and size comes from the Fibonacci sequence: 3 5 8 13 21 34 55 89 144 233 377 610 987.
let sideWidth: CGFloat = 233
let cardWidth: CGFloat = 377
let bubbleWidth: CGFloat = 290

extension Color {
    init(rgb: Int) {
        self.init(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255)
    }
    static func dynamic(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { a in
            NSColor(Color(rgb: a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light))
        })
    }
    static let page = dynamic(0xEDEDED, 0x161616)
    static let side = dynamic(0xE2E2E2, 0x0F0F0F)
    static let panel = dynamic(0xFAFAFA, 0x202020)
    static let card = dynamic(0xEFEFEF, 0x2C2C2C)
    static let hover = dynamic(0xD6D6D6, 0x3A3A3A)
    static let edge = dynamic(0xA8A8A8, 0x5A5A5A)
    static let ink = dynamic(0x161616, 0xF2F2F2)
    static let dim = dynamic(0x595959, 0xB0B0B0)
    static let wait = Color(rgb: 0xD9A021)
    static let bad = Color(rgb: 0xE0525E)
}

/// The accent colour, plus a version of it that reads well as text.
struct Accent {
    let rgb: Int
    var fill: Color { Color(rgb: rgb) }
    var ink: Color {
        let part = { (f: (Int) -> Int) in (0...2).reduce(0) { $0 | f(rgb >> ($1 * 8) & 255) << ($1 * 8) } }
        return .dynamic(part { $0 * 9 / 20 }, part { $0 + (255 - $0) / 4 })
    }
    static var now: Accent {
        let c = Core.shared
        return Accent(rgb: c.options.accentColours[c.s.settings[Setting.accent.rawValue]])
    }
}

/// When a status shows: on, in turn or off.
var modes: [(name: String, about: String)] {
    [(t("On"), t("On Discord, next to the others that are on.")), (t("In turn"), t("One card, shared with the others in turn.")), (t("Off"), t("Not on Discord. Edit it in peace."))]
}

/// Covers everything when there is an update, until the user installs it or says "Later".
struct UpdatePage: View {
    let title: String
    let busy: Bool
    var body: some View {
        VStack(spacing: 8) {
            Text(title).font(.system(size: 21, weight: .semibold))
            Text(t("It takes a few seconds. Your statuses stay as they are.")).foregroundStyle(Color.dim).padding(.bottom, 21)
            if !busy { Button(t("Update now")) { Updates.shared.install() }.buttonStyle(Soft(fill: .ink, ink: .page, wide: true)).keyboardShortcut(.defaultAction) }
            if !busy { Button(t("Later")) { Updates.shared.later = true }.buttonStyle(Soft(wide: true)).keyboardShortcut(.cancelAction) }
        }
        .frame(width: 377).padding(.horizontal, 58).frame(width: 987, height: 610).background(Color.page)
    }
}
struct RootView: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var updates = Updates.shared
    var body: some View {
        HStack(spacing: 0) {
            Sidebar().frame(width: sideWidth).background(Color.side)
            Group {
                if core.settings { SettingsPage() } else { ProfilePage() }
            }
            .frame(width: 754, height: 610)
        }
        .frame(width: 987, height: 610)
        .background(Color.page)
        .overlay { if core.bubble == nil, let v = updates.asking { UpdatePage(title: v, busy: updates.state == .downloading) } }
        .foregroundStyle(Color.ink)
        .font(.system(size: 13))
        .tint(Accent.now.fill)
        .onDrop(of: [.fileURL], isTargeted: nil) { items in
            for i in items {
                _ = i.loadObject(ofClass: URL.self) { u, _ in
                    if let u { DispatchQueue.main.async { core.importFiles([u]) } }
                }
            }
            return true
        }
    }
}

// MARK: The list of statuses

struct Sidebar: View {
    @ObservedObject var core = Core.shared
    @State private var hovered: Int?

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            List {
                ForEach(core.s.rows) { row in
                    RowView(row: row, selected: core.index(row.id) == core.s.selected, hovered: hovered == row.id)
                        .onHover { inside in hovered = inside ? row.id : (hovered == row.id ? nil : hovered) }
                        .contextMenu { menu(row) }
                        .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: 3, trailing: 0))
                        .listRowSeparator(.hidden)
                        .listRowBackground(Color.clear)
                }
                .onMove { from, to in
                    if let f = from.first { core.act("move", f * 1000 + to) }
                }
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .environment(\.defaultMinListRowHeight, 59)
            .padding(.horizontal, -8) // the list adds its own margin
            Button { core.newStatus() } label: {
                HStack(spacing: 13) {
                    Image(systemName: "plus")
                    Text(t("New status"))
                    Spacer()
                }
                .foregroundStyle(Color.dim).padding(.horizontal, 13).frame(height: 42).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            StatusCard()
        }
        .padding(.horizontal, 13).padding(.top, 21).padding(.bottom, 13)
    }
    @ViewBuilder func menu(_ row: Row) -> some View {
        if let i = core.index(row.id) {
            Picker("", selection: Binding(get: { row.mode }, set: { core.act("mode", i * 10 + $0) })) {
                ForEach(0..<3, id: \.self) { Text(modes[$0].name).tag($0) }
            }
            .pickerStyle(.inline).labelsHidden()
            Button(t("Show only this one")) { core.act("only", i) }
            Divider()
            Button(t("Rename")) { core.select(row.id); core.rename() }
            Button(t("Duplicate")) { core.select(row.id); core.act("duplicate") }
            Button(t("Move up")) { core.act("move", i * 1000 + i - 1) }.disabled(i == 0)
            Button(t("Move down")) { core.act("move", i * 1000 + i + 2) }.disabled(i + 1 >= core.s.rows.count)
            Button(t("Export...")) { core.select(row.id); core.export() }
            Divider()
            Button(t("Delete")) { core.select(row.id); core.deleteSelected() }
        }
    }
}

struct RowView: View {
    @ObservedObject var core = Core.shared
    let row: Row
    let selected, hovered: Bool
    var body: some View {
        VStack(spacing: 3) {
            HStack(spacing: 11) {
                Picture(app: row.app, key: row.image, plus: false).frame(width: 42, height: 42)
                    .overlay { if row.image.isEmpty { Text(row.title.prefix(1).uppercased()).fontWeight(.semibold).foregroundStyle(Color.dim) } }
                    .clipShape(RoundedRectangle(cornerRadius: 8))
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.title).fontWeight(selected ? .semibold : .regular).lineLimit(1)
                    Text(row.sub).font(.system(size: 11)).foregroundStyle(row.live ? Accent.now.ink : Color.dim).lineLimit(1)
                }
                Spacer(minLength: 0)
                Toggle(row.title, isOn: Binding(get: { row.on }, set: { _ in if let i = core.index(row.id) { core.act("flip", i) } }))
                    .toggleStyle(.switch).controlSize(.small).labelsHidden()
            }
            if row.live && row.turn && core.s.turn >= 0 && core.bubble == nil { Bar(value: core.s.turn, fill: Accent.now.fill) }
        }
        .padding(.horizontal, 8).frame(height: 59)
        .background(selected ? Color.dynamic(0xFAFAFA, 0x262626) : hovered ? Color.dynamic(0xEFEFEF, 0x1C1C1C) : .clear, in: RoundedRectangle(cornerRadius: 13))
        .contentShape(Rectangle())
        .onTapGesture { core.select(row.id) }
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { core.select(row.id) }
    }
}

/// Discord as a whole, at the bottom of the sidebar.
struct StatusCard: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var updates = Updates.shared
    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Circle().fill([Color.edge, Accent.now.fill, .wait, .bad][core.s.tone]).frame(width: 8, height: 8)
                Text(core.s.status).font(.system(size: 11)).lineLimit(1)
            }
            .frame(height: 21)
            HStack(spacing: 8) {
                Button(core.s.on ? t("Pause") : t("Resume")) { core.act("on", core.s.on ? 0 : 1) }
                    .buttonStyle(Soft(fill: core.s.on ? .card : .ink, ink: core.s.on ? .ink : .page, wide: true))
                if !core.settings {
                    Button { core.open(nil); core.settings = true } label: { Image(systemName: "slider.horizontal.3").frame(width: 34, height: 34).contentShape(Rectangle()) }
                        .buttonStyle(.plain).accessibilityLabel(t("Settings")).help(t("Settings"))
                }
            }
            // An update stays in sight until it is installed.
            if let l = updates.label { Button(l) { updates.install() }.buttonStyle(Soft(fill: .ink, ink: .page, wide: true)) }
        }
        .padding(13)
        .background(Color.dynamic(0xFAFAFA, 0x1C1C1C), in: RoundedRectangle(cornerRadius: 13))
    }
}

/// Next to the card: when the status shows, and everything that can be set about it.
struct Overview: View {
    @ObservedObject var core = Core.shared
    @State private var text = ""
    @FocusState private var focus: Bool
    let bubbles: [Bubble] = [.verb, .big, .small, .timer, .buttons, .when, .more]

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            Text(core.s.rows[core.s.selected].title).font(.system(size: 17, weight: .semibold)).lineLimit(1).padding(.horizontal, 13).frame(height: 29)
            VStack(alignment: .leading, spacing: 5) {
                HStack(spacing: 2) {
                    ForEach(0..<3, id: \.self) { m in
                        let on = core.s.mode == m
                        Button { core.act("mode", core.s.selected * 10 + m) } label: {
                            Text(modes[m].name).lineLimit(1).frame(maxWidth: .infinity).frame(height: 34)
                                .foregroundStyle(on ? Color.page : .ink).background(on ? Color.ink : .clear, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
                        }
                        .buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
                    }
                }
                Text(modes[core.s.mode].about).font(.system(size: 11)).foregroundStyle(Color.dim).lineLimit(2).padding(.horizontal, 5)
                    .frame(height: 28, alignment: .topLeading)
                if core.s.mode == 1 {
                    every.padding(.horizontal, 5)
                    Toggle(isOn: Binding(get: { core.isOn(.shuffle) }, set: { _ in core.flip(.shuffle) })) { HStack { Text(t("Random order")); Spacer() } }
                        .toggleStyle(.switch).padding(.horizontal, 5).frame(height: 34)
                }
            }
            .padding(8).background(Color.panel, in: RoundedRectangle(cornerRadius: 13))
            VStack(spacing: 0) {
                ForEach(Array(zip(bubbles.indices, bubbles)), id: \.0) { i, b in Line(setup: core.s.overview[i]) { core.open(b) } }
            }
            .padding(8).background(Color.panel, in: RoundedRectangle(cornerRadius: 13))
        }
        .frame(width: bubbleWidth)
    }
    struct Line: View {
        let setup: Setup
        let action: () -> Void
        @State private var hovered = false
        var body: some View {
            Button(action: action) {
                HStack(spacing: 8) {
                    Text(setup.label).lineLimit(1).layoutPriority(1)
                    Spacer(minLength: 5)
                    if setup.value.isEmpty {
                        Image(systemName: "chevron.right").font(.system(size: 11, weight: .semibold)).foregroundStyle(Color.dim).padding(.trailing, 5)
                    } else {
                        Text(setup.value).lineLimit(1).padding(.horizontal, 8).frame(height: 28).background(hovered ? Color.hover : .card, in: RoundedRectangle(cornerRadius: 5))
                    }
                }
                .padding(.horizontal, 5).frame(height: 36).background(hovered ? Color.card : .clear, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
            }
            .buttonStyle(.plain).onHover { hovered = $0 }
        }
    }
    var every: some View {
        HStack(spacing: 0) {
            step("minus", t("Less time"), 0)
            TextField(t("Time for each"), text: $text)
                .textFieldStyle(.plain).multilineTextAlignment(.center).focused($focus)
                .onAppear { show() }
                .onChange(of: core.s.every) { _ in show() }
                .onChange(of: core.s.settings[Setting.language.rawValue]) { _ in show() }
                .onChange(of: focus) { on in
                    if on { text = core.s.every } else { core.act("every", 0, text); show() }
                }
                .onSubmit { focus = false }
            step("plus", t("More time"), 1)
        }
        .background(Color.card, in: RoundedRectangle(cornerRadius: 8))
    }
    private func show() { if !focus { text = t("{0} each", core.s.every) } }
    private func step(_ icon: String, _ label: String, _ up: Int) -> some View {
        Button { core.act("everystep", up) } label: { Image(systemName: icon).frame(width: 34, height: 34).contentShape(Rectangle()) }
            .buttonStyle(.plain).accessibilityLabel(label)
    }
}

// MARK: Building blocks

struct Bar: View {
    let value: Double
    var fill = Color.ink
    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.edge)
                Capsule().fill(fill).frame(width: g.size.width * min(1, max(0, value)))
            }
        }
        .frame(height: 3)
    }
}
/// A picture filling its frame, or what to show in its place.
struct Picture: View {
    @ObservedObject var pictures = Pictures.shared
    let app, key: String
    var plus = true
    var body: some View {
        Color.clear.overlay {
            switch pictures.find(app, key) {
            case .ready(let i): Image(nsImage: i).resizable().interpolation(.high).scaledToFill()
            case .loading: Color.hover
            case .failed:
                ZStack {
                    Color.hover
                    if key.isEmpty {
                        if plus { Image(systemName: "plus") }
                    } else {
                        Text((key.split(separator: "/").last ?? "").prefix { $0 != "?" }).font(.system(size: 10)).lineLimit(1).padding(3)
                    }
                }
            }
        }
        .clipped()
    }
}
/// A button with a visible background.
struct Soft: ButtonStyle {
    var fill = Color.card
    var ink = Color.ink
    var wide = false
    func makeBody(configuration c: Configuration) -> some View {
        c.label.lineLimit(1).padding(.horizontal, 13).frame(maxWidth: wide ? .infinity : nil).frame(height: 34)
            .foregroundStyle(ink).background(fill, in: RoundedRectangle(cornerRadius: 8))
            .opacity(c.isPressed ? 0.7 : 1).contentShape(Rectangle())
    }
}
/// Bubbles are light in both themes, which sets them apart.
enum Paper {
    static let back = Color(rgb: 0xF6F6F6), box = Color(rgb: 0xE6E6E6), ink = Color(rgb: 0x161616), dim = Color(rgb: 0x595959)
    static let button = Soft(fill: box, ink: ink, wide: true)
}
struct PaperField: View {
    @ObservedObject var core = Core.shared
    let hint: String
    let field: Field
    @FocusState private var focus: Bool
    init(_ hint: String, _ field: Field) { (self.hint, self.field) = (hint, field) }
    var body: some View {
        TextField(hint, text: Binding(get: { core.field(field) }, set: { core.set(field, $0) }))
            .textFieldStyle(.plain).focused($focus).padding(.horizontal, 11).frame(height: 34)
            .background(.white, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(focus ? Paper.ink : Color(rgb: 0x8A8A8A), lineWidth: focus ? 1.6 : 1))
            .onSubmit { core.apply() }
            .onChange(of: focus) { if $0 && [.largeKey, .smallKey, .largeUrl, .smallUrl, .detailsUrl, .stateUrl, .b1Url, .b2Url, .appId].contains(field) { selectAllSoon() } }
    }
}
/// A link is replaced as a whole. Waits for the click that brought the focus, which still moves the cursor.
func selectAllSoon() {
    DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { NSApp.sendAction(#selector(NSText.selectAll(_:)), to: nil, from: nil) }
}

// MARK: The profile

struct ProfilePage: View {
    @ObservedObject var core = Core.shared

    var buttons: [String] { core.s.view.buttons }
    /// Height, in the window, of what the bubble points at.
    func target(_ b: Bubble) -> CGFloat {
        switch b {
        case .banner: return 97
        case .verb: return 194
        case .big: return 270
        case .small: return 312
        case .line(let n): return 228 + CGFloat(n) * 27
        case .timer: return 229 + CGFloat(core.s.lines.count) * 27
        case .buttons: return 363
        case .when, .more: return 0 // about the status as a whole
        }
    }
    var body: some View {
        ZStack(alignment: .topLeading) {
            Color.page.contentShape(Rectangle()).onTapGesture { core.open(nil) }
            ProfileCard().frame(width: cardWidth, height: 568).offset(x: 34, y: 21)
            if let b = core.bubble {
                BubbleView(kind: b, target: target(b)).offset(x: 421, y: 0)
            } else {
                Overview().offset(x: 432, y: 21)
            }
        }
    }
}

/// The user's own banner once they asked for it, otherwise a soft blur of the profile picture.
struct Banner: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var pictures = Pictures.shared
    var body: some View {
        let own = core.s.globals[Global.banner.rawValue].trimmingCharacters(in: .whitespaces)
        Color.hover.overlay {
            if own.hasPrefix("#"), let n = Int(own.dropFirst(), radix: 16) {
                Color(rgb: n)
            } else if case .ready(let i) = pictures.find("", own) {
                Image(nsImage: i).resizable().interpolation(.high).scaledToFill()
            } else if case .ready(let i) = pictures.find("", core.s.avatar) {
                Image(nsImage: i).resizable().scaledToFill().blur(radius: 34).opacity(0.7)
            }
        }
    }
}

struct ProfileCard: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var pictures = Pictures.shared
    @State private var overBanner = false
    var body: some View {
        let s = core.s
        VStack(alignment: .leading, spacing: 0) {
            Button { core.open(.banner) } label: {
                Banner().frame(width: cardWidth, height: 89).clipped()
                    .overlay(alignment: .topTrailing) {
                        if overBanner || core.bubble == .banner {
                            Image(systemName: "pencil").frame(width: 28, height: 28).background(Color.page, in: Circle()).padding(12)
                        }
                    }
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain).onHover { overBanner = $0 }.accessibilityLabel(t("Your banner"))
            HStack(alignment: .top, spacing: 21) {
                ZStack {
                    Circle().fill(Color.card)
                    if case .ready(let i) = pictures.find("", s.avatar) {
                        Image(nsImage: i).resizable().scaledToFill()
                    } else {
                        Text(s.user.isEmpty ? "?" : s.user.prefix(1).uppercased()).font(.system(size: 21, weight: .semibold))
                    }
                }
                .frame(width: 76, height: 76).clipShape(Circle()).padding(5).background(Color.panel, in: Circle())
                .overlay {
                    if case .ready(let i) = pictures.find("", s.ornament) { Image(nsImage: i).resizable().scaledToFit().frame(width: 92, height: 92).allowsHitTesting(false) }
                }
                .offset(y: -39)
                VStack(alignment: .leading, spacing: 3) {
                    Text(s.user.isEmpty ? t("Your profile") : s.user).font(.system(size: 17, weight: .semibold)).lineLimit(1)
                    Text(s.user.isEmpty ? t("Open Discord to see it here") : s.username).font(.system(size: 11)).foregroundStyle(Color.dim).lineLimit(1)
                }
                .padding(.top, 8)
            }
            .padding(.leading, 16).frame(height: 63, alignment: .top)
            VStack(alignment: .leading, spacing: 13) {
                Activity()
                ForEach(s.problems, id: \.self) { w in
                    HStack(alignment: .top, spacing: 10) {
                        Capsule().fill(Color.wait).frame(width: 3)
                        Text(w).font(.system(size: 11)).fixedSize(horizontal: false, vertical: true)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
            .padding(.horizontal, 13)
            Spacer(minLength: 0)
            Text(t("Click your card to type on it.")).font(.system(size: 11)).foregroundStyle(Color.dim).frame(maxWidth: .infinity).padding(.bottom, 18)
        }
        .background(Color.panel).clipShape(RoundedRectangle(cornerRadius: 13))
    }
}

/// The activity card. Everything on it can be clicked.
struct Activity: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var pictures = Pictures.shared
    @FocusState private var line: Int?

    func lit(_ b: Bubble) -> Color { core.bubble == b ? .hover : .clear }
    var body: some View {
        let v = core.s.view
        VStack(alignment: .leading, spacing: 8) {
            Button { core.open(.verb) } label: {
                Text(t(core.options.types[v.kind]) + (v.kind == 0 ? "" : " " + (v.name.isEmpty ? core.s.appName : v.name))).fontWeight(.semibold).lineLimit(1)
                    .padding(.horizontal, 5).frame(maxWidth: .infinity, alignment: .leading).frame(height: 26)
                    .background(lit(.verb), in: RoundedRectangle(cornerRadius: 5)).contentShape(Rectangle())
            }
            .buttonStyle(.plain).padding(.horizontal, -5)
            HStack(alignment: .top, spacing: 8) {
                ZStack(alignment: .bottomTrailing) {
                    Button { core.open(.big) } label: {
                        // Without a picture, Discord shows the application's icon.
                        Picture(app: core.s.app, key: core.field(.largeKey).isEmpty ? Pictures.shared.icon(core.s.app) : core.field(.largeKey)).frame(width: 110, height: 110).clipShape(RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(core.bubble == .big ? Color.ink : .clear, lineWidth: 3)).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityLabel(t("Picture"))
                    Button { core.open(.small) } label: {
                        Picture(app: core.s.app, key: core.field(.smallKey)).frame(width: 34, height: 34).clipShape(Circle())
                            .padding(4).background(core.bubble == .small ? Color.ink : .card, in: Circle()).contentShape(Circle())
                    }
                    .buttonStyle(.plain).offset(x: 8, y: 8).accessibilityLabel(t("Small picture"))
                }
                .padding(.trailing, 5)
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(core.s.lines.enumerated()), id: \.element) { i, _ in edit(i) }
                    Button { core.open(.timer) } label: {
                        TimerLine().padding(.horizontal, 5).frame(maxWidth: .infinity, alignment: .leading).frame(height: 27)
                            .background(lit(.timer), in: RoundedRectangle(cornerRadius: 5)).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
            VStack(spacing: 8) {
                if v.buttons.isEmpty {
                    Button(t("+ add a button")) { core.open(.buttons) }.buttonStyle(Soft(fill: .hover, ink: .dim, wide: true))
                }
                ForEach(v.buttons.indices, id: \.self) { i in
                    Button(v.buttons[i]) { core.open(.buttons) }.buttonStyle(Soft(fill: .hover, wide: true))
                }
            }
            .padding(.top, 13)
        }
        .padding(13).padding(.top, -5)
        .background(Color.card, in: RoundedRectangle(cornerRadius: 8))
        .onChange(of: line) { if let n = $0 { core.open(.line(n)) } }
        .onChange(of: core.bubble) { b in
            if case .line(let n)? = b { line = n } else { line = nil }
        }
    }
    /// A line of the card. Live text shows its value until it is being edited.
    @ViewBuilder func edit(_ i: Int) -> some View {
        let f = Field(rawValue: core.s.lines[i])!
        let v = core.s.view
        let shown = f == .name ? v.name : f == .details ? v.details : f == .state ? v.state + (v.state.isEmpty || v.party.isEmpty ? "" : " " + v.party) : v.largeText
        let raw = core.field(f)
        let live = core.bubble != .line(i) && !raw.isEmpty && !shown.isEmpty && shown != raw
        ZStack(alignment: .leading) {
            TextField(f == .name ? core.s.appName : [t("+ first line"), t("+ second line"), t("+ third line")][i], text: Binding(get: { raw }, set: { core.set(f, $0) }))
                .textFieldStyle(.plain).focused($line, equals: i).opacity(live ? 0 : 1)
                .onSubmit { core.open(nil) }
            if live { Text(shown).lineLimit(1).allowsHitTesting(false) }
        }
        .fontWeight(i == 0 ? .semibold : .regular)
        .padding(.horizontal, 5).frame(height: 27)
        .background(lit(.line(i)), in: RoundedRectangle(cornerRadius: 5))
        .contentShape(Rectangle()).onTapGesture { line = i }
    }
}

/// The timer line of the card, as Discord shows it.
struct TimerLine: View {
    @ObservedObject var core = Core.shared
    func clock(_ ms: Int) -> String {
        let s = max(0, ms) / 1000
        return s >= 3600 ? String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String(format: "%d:%02d", s / 60, s % 60)
    }
    var body: some View {
        let v = core.s.view
        if v.start > 0 && v.end > 0 && (v.kind == 1 || v.kind == 2) {
            let len = max(1, v.end - v.start), done = min(max(0, v.now - v.start), len)
            HStack(spacing: 8) {
                Text(clock(done))
                Bar(value: Double(done) / Double(len))
                Text(clock(len))
            }
            .font(.system(size: 11)).foregroundStyle(Color.dim)
        } else if v.end > 0 {
            HStack(spacing: 5) {
                Image(systemName: "hourglass").font(.system(size: 11))
                Text(clock(v.end - v.now))
            }
            .foregroundStyle(Accent.now.ink)
        } else if v.start > 0 {
            HStack(spacing: 5) {
                Image(systemName: ["gamecontroller.fill", "music.note", "display", "gamecontroller.fill"][v.kind]).font(.system(size: 11))
                Text(clock(v.now - v.start))
            }
            .foregroundStyle(Accent.now.ink)
        } else {
            Text(t("+ timer")).foregroundStyle(Color.dim)
        }
    }
}

// MARK: Bubbles

struct BubbleView: View {
    @ObservedObject var core = Core.shared
    let kind: Bubble
    let target: CGFloat
    @State private var height: CGFloat = 300

    var title: String {
        switch kind {
        case .banner: return t("Your banner")
        case .verb: return t("What are you doing?")
        case .big: return t("Pick a picture")
        case .small: return t("Pick a small picture")
        case .line: return t("Type on your card")
        case .timer: return t("Timer")
        case .buttons: return t("Buttons")
        case .when: return t("When it shows")
        case .more: return t("More")
        }
    }
    var body: some View {
        let top = max(21, min(target - 97, 597 - height))
        ZStack(alignment: .topLeading) {
            if target > 0 { Rectangle().fill(Paper.back).frame(width: 15, height: 15).rotationEffect(.degrees(45)).offset(x: 5, y: target - 7.5) }
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text(title).font(.system(size: 16, weight: .semibold))
                    Spacer()
                    Button { core.open(nil) } label: { Image(systemName: "xmark").frame(width: 34, height: 34).contentShape(Rectangle()) }
                        .buttonStyle(.plain).padding(.trailing, -8).accessibilityLabel(t("Close"))
                }
                .frame(height: 34)
                content
            }
            .padding(.horizontal, 13).padding(.top, 11).padding(.bottom, 13).frame(width: bubbleWidth)
            .background(Paper.back, in: RoundedRectangle(cornerRadius: 13))
            .background(GeometryReader { g in Color.clear.onAppear { height = g.size.height }.onChange(of: g.size.height) { height = $0 } })
            .offset(x: 11, y: top)
        }
        .foregroundStyle(Paper.ink)
        .environment(\.colorScheme, .light)
        .frame(width: 310, height: 610, alignment: .topLeading)
    }
    @ViewBuilder var content: some View {
        switch kind {
        case .banner: BannerBubble()
        case .verb: VerbBubble()
        case .big: PictureBubble(big: true).id(true)
        case .small: PictureBubble(big: false).id(false)
        case .line(let n): LineBubble(n: n)
        case .timer: TimerBubble()
        case .buttons: ButtonsBubble()
        case .when: WhenBubble()
        case .more: MoreBubble()
        }
    }
}
struct ChoiceButton: View {
    let text: String
    let on: Bool
    var height: CGFloat = 34
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            Text(text).lineLimit(1).padding(.horizontal, 13).frame(maxWidth: .infinity, alignment: .leading).frame(height: height)
                .foregroundStyle(on ? Paper.back : Paper.ink).background(on ? Paper.ink : .clear, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
        }
        .buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
    }
}
struct BannerBubble: View {
    @ObservedObject var core = Core.shared
    @State private var link = ""
    @FocusState private var focus: Bool
    var body: some View {
        Button(t("Use my Discord banner")) { core.login() }.buttonStyle(Soft(fill: Paper.ink, ink: Paper.back, wide: true))
        note(t("Discord opens in your browser and asks for your permission. PresenceLoop only keeps the banner."))
        TextField(t("Or paste an image link"), text: $link)
            .textFieldStyle(.plain).focused($focus).onChange(of: focus) { if $0 { selectAllSoon() } }
            .padding(.horizontal, 11).frame(height: 34).background(.white, in: RoundedRectangle(cornerRadius: 8))
            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color(rgb: 0x8A8A8A)))
            .onAppear { link = core.s.globals[Global.banner.rawValue] }
            .onChange(of: core.s.globals[Global.banner.rawValue]) { link = $0 }
            .onChange(of: link) { if $0 != core.s.globals[Global.banner.rawValue] { core.set(.banner, $0) } }
        note(t("This only changes the preview, not your Discord profile."))
    }
    func note(_ s: String) -> some View {
        Text(s).font(.system(size: 11)).foregroundStyle(Paper.dim).fixedSize(horizontal: false, vertical: true)
    }
}
struct VerbBubble: View {
    @ObservedObject var core = Core.shared
    var body: some View {
        VStack(spacing: 2) {
            ForEach(core.options.types.indices, id: \.self) { i in
                ChoiceButton(text: t(core.options.types[i]), on: core.s.choices[Choice.type.rawValue] == i) { core.set(.type, i) }
            }
        }
        if core.s.choices[Choice.type.rawValue] != 0 { PaperField(core.s.appName, .name) }
    }
}
/// The colour of the card on this computer, also inside a bubble, which is always light.
var cardBehind: Color { Color(rgb: NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? 0x2C2C2C : 0xEFEFEF) }
struct PictureBubble: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var pictures = Pictures.shared
    let big: Bool
    @State private var page = 0
    @State private var over: String?
    /// Takes a picture out of the picker. Statuses that use it keep it.
    func forget(_ k: String) { core.act("forget", 0, k) }
    var body: some View {
        let key: Field = big ? .largeKey : .smallKey
        // Pictures used before, then those uploaded to the Discord application.
        let all = core.s.images.filter { $0.contains("://") } + pictures.uploaded(core.s.app).map(\.name)
        let pages = max(1, (all.count + 8) / 9)
        let here = Array(all.dropFirst(min(page, pages - 1) * 9).prefix(9))
        if here.isEmpty {
            Text(t("The pictures you use will show up here.")).font(.system(size: 11)).foregroundStyle(Paper.dim).fixedSize(horizontal: false, vertical: true)
        } else {
            LazyVGrid(columns: Array(repeating: GridItem(.fixed(82), spacing: 9), count: 3), spacing: 9) {
                ForEach(here, id: \.self) { k in
                    Button { core.set(key, k); core.apply() } label: {
                        // The colour of the card shows through a see-through picture, as it will there.
                        Picture(app: core.s.app, key: k).frame(width: 82, height: 82).background(cardBehind).clipShape(RoundedRectangle(cornerRadius: 8))
                            .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(core.field(key) == k ? Paper.ink : .clear, lineWidth: 3)).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityLabel(k)
                    .overlay(alignment: .topTrailing) {
                        if over == k, k.contains("://") {
                            Button { forget(k) } label: {
                                Image(systemName: "xmark").font(.system(size: 9, weight: .bold)).foregroundStyle(.white).frame(width: 20, height: 20)
                                    .background(Color(rgb: 0x1C1C1C), in: Circle()).overlay(Circle().strokeBorder(.white)).padding(4).contentShape(Rectangle())
                            }
                            .buttonStyle(.plain).accessibilityLabel(t("Remove from the list"))
                        }
                    }
                    .onHover { inside in over = inside ? k : (over == k ? nil : over) }
                    .contextMenu { if k.contains("://") { Button(t("Remove from the list")) { forget(k) } } }
                }
            }
            if pages > 1 {
                HStack {
                    Button(t("Previous")) { page = (page + pages - 1) % pages }.buttonStyle(Paper.button)
                    Button(t("Next")) { page = (page + 1) % pages }.buttonStyle(Paper.button)
                }
            }
        }
        PaperField(t("Paste an image or GIF link"), key)
        if !core.field(key).isEmpty {
            if !big || !core.s.lines.contains(Field.largeText.rawValue) { PaperField(t("Text on hover"), big ? .largeText : .smallText) }
            HStack(spacing: 8) {
                PaperField(t("Link when clicked"), big ? .largeUrl : .smallUrl)
                Button(t("Remove")) { core.set(key, ""); core.apply() }.buttonStyle(Soft(fill: Paper.box, ink: Paper.ink))
            }
        }
    }
}
struct LineBubble: View {
    @ObservedObject var core = Core.shared
    let n: Int
    let symbols = ["♡", "✧", "☆", "♪", "☾", "✿", "⸝⸝", "ツ", "∞", "→", "<3", ":3"]
    /// Types at the cursor of the line being edited, or at its end.
    func type(_ s: String) {
        if let e = NSApp.keyWindow?.firstResponder as? NSTextView {
            e.insertText(s, replacementRange: e.selectedRange())
        } else if n < core.s.lines.count, let f = Field(rawValue: core.s.lines[n]) {
            core.set(f, core.field(f) + s)
        }
    }
    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.fixed(39), spacing: 6), count: 6), spacing: 5) {
            ForEach(symbols, id: \.self) { s in
                Button { type(s) } label: {
                    Text(s).frame(width: 39, height: 38).background(Paper.box, in: RoundedRectangle(cornerRadius: 8)).contentShape(Rectangle())
                }
                .buttonStyle(.plain).focusable(false)
            }
        }
        Menu {
            ForEach(core.options.tokens.indices, id: \.self) { i in
                Button("\(t(core.options.tokenHelp[i]))   \(core.options.tokens[i])") { type(core.options.tokens[i]) }
            }
        } label: { Text(t("Insert live text")) }
        .menuStyle(.button).buttonStyle(Paper.button).menuIndicator(.hidden)
        let field = n < core.s.lines.count ? core.s.lines[n] : -1
        if field == Field.details.rawValue { PaperField(t("Link when clicked"), .detailsUrl) }
        if field == Field.state.rawValue { PaperField(t("Link when clicked"), .stateUrl) }
    }
}
struct TimerBubble: View {
    @ObservedObject var core = Core.shared
    func pick(_ k: Int) {
        if k == 5 && core.field(.start).isEmpty && core.field(.end).isEmpty { core.set(.start, Stamp.date.string(from: Date())) }
        if (k == 6 || k == 7) && core.field(.minutes).isEmpty { core.set(.minutes, "60") }
        if k == 8 && core.field(.elapsed).isEmpty { core.set(.elapsed, "99:59:59") }
        core.set(.time, k)
    }
    var body: some View {
        let now = core.s.choices[Choice.time.rawValue]
        VStack(spacing: 2) {
            ForEach(core.s.timers, id: \.self) { k in ChoiceButton(text: t(core.options.times[k]), on: now == k, height: 30) { pick(k) } }
        }
        switch now {
        case 5:
            DateRow(label: t("Start"), field: .start)
            DateRow(label: t("End"), field: .end)
        case 6, 7:
            HStack(spacing: 3) {
                PaperField(t("Minutes"), .minutes)
                ForEach([5, 25, 60, 90], id: \.self) { m in
                    Button("\(m)") { core.set(.minutes, "\(m)"); core.apply() }.buttonStyle(Soft(fill: Paper.box, ink: Paper.ink)).fixedSize()
                }
            }
        case 8:
            Text(t("Hours : minutes : seconds")).font(.system(size: 11)).foregroundStyle(Paper.dim)
            PaperField("627:17:36", .elapsed)
        default: EmptyView()
        }
    }
}
enum Stamp {
    static func format(_ f: String) -> DateFormatter {
        let d = DateFormatter()
        d.locale = Locale(identifier: "en_US_POSIX")
        d.calendar = Calendar(identifier: .gregorian)
        d.dateFormat = f
        return d
    }
    static let date = format("yyyy-MM-dd HH:mm"), time = format("HH:mm")
}
struct DateRow: View {
    @ObservedObject var core = Core.shared
    let label: String
    let field: Field
    var body: some View {
        HStack {
            Toggle(label, isOn: Binding(get: { !core.field(field).isEmpty }, set: { core.set(field, $0 ? Stamp.date.string(from: Date() + (field == .end ? 3600 : 0)) : ""); core.apply() })).toggleStyle(.checkbox)
            Spacer()
            if !core.field(field).isEmpty {
                DatePicker("", selection: Binding(get: { Stamp.date.date(from: core.field(field)) ?? Date() }, set: { core.set(field, Stamp.date.string(from: $0)) }), displayedComponents: [.date, .hourAndMinute])
                    .labelsHidden()
            }
        }
        .frame(height: 34)
    }
}
struct ButtonsBubble: View {
    @ObservedObject var core = Core.shared
    var body: some View {
        PaperField(t("Button text"), .b1Text)
        PaperField("https://", .b1Url)
        if !core.field(.b1Text).isEmpty || !core.field(.b2Text).isEmpty {
            PaperField(t("Button text"), .b2Text).padding(.top, 5)
            PaperField("https://", .b2Url)
        }
        Text(t("Discord hides your own buttons from you. Your friends do see them.")).font(.system(size: 11)).foregroundStyle(Paper.dim).fixedSize(horizontal: false, vertical: true)
    }
}
struct WhenBubble: View {
    @ObservedObject var core = Core.shared
    let week = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]

    var programs: [String] { core.field(.programs).split(separator: ",").map { $0.trimmingCharacters(in: .whitespaces) } }
    func flip(app name: String) {
        core.set(.programs, (programs.contains(name) ? programs.filter { $0 != name } : programs + [name]).joined(separator: ", "))
        core.apply()
    }
    func browse() {
        let p = NSOpenPanel()
        p.directoryURL = URL(fileURLWithPath: "/Applications")
        p.allowedContentTypes = [.application]
        if p.runModal() == .OK, let u = p.url { flip(app: u.deletingPathExtension().lastPathComponent.replacingOccurrences(of: ",", with: "")) }
    }
    var body: some View {
        note(t("Only show it"))
        line(t("With this app")) {
            Menu {
                let open = NSWorkspace.shared.runningApplications.filter { $0.activationPolicy == .regular }.compactMap(\.localizedName).filter { !$0.contains(",") }
                ForEach(Array(Set(open + programs)).sorted(), id: \.self) { a in
                    Toggle(a, isOn: Binding(get: { programs.contains(a) }, set: { _ in flip(app: a) }))
                }
                Divider()
                Button(t("Another app...")) { browse() }
                Button(t("None")) { core.set(.programs, ""); core.apply() }
            } label: { Text(programs.isEmpty ? t("Choose") : core.field(.programs)) }
            .menuStyle(.button).buttonStyle(Paper.button).menuIndicator(.hidden)
        }
        line(t("Between"), core.field(.hours).isEmpty ? 118 : 60) {
            let ends = core.field(.hours).split(separator: "-").map { $0.trimmingCharacters(in: .whitespaces) }
            if core.field(.hours).isEmpty {
                Button(t("Any time")) { core.set(.hours, "09:00-17:00"); core.apply() }.buttonStyle(Paper.button)
            } else {
                if ends.count == 2, let a = Stamp.time.date(from: ends[0]), let b = Stamp.time.date(from: ends[1]) {
                    time(a) { core.set(.hours, Stamp.time.string(from: $0) + "-" + ends[1]) }
                    time(b) { core.set(.hours, ends[0] + "-" + Stamp.time.string(from: $0)) }
                    Spacer(minLength: 0)
                } else {
                    PaperField("09:00-17:00", .hours)
                }
                Button { core.set(.hours, ""); core.apply() } label: { Image(systemName: "xmark").frame(width: 21, height: 34).contentShape(Rectangle()) }
                    .buttonStyle(.plain).accessibilityLabel(t("Any time"))
            }
        }
        HStack(spacing: 4) {
            ForEach(0..<7, id: \.self) { d in
                let on = core.s.days[d]
                Button { core.send("day", d); core.apply() } label: {
                    Text(t(week[d]).prefix(1).uppercased()).frame(width: 34, height: 34)
                        .foregroundStyle(on ? Paper.back : Paper.ink).background(on ? Paper.ink : Paper.box, in: Circle()).contentShape(Circle())
                }
                .buttonStyle(.plain).accessibilityLabel(t(week[d])).accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        note(core.s.mayShow)
    }
    func time(_ d: Date, _ set: @escaping (Date) -> Void) -> some View {
        DatePicker("", selection: Binding(get: { d }, set: set), displayedComponents: .hourAndMinute).labelsHidden().datePickerStyle(.field).fixedSize()
    }
}
struct MoreBubble: View {
    @ObservedObject var core = Core.shared
    var body: some View {
        line(t("Under your name")) {
            Menu {
                ForEach(core.s.displays.indices, id: \.self) { i in Button(t(core.s.displays[i])) { core.set(.display, i) } }
            } label: { Text(t(core.s.displays[core.s.choices[Choice.display.rawValue]])) }
            .menuStyle(.button).buttonStyle(Paper.button).menuIndicator(.hidden)
        }
        note(core.s.memberText)
        if core.s.choices[Choice.type.rawValue] == 0 { // only "Playing" shows a group
            line(t("Group size")) {
                PaperField("2", .partySize)
                Text("/")
                PaperField("5", .partyMax)
            }
        }
        line(t("Name in the list")) { PaperField(t("Automatic"), .title) }
        line(t("Discord app ID")) { PaperField(t("Built in"), .appId) }
        HStack(spacing: 8) {
            Button(t("Duplicate")) { core.act("duplicate") }.buttonStyle(Paper.button)
            Button(t("Delete")) { core.deleteSelected() }.buttonStyle(Paper.button)
        }
    }
}
func note(_ s: String) -> some View { Text(s).font(.system(size: 11)).foregroundStyle(Paper.dim).lineLimit(1) }
func line<C: View>(_ label: String, _ width: CGFloat = 118, @ViewBuilder _ content: () -> C) -> some View {
    HStack(spacing: 5) {
        Text(label).lineLimit(1).frame(width: width, alignment: .leading)
        content()
    }
    .frame(height: 34)
}

// MARK: Settings

struct SettingsPage: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var updates = Updates.shared
    @State private var recording: Global?
    @State private var monitor: Any?

    var version: String {
        switch updates.state {
        case .current: return t("Version {0}, up to date", core.options.version)
        case .failed: return t("Version {0}, couldn't check for updates", core.options.version)
        default: return t("Version {0}", core.options.version)
        }
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HStack {
                Text(t("Settings")).font(.system(size: 21, weight: .semibold))
                Spacer()
                Button(t("Done")) { core.settings = false }.buttonStyle(Soft(fill: .ink, ink: .page)).keyboardShortcut(.cancelAction)
            }
            .frame(height: 34)
            HStack(alignment: .top, spacing: 13) {
                VStack(spacing: 13) {
                    group(t("Starting up")) {
                        toggle(t("Start with the computer"), .startup)
                        toggle(t("Open in the background"), .startHidden)
                        toggle(t("Go live right away"), .showOnLaunch)
                        toggle(t("Keep running when closed"), .closeToTray)
                        toggle(t("Check for updates"), .updates)
                    }
                    group(t("Shortcuts")) {
                        shortcut(t("Pause or resume"), .hotkeyToggle)
                        shortcut(t("Next status"), .hotkeyNext)
                    }
                    group(t("Backup")) {
                        value(t("Import statuses")) { Button(t("Choose a file")) { core.importDialog() }.buttonStyle(Small()) }
                        value(t("Settings folder")) { Button(t("Open")) { core.send("save"); NSWorkspace.shared.open(core.settingsFolder) }.buttonStyle(Small()) }
                    }
                }
                VStack(spacing: 13) {
                    group(t("Look")) {
                        pick(t("Theme"), .theme, core.options.themes.map { t($0) })
                        pick(t("Accent colour"), .accent, core.options.accents.map { t($0) })
                        pick(t("Language"), .language, [t("Automatic")] + core.options.languages)
                        toggle(t("Always on top"), .topMost)
                    }
                    group("Discord") {
                        pick(t("Which Discord"), .pipe, core.options.pipes.map { t($0) })
                        number(t("Hide when I'm away"), .idleMinutes, [0, 5, 10, 15, 30, 60, 120]) { $0 == 0 ? t("Never") : t("After {0} min", "\($0)") }
                        number(t("Refresh live text"), .refreshSeconds, [15, 30, 60, 120, 300]) { t("Every {0} s", "\($0)") }
                        toggle(t("Load pictures"), .pictures)
                    }
                }
            }
            Spacer(minLength: 0)
            HStack {
                Text(version).font(.system(size: 11)).foregroundStyle(Color.dim)
                Spacer()
                if let l = updates.label { Button(l) { updates.install() }.buttonStyle(Soft(fill: .ink, ink: .page)) }
            }
            .frame(height: 34)
        }
        .padding(.horizontal, 21).padding(.top, 21).padding(.bottom, 13)
        .onDisappear { stop() }
    }
    struct Small: ButtonStyle {
        func makeBody(configuration c: Configuration) -> some View {
            c.label.lineLimit(1).padding(.horizontal, 8).frame(height: 28).background(c.isPressed ? Color.hover : .card, in: RoundedRectangle(cornerRadius: 5)).contentShape(Rectangle())
        }
    }
    func group<C: View>(_ title: String, @ViewBuilder _ content: () -> C) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(title).font(.system(size: 11)).foregroundStyle(Color.dim).frame(height: 21)
            content()
        }
        .padding(.horizontal, 13).padding(.top, 8).padding(.bottom, 5).frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.panel, in: RoundedRectangle(cornerRadius: 13))
    }
    func value<C: View>(_ label: String, @ViewBuilder _ content: () -> C) -> some View {
        HStack { Text(label).lineLimit(1); Spacer(minLength: 5); content() }.frame(height: 36)
    }
    func toggle(_ label: String, _ x: Switch) -> some View {
        Toggle(isOn: Binding(get: { core.isOn(x) }, set: { _ in core.flip(x) })) { HStack { Text(label).lineLimit(1); Spacer() } }.toggleStyle(.switch).frame(height: 36)
    }
    func menu(_ now: String, _ items: [String], _ go: @escaping (Int) -> Void) -> some View {
        Menu { ForEach(items.indices, id: \.self) { i in Button(items[i]) { go(i) } } } label: { Text(now) }
            .menuStyle(.button).buttonStyle(Small()).menuIndicator(.hidden).fixedSize()
    }
    func pick(_ label: String, _ x: Setting, _ items: [String]) -> some View {
        value(label) { menu(items[core.s.settings[x.rawValue]], items) { core.set(x, $0) } }
    }
    func number(_ label: String, _ g: Global, _ steps: [Int], _ name: @escaping (Int) -> String) -> some View {
        value(label) { menu(name(Int(core.s.globals[g.rawValue]) ?? 0), steps.map(name)) { core.set(g, steps[$0] == 0 ? "" : "\(steps[$0])") } }
    }
    func shortcut(_ label: String, _ g: Global) -> some View {
        let now = core.s.globals[g.rawValue]
        return value(label) {
            Button(recording == g ? t("Press the keys") : now.isEmpty ? t("None") : now) { if recording == g { stop() } else { record(g) } }.buttonStyle(Small())
        }
    }
    func stop() {
        if let m = monitor { NSEvent.removeMonitor(m) }
        (monitor, recording) = (nil, nil)
    }
    /// Takes the next key press as the shortcut. Escape gives up, Delete removes it. Sees only keys typed in this window.
    func record(_ g: Global) {
        stop()
        recording = g
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { e in
            if e.keyCode == 53 { stop(); return nil }
            if e.keyCode == 51 || e.keyCode == 117 { stop(); core.set(g, ""); return nil }
            var s = ""
            for (flag, name) in [(NSEvent.ModifierFlags.control, "Ctrl+"), (.option, "Option+"), (.shift, "Shift+"), (.command, "Cmd+")] where e.modifierFlags.contains(flag) { s += name }
            guard let c = e.charactersIgnoringModifiers?.uppercased().unicodeScalars.first else { return nil }
            s += (0xF704...0xF717).contains(c.value) ? "F\(c.value - 0xF703)" : String(Character(c))
            if core.send("hotkey", 0, s) != nil { stop(); core.set(g, s) }
            return nil
        }
    }
}
