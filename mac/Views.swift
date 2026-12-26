import SwiftUI

// Every gap and size comes from the Fibonacci sequence: 3 5 8 13 21 34 55 89 144 233 377 610 987.
// The window is 987 x 610 and the sidebar 233, as on Windows.
let sideWidth: CGFloat = 233
let formWidth: CGFloat = 433
let cardWidth: CGFloat = 258

extension Color {
    init(rgb: Int) {
        self.init(red: Double(rgb >> 16 & 255) / 255, green: Double(rgb >> 8 & 255) / 255, blue: Double(rgb & 255) / 255)
    }
    static func dynamic(_ light: Int, _ dark: Int) -> Color {
        Color(nsColor: NSColor(name: nil) { a in
            NSColor(Color(rgb: a.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua ? dark : light))
        })
    }
    static let page = dynamic(0xFFFFFF, 0x1C1D22)
    static let side = dynamic(0xF3F4F7, 0x15161A)
    static let box = dynamic(0xFFFFFF, 0x25272E)
    static let hover = dynamic(0xE9EBF0, 0x30333C)
    static let edge = dynamic(0xCBCFD8, 0x3A3D48)
    static let ink = dynamic(0x1B1D22, 0xEEEFF2)
    static let dim = dynamic(0x5A606D, 0xA3A7B3)
    static let live = dynamic(0x23783F, 0x63C985)
    static let good = Color(rgb: 0x3BA55D)
    static let wait = Color(rgb: 0xD9A021)
    static let bad = Color(rgb: 0xE0525E)
}

struct RootView: View {
    @ObservedObject var core = Core.shared
    var accent: Color { Color(rgb: core.options.accentColours[core.s.settings[Setting.accent.rawValue]]) }

    var body: some View {
        HStack(spacing: 0) {
            Sidebar(accent: accent).frame(width: sideWidth).background(Color.side)
            VStack(spacing: 0) {
                HStack(alignment: .top, spacing: 21) {
                    VStack(alignment: .leading, spacing: 21) {
                        Tabs(accent: accent).frame(height: 34)
                        PageView().frame(width: formWidth, height: 442, alignment: .top)
                    }
                    Preview(accent: accent).frame(width: cardWidth, height: 497, alignment: .top)
                }
                .padding(.top, 21)
                Spacer(minLength: 0)
                Footer(accent: accent).frame(height: 34).padding(.bottom, 21)
            }
            .padding(.horizontal, 21)
        }
        .frame(width: 987, height: 610)
        .background(Color.page)
        .foregroundStyle(Color.ink)
        .font(.system(size: 13))
        .tint(accent)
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

// MARK: The profile list

struct Sidebar: View {
    @ObservedObject var core = Core.shared
    let accent: Color
    @State private var hovered: Int?

    var selection: Binding<Int?> {
        Binding(get: { core.s.rows.indices.contains(core.s.selected) ? core.s.rows[core.s.selected].id : nil },
                set: { if let id = $0 { core.select(id) } })
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            HStack {
                Text("Profiles").font(.system(size: 17, weight: .semibold))
                Spacer()
                Menu {
                    Button("New Profile") { core.act("new"); core.rename() }
                    Button("Import a Profile or CustomRP Preset...") { core.importDialog() }
                } label: {
                    Image(systemName: "plus").frame(width: 34, height: 34).modifier(Box())
                }
                .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden).fixedSize()
                .help("New profile, or import one").accessibilityLabel("Add a profile")
            }
            .frame(height: 34)
            .padding(.leading, 8)

            List(selection: selection) {
                ForEach(core.s.rows) { row in
                    RowView(row: row, hovered: hovered == row.id, rotating: core.isOn(.rotation), accent: accent)
                        .tag(row.id)
                        .onHover { inside in
                            hovered = inside ? row.id : (hovered == row.id ? nil : hovered)
                            core.hint = inside ? "Double-click to show, drag to move, right-click for more" : ""
                        }
                        .listRowInsets(EdgeInsets())
                        .listRowSeparator(.hidden)
                }
                .onMove { from, to in
                    if let f = from.first { core.act("move", f * 1000 + to) }
                }
            }
            .listStyle(.sidebar)
            .scrollContentBackground(.hidden)
            .padding(.horizontal, -10) // the sidebar style adds its own margin
            .contextMenu(forSelectionType: Int.self) { ids in
                if let id = ids.first, let i = core.index(id) {
                    Button("Show Now") { core.act("show", i) }
                    Button(core.s.rows[i].member ? "Remove from Rotation" : "Add to Rotation") { core.act("member", i) }
                    Divider()
                    Button("Rename") { core.select(id); core.rename() }
                    Button("Duplicate") { core.select(id); core.act("duplicate") }
                    Button("Export...") { core.select(id); core.export() }
                    Divider()
                    Button("Delete...") { core.select(id); core.deleteSelected() }
                } else {
                    Button("New Profile") { core.act("new"); core.rename() }
                    Button("Import...") { core.importDialog() }
                }
            } primaryAction: { ids in
                if let id = ids.first, let i = core.index(id) { core.act("show", i) }
            }
            .onDeleteCommand { core.deleteSelected() }

            RotationCard(accent: accent)

            Button { core.page = core.page == .settings ? .text : .settings } label: {
                HStack(spacing: 13) {
                    Image(systemName: "gearshape.fill").foregroundStyle(Color.dim)
                    Text("Settings").fontWeight(core.page == .settings ? .semibold : .regular)
                    Spacer()
                }
                .padding(.horizontal, 13).frame(height: 34)
                .background(core.page == .settings ? Color.hover : .clear, in: RoundedRectangle(cornerRadius: 5))
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
        }
        .padding(.horizontal, 13).padding(.vertical, 21)
    }
}

struct RowView: View {
    let row: Row
    let hovered, rotating: Bool
    let accent: Color
    var index: Int { Core.shared.index(row.id) ?? 0 }

    var body: some View {
        HStack(spacing: 8) {
            Button { Core.shared.act("show", index) } label: {
                ZStack {
                    if hovered && !row.showing {
                        Circle().fill(Color.edge).frame(width: 26, height: 26)
                        Image(systemName: "play.fill").font(.system(size: 9))
                    } else {
                        Circle().fill(row.showing ? Color.good : Color.dim.opacity(0.6)).frame(width: row.showing ? 10 : 6)
                    }
                }
                .frame(width: 34, height: 34).contentShape(Rectangle())
            }
            .buttonStyle(.plain).help("Show this profile now").accessibilityLabel("Show \(row.title) now")
            VStack(alignment: .leading, spacing: 3) {
                Text(row.title).fontWeight(.medium).lineLimit(1)
                Text(row.sub).font(.system(size: 11)).foregroundStyle(row.showing ? Color.live : Color.dim).lineLimit(1)
            }
            Spacer(minLength: 0)
            Button { Core.shared.act("member", index) } label: {
                Image(systemName: "repeat").font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(row.member ? (rotating ? accent : Color.dim) : Color.dim.opacity(hovered ? 0.6 : 0))
                    .frame(width: 34, height: 34).contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .help(row.member ? "In the rotation. Click to take it out" : "Click to add it to the rotation")
            .accessibilityLabel(row.member ? "Remove \(row.title) from the rotation" : "Add \(row.title) to the rotation")
        }
        .frame(height: 50)
    }
}

struct RotationCard: View {
    @ObservedObject var core = Core.shared
    let accent: Color
    var body: some View {
        VStack(spacing: 8) {
            Toggle(isOn: Binding(get: { core.isOn(.rotation) }, set: { _ in core.flip(.rotation) })) {
                HStack {
                    Text(core.s.members > 0 ? "Rotation (\(core.s.members))" : "Rotation").fontWeight(.semibold)
                    Spacer()
                }
            }
            .toggleStyle(.switch).frame(height: 21)
            .help("Take turns showing the profiles marked with arrows")
            HStack(spacing: 8) {
                let now = core.options.everySeconds.firstIndex(of: core.s.everySeconds)
                Dropdown(items: core.options.every, selected: now, title: "Every \(core.s.everySeconds) s") {
                    core.act("every", core.options.everySeconds[$0])
                }
                Button { core.flip(.shuffle) } label: {
                    Image(systemName: "shuffle").frame(width: 34, height: 34)
                        .foregroundStyle(core.isOn(.shuffle) ? Color.white : Color.ink)
                        .modifier(Box(fill: core.isOn(.shuffle) ? accent : .box))
                }
                .buttonStyle(.plain).help("Rotate in random order").accessibilityLabel("Random order")
            }
            Bar(value: max(0, core.s.turn), accent: accent).opacity(core.s.turn < 0 ? 0 : 1)
        }
        .padding(13)
        .background(Color.page, in: RoundedRectangle(cornerRadius: 8))
        .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color.edge))
    }
}

// MARK: Building blocks

struct Box: ViewModifier {
    var fill = Color.box
    var edge = Color.edge
    func body(content: Content) -> some View {
        content.background(fill, in: RoundedRectangle(cornerRadius: 5))
            .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(edge))
            .contentShape(Rectangle())
    }
}
struct Bar: View {
    let value: Double
    let accent: Color
    var body: some View {
        GeometryReader { g in
            ZStack(alignment: .leading) {
                Capsule().fill(Color.edge)
                Capsule().fill(accent).frame(width: g.size.width * min(1, value))
            }
        }
        .frame(height: 3)
    }
}
struct Dropdown: View {
    let items: [String]
    let selected: Int?
    var title: String?
    let pick: (Int) -> Void
    var body: some View {
        Menu {
            ForEach(items.indices, id: \.self) { i in
                Button { pick(i) } label: {
                    if i == selected { Label(items[i], systemImage: "checkmark") } else { Text(items[i]) }
                }
            }
        } label: {
            HStack {
                Text(selected.map { items[$0] } ?? title ?? "").lineLimit(1)
                Spacer()
                Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold)).foregroundStyle(Color.dim)
            }
            .padding(.horizontal, 13).frame(maxWidth: .infinity).frame(height: 34).modifier(Box())
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
    }
}
struct Labelled<Content: View>: View {
    let label: String
    @ViewBuilder let content: Content
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text(label).font(.system(size: 11)).foregroundStyle(Color.dim).frame(height: 21, alignment: .leading)
            content.frame(maxWidth: .infinity).frame(height: 34)
        }
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .contain).accessibilityLabel(label)
    }
}
struct TextBox: View {
    let hint: String
    @Binding var text: String
    var focusOn = 0
    var focused: () -> Void = {}
    @FocusState private var focus: Bool
    var body: some View {
        TextField(hint, text: $text)
            .textFieldStyle(.plain).focused($focus)
            .padding(.horizontal, 13).frame(height: 34)
            .modifier(Box(edge: focus ? .accentColor : .edge))
            .onChange(of: focus) { if $0 { focused() } }
            .onChange(of: focusOn) { _ in focus = true }
            .onTapGesture { focus = true }
    }
}
struct FieldRow: View {
    @ObservedObject var core = Core.shared
    let label: String
    let field: Field
    let hint: String
    init(_ label: String, _ field: Field, _ hint: String) { (self.label, self.field, self.hint) = (label, field, hint) }
    var body: some View {
        Labelled(label: label) {
            TextBox(hint: hint, text: Binding(get: { core.field(field) }, set: { if $0 != core.field(field) { core.set(field, $0) } }),
                    focusOn: field == .title ? core.renames : 0, focused: { core.lastField = field })
                .onSubmit { core.act("saveshow") }
        }
    }
}
struct ChoiceRow: View {
    @ObservedObject var core = Core.shared
    let label: String
    let choice: Choice
    let items: [String]
    var body: some View {
        Labelled(label: label) { Dropdown(items: items, selected: core.s.choices[choice.rawValue]) { core.set(choice, $0) } }
    }
}
struct SettingRow: View {
    @ObservedObject var core = Core.shared
    let label: String
    let setting: Setting
    let items: [String]
    var body: some View {
        Labelled(label: label) { Dropdown(items: items, selected: core.s.settings[setting.rawValue]) { core.set(setting, $0) } }
    }
}
/// Applied when the user leaves the field, so that half-typed shortcuts aren't registered.
struct GlobalRow: View {
    @ObservedObject var core = Core.shared
    let label: String
    let global: Global
    let hint: String
    @State private var text = ""
    @FocusState private var focus: Bool
    var body: some View {
        Labelled(label: label) {
            TextField(hint, text: $text).textFieldStyle(.plain).focused($focus)
                .padding(.horizontal, 13).frame(height: 34).modifier(Box(edge: focus ? .accentColor : .edge))
                .onAppear { text = core.s.globals[global.rawValue] }
                .onChange(of: focus) { if !$0 { apply() } }
                .onSubmit { apply() }
                .onDisappear { apply() }
        }
    }
    private func apply() {
        if text != core.s.globals[global.rawValue] { core.set(global, text) }
    }
}
struct SwitchRow: View {
    @ObservedObject var core = Core.shared
    let label: String
    let which: Switch
    init(_ label: String, _ which: Switch) { (self.label, self.which) = (label, which) }
    var body: some View {
        Toggle(isOn: Binding(get: { core.isOn(which) }, set: { _ in core.flip(which) })) {
            HStack { Text(label); Spacer() }
        }
        .toggleStyle(.switch).frame(maxWidth: .infinity).frame(height: 34)
    }
}
struct Pair<A: View, B: View>: View {
    @ViewBuilder let content: () -> TupleView<(A, B)>
    var body: some View { HStack(alignment: .top, spacing: 13) { content() } }
}
struct WideButton: View {
    let title: String
    var fill = Color.box
    var ink = Color.ink
    var edge = Color.edge
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            Text(title).foregroundStyle(ink).frame(maxWidth: .infinity).frame(height: 34).modifier(Box(fill: fill, edge: edge))
        }
        .buttonStyle(.plain)
    }
}

// MARK: Pages

struct Tabs: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var updates = Updates.shared
    let accent: Color
    let names: [(Page, String)] = [(.text, "Text"), (.images, "Images and buttons"), (.timer, "Timer"), (.rules, "When to show")]

    var version: String {
        switch updates.state {
        case .current: return "Version \(core.options.version), up to date"
        case .failed: return "Version \(core.options.version), couldn't check for updates"
        default: return "Version \(core.options.version)"
        }
    }
    var body: some View {
        if core.page == .settings {
            HStack {
                Text("Settings").font(.system(size: 17, weight: .semibold))
                Spacer()
                Text(version).font(.system(size: 11)).foregroundStyle(Color.dim)
            }
            .frame(width: formWidth, height: 34)
        } else {
            HStack(spacing: 21) {
                ForEach(names, id: \.0) { page, name in
                    let on = core.page == page
                    Button { core.page = page } label: {
                        Text(name).fontWeight(on ? .semibold : .regular).foregroundStyle(on ? Color.ink : Color.dim)
                            .frame(height: 34)
                            .overlay(alignment: .bottom) { if on { Capsule().fill(accent).frame(height: 3) } }
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain).accessibilityAddTraits(on ? .isSelected : [])
                }
                Spacer(minLength: 0)
            }
            .frame(width: formWidth)
        }
    }
}

struct PageView: View {
    @ObservedObject var core = Core.shared
    var body: some View {
        VStack(alignment: .leading, spacing: 13) {
            switch core.page {
            case .text: text
            case .images: images
            case .timer: timer
            case .rules: rules
            case .settings: settings
            }
        }
    }

    @ViewBuilder var text: some View {
        Pair { FieldRow("Profile name", .title, "Only you see this"); FieldRow("Discord Application ID", .appId, "Numbers only") }
        Pair {
            ChoiceRow(label: "Activity type", choice: .type, items: core.options.types)
            ChoiceRow(label: "Member list shows", choice: .display, items: core.options.displays)
        }
        FieldRow("Activity name", .name, "Blank uses your application's name")
        Pair { FieldRow("Details", .details, "First line"); FieldRow("Details link", .detailsUrl, "Optional web link") }
        Pair { FieldRow("State", .state, "Second line"); FieldRow("State link", .stateUrl, "Optional web link") }
        Pair { FieldRow("Party size", .partySize, "e.g. 2"); FieldRow("Party limit", .partyMax, "e.g. 5") }
        HStack(spacing: 13) {
            InsertMenu(allowed: [.name, .details, .detailsUrl, .state, .stateUrl, .partySize, .partyMax], fallback: .details)
            WideButton(title: "Get an Application ID") { NSWorkspace.shared.open(URL(string: "https://discord.com/developers/applications")!) }
        }
    }
    @ViewBuilder var images: some View {
        FieldRow("Large image", .largeKey, "Uploaded image name, or a web link")
        Pair { FieldRow("Text on hover", .largeText, "Optional"); FieldRow("Link when clicked", .largeUrl, "Optional web link") }
        FieldRow("Small image", .smallKey, "Uploaded image name, or a web link")
        Pair { FieldRow("Text on hover", .smallText, "Optional"); FieldRow("Link when clicked", .smallUrl, "Optional web link") }
        Pair { FieldRow("Button 1 text", .b1Text, "Up to 31 characters"); FieldRow("Button 1 link", .b1Url, "Web link") }
        Pair { FieldRow("Button 2 text", .b2Text, "Up to 31 characters"); FieldRow("Button 2 link", .b2Url, "Web link") }
        HStack(spacing: 13) {
            InsertMenu(allowed: [.largeKey, .largeText, .largeUrl, .smallKey, .smallText, .smallUrl, .b1Text, .b1Url, .b2Text, .b2Url], fallback: .largeText)
            note("Images are uploaded in your Discord application, under Art Assets.")
        }
    }
    @ViewBuilder var timer: some View {
        ChoiceRow(label: "Timer", choice: .time, items: core.options.times)
        switch core.s.choices[Choice.time.rawValue] {
        case 5:
            Pair { FieldRow("Start", .start, "2026-12-31 18:30"); FieldRow("End", .end, "2026-12-31 23:59") }
            note("Your local time. Either one can be left blank.")
        case 6, 7:
            HStack(spacing: 13) { FieldRow("Minutes", .minutes, "e.g. 25"); Color.clear.frame(height: 1).frame(maxWidth: .infinity) }
            note("Discord shows a progress bar for Listening and Watching.")
        default: EmptyView()
        }
    }
    @ViewBuilder var rules: some View {
        FieldRow("While one of these apps is running", .programs, "e.g. Blender, Xcode")
        Pair { FieldRow("At these hours", .hours, "e.g. 09:00-17:00"); FieldRow("On these days", .days, "e.g. Mon-Fri") }
        note("Shows this profile by itself when everything filled in here is true. If several match, the highest in the list wins.")
    }
    @ViewBuilder var settings: some View {
        Pair {
            SettingRow(label: "Theme", setting: .theme, items: ["Same as macOS"] + core.options.themes.dropFirst())
            SettingRow(label: "Accent colour", setting: .accent, items: core.options.accents)
        }
        Pair {
            SettingRow(label: "Discord app to use", setting: .pipe, items: core.options.pipes)
            GlobalRow(label: "Hide when away (minutes)", global: .idleMinutes, hint: "Blank means never")
        }
        Pair {
            GlobalRow(label: "Shortcut: status on / off", global: .hotkeyToggle, hint: "e.g. Cmd+Option+H")
            GlobalRow(label: "Shortcut: next profile", global: .hotkeyNext, hint: "e.g. Cmd+Option+N")
        }
        HStack(spacing: 13) {
            GlobalRow(label: "Refresh live text (seconds)", global: .refreshSeconds, hint: "30")
            Color.clear.frame(height: 1).frame(maxWidth: .infinity)
        }
        VStack(spacing: 5) {
            HStack(spacing: 13) { SwitchRow("Open at login", .startup); SwitchRow("Start in the menu bar", .startHidden) }
            HStack(spacing: 13) { SwitchRow("Show status on launch", .showOnLaunch); SwitchRow("Run in the background", .closeToTray) }
            HStack(spacing: 13) { SwitchRow("Keep window on top", .topMost); SwitchRow("Check for updates", .updates) }
        }
    }
    func note(_ s: String) -> some View {
        Text(s).font(.system(size: 11)).foregroundStyle(Color.dim).fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Adds live text to the end of the last text box used on this page.
struct InsertMenu: View {
    @ObservedObject var core = Core.shared
    let allowed: [Field]
    let fallback: Field
    var body: some View {
        Menu {
            ForEach(core.options.tokens.indices, id: \.self) { i in
                Button("\(core.options.tokenHelp[i])   \(core.options.tokens[i])") {
                    let f = allowed.contains(core.lastField) ? core.lastField : fallback
                    core.set(f, core.field(f) + core.options.tokens[i])
                }
            }
        } label: {
            Text("Insert live text").frame(maxWidth: .infinity).frame(height: 34).modifier(Box())
        }
        .menuStyle(.button).buttonStyle(.plain).menuIndicator(.hidden)
    }
}

// MARK: Preview and footer

struct Preview: View {
    @ObservedObject var core = Core.shared
    @ObservedObject var updates = Updates.shared
    let accent: Color

    func clock(_ ms: Int) -> String {
        let s = max(0, ms) / 1000
        return s >= 3600 ? String(format: "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60) : String(format: "%d:%02d", s / 60, s % 60)
    }
    func short(_ key: String) -> String {
        String((key.split(separator: "/").last ?? "").prefix { $0 != "?" })
    }
    var body: some View {
        let v = core.s.view
        let name = v.name.isEmpty ? "Your application's name" : v.name
        VStack(alignment: .leading, spacing: 21) {
            Text("Preview").fontWeight(.semibold).frame(height: 34)
            VStack(alignment: .leading, spacing: 8) {
                Text(v.kind == 0 ? "Playing" : "\(core.options.types[v.kind]) \(name)").font(.system(size: 11)).foregroundStyle(Color.dim).lineLimit(1)
                HStack(alignment: .top, spacing: 13) {
                    Text(v.large.isEmpty ? "Image" : short(v.large)).font(.system(size: 10)).foregroundStyle(Color.dim).lineLimit(1)
                        .padding(3).frame(width: 55, height: 55).background(Color.hover, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(alignment: .bottomTrailing) {
                            if !v.small.isEmpty && !v.large.isEmpty {
                                Circle().fill(accent).frame(width: 16, height: 16).padding(3).background(Color.box, in: Circle()).offset(x: 5, y: 5)
                            }
                        }
                    VStack(alignment: .leading, spacing: 3) {
                        Text(name).fontWeight(.semibold).lineLimit(1)
                        if !v.details.isEmpty { Text(v.details).lineLimit(1) }
                        if !v.state.isEmpty { Text(v.party.isEmpty ? v.state : "\(v.state) \(v.party)").lineLimit(1) }
                        time(v)
                    }
                    Spacer(minLength: 0)
                }
                ForEach(v.buttons.indices, id: \.self) { i in
                    Text(v.buttons[i]).lineLimit(1).frame(maxWidth: .infinity).frame(height: 34)
                        .background(Color.hover, in: RoundedRectangle(cornerRadius: 5))
                }
            }
            .padding(13)
            .background(Color.box, in: RoundedRectangle(cornerRadius: 13))
            .overlay(RoundedRectangle(cornerRadius: 13).strokeBorder(Color.edge))
            VStack(alignment: .leading, spacing: 8) {
                ForEach(v.warnings, id: \.self) { w in
                    HStack(alignment: .top, spacing: 8) {
                        Capsule().fill(Color.wait).frame(width: 3)
                        Text(w).font(.system(size: 11)).fixedSize(horizontal: false, vertical: true)
                    }
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 0)
            if let l = updates.label {
                WideButton(title: l, fill: accent, ink: .white, edge: .clear) { updates.install() }
            }
        }
    }
    @ViewBuilder func time(_ v: Card) -> some View {
        if v.start > 0 && v.end > 0 && (v.kind == 1 || v.kind == 2) {
            let len = max(1, v.end - v.start), done = min(max(0, v.now - v.start), len)
            Text("\(clock(done)) / \(clock(len))").font(.system(size: 11)).foregroundStyle(Color.dim)
            Bar(value: Double(done) / Double(len), accent: accent)
        } else if v.end > 0 {
            Text("\(clock(v.end - v.now)) left").font(.system(size: 11)).foregroundStyle(Color.dim)
        } else if v.start > 0 {
            Text("\(clock(v.now - v.start)) elapsed").font(.system(size: 11)).foregroundStyle(Color.dim)
        }
    }
}

struct Footer: View {
    @ObservedObject var core = Core.shared
    let accent: Color
    var body: some View {
        HStack(spacing: 13) {
            Circle().fill(core.hint.isEmpty ? [Color.dim, .good, .wait, .bad][core.s.tone] : Color.dim).frame(width: 10, height: 10)
            Text(core.hint.isEmpty ? core.s.status : core.hint).lineLimit(2)
            Spacer(minLength: 13)
            Toggle("Show status", isOn: Binding(get: { core.s.on }, set: { core.act("on", $0 ? 1 : 0) })).toggleStyle(.switch)
            WideButton(title: "Save and Show", fill: accent, ink: .white, edge: .clear) { core.act("saveshow") }.frame(width: 144)
        }
    }
}
