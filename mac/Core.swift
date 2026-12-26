import AppKit

/// Positions of a profile's text fields; the same order as `F` in src/model.rs.
enum Field: Int {
    case title, appId, name, details, detailsUrl, state, stateUrl, partySize, partyMax
    case largeKey, largeText, largeUrl, smallKey, smallText, smallUrl
    case b1Text, b1Url, b2Text, b2Url, start, end, minutes, programs, hours, days
}
enum Choice: Int { case type, display, time }
enum Global: Int { case rotateSeconds, idleMinutes, refreshSeconds, hotkeyToggle, hotkeyNext }
enum Setting: Int { case theme, accent, scale, pipe }
enum Switch: Int { case rotation, shuffle, startup, startHidden, showOnLaunch, closeToTray, topMost, updates }
enum Page: Int { case text, images, timer, rules, settings }

struct Options: Decodable {
    let types, displays, times, themes, pipes, accents, tokens, tokenHelp, every: [String]
    let accentColours, everySeconds: [Int]
    let version: String
}
struct Row: Decodable, Identifiable, Equatable {
    let id: Int
    let title, sub: String
    let showing, member: Bool
}
struct Card: Decodable {
    let kind: Int
    let name, details, state, large, small, party: String
    let buttons, warnings: [String]
    let start, end, now: Int
}
struct Snapshot: Decodable {
    let on: Bool
    let selected, tone, members, everySeconds: Int
    let status: String
    let fields, globals: [String]
    let choices, settings: [Int]
    let switches: [Bool]
    let turn: Double
    let rows: [Row]
    let view: Card
}

/// Takes ownership of a string returned by the Rust core.
func owned(_ p: UnsafeMutablePointer<CChar>?) -> String? {
    guard let p else { return nil }
    defer { pl_free(p) }
    return String(cString: p)
}

/// The app's state as Swift sees it. Used from the main thread only.
final class Core: ObservableObject {
    static let shared = Core()

    let options: Options
    @Published private(set) var s: Snapshot
    @Published var page = Page.text
    @Published var hint = ""
    /// Changes when the profile name should take the keyboard focus.
    @Published var renames = 0
    var lastField = Field.details
    private var wake: Timer?
    private var clock: Timer?

    static func decode<T: Decodable>(_ text: String?) -> T {
        do {
            return try JSONDecoder().decode(T.self, from: Data((text ?? "").utf8))
        } catch {
            fatalError("The core sent something unexpected: \(error)")
        }
    }

    private init() {
        let folder = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0].appendingPathComponent("PresenceLoop")
        let path = CommandLine.value(after: "--settings") ?? folder.appendingPathComponent("PresenceLoop.ini").path
        if !pl_open(path) {
            // Don't start with blank settings: saving would overwrite the real ones.
            NSApplication.shared.activate(ignoringOtherApps: true)
            let a = NSAlert()
            a.messageText = "Couldn't read your settings, so PresenceLoop stopped to keep them safe."
            a.informativeText = path
            a.runModal()
            exit(1)
        }
        settingsFolder = URL(fileURLWithPath: path).deletingLastPathComponent()
        options = Self.decode(owned(pl_options()))
        s = Self.decode(owned(pl_snapshot()))
    }
    let settingsFolder: URL

    func start() {
        pl_start { DispatchQueue.main.async { Core.shared.connectionChanged() } }
        evaluate()
    }
    private func connectionChanged() {
        if send("connection") != nil { evaluate() } else { refresh() }
    }

    @discardableResult
    func send(_ command: String, _ number: Int = 0, _ text: String = "") -> String? {
        owned(pl_do(command, Int64(number), text))
    }
    func refresh() {
        s = Self.decode(owned(pl_snapshot()))
    }
    /// Re-decides what to show and sets the next wake-up. No timer runs when nothing can change.
    func evaluate() {
        pushFacts()
        let ms = pl_evaluate()
        wake?.invalidate()
        wake = nil
        if ms >= 0 {
            let t = Timer(timeInterval: Double(ms) / 1000, repeats: false) { _ in Core.shared.evaluate() }
            t.tolerance = min(Double(ms) / 10_000, 1)
            RunLoop.main.add(t, forMode: .common)
            wake = t
        }
        refresh()
    }
    /// Runs a command, then updates Discord and the window.
    func act(_ command: String, _ number: Int = 0, _ text: String = "") {
        send(command, number, text)
        evaluate()
    }

    /// The once-a-second preview only runs while someone can see it.
    func setVisible(_ visible: Bool) {
        clock?.invalidate()
        clock = nil
        guard visible else { return }
        let t = Timer(timeInterval: 1, repeats: true) { _ in
            Core.shared.pushFacts()
            Core.shared.send("sample")
            Core.shared.refresh()
        }
        t.tolerance = 0.1
        RunLoop.main.add(t, forMode: .common)
        clock = t
        refresh()
    }

    // MARK: Reading and writing single values

    func field(_ f: Field) -> String { s.fields[f.rawValue] }
    func set(_ f: Field, _ v: String) {
        send("field", f.rawValue, String(v.prefix(1000)))
        refresh()
    }
    func set(_ c: Choice, _ v: Int) {
        send("choice", c.rawValue * 100 + v)
        refresh()
    }
    func set(_ g: Global, _ v: String) {
        act("global", g.rawValue, v)
        if g == .hotkeyToggle || g == .hotkeyNext { Hotkeys.update() }
    }
    func set(_ x: Setting, _ v: Int) {
        act("setting", x.rawValue * 100 + v)
        if x == .theme { applyTheme() }
    }
    func isOn(_ t: Switch) -> Bool { s.switches[t.rawValue] }
    func flip(_ t: Switch) {
        if t == .startup, let problem = LoginItem.set(!isOn(.startup)) {
            send("note", 0, problem)
            refresh()
            return
        }
        act("switch", t.rawValue)
        if t == .topMost { AppDelegate.shared.applyLevel() }
        if t == .updates { Updates.shared.schedule(now: true) }
    }
    func applyTheme() {
        let names: [NSAppearance.Name?] = [nil, .darkAqua, .aqua]
        NSApp.appearance = names[s.settings[Setting.theme.rawValue]].flatMap { NSAppearance(named: $0) }
    }

    // MARK: Actions on profiles

    func index(_ id: Int) -> Int? { s.rows.firstIndex { $0.id == id } }
    func select(_ id: Int) {
        guard let i = index(id) else { return }
        if i != s.selected { act("select", i) }
        if page == .settings { page = .text }
    }
    func rename() {
        page = .text
        renames += 1
    }
    func deleteSelected() {
        let a = NSAlert()
        let title = s.rows[s.selected].title
        if s.rows.count < 2 {
            a.messageText = "This is your only profile, so it can't be deleted."
            a.informativeText = "Add another one first."
            a.runModal()
            return
        }
        a.messageText = "Delete \"\(title)\"?"
        a.informativeText = "This can't be undone."
        a.alertStyle = .warning
        a.addButton(withTitle: "Delete").hasDestructiveAction = true
        a.addButton(withTitle: "Cancel")
        if a.runModal() == .alertFirstButtonReturn { act("delete") }
    }
    func importDialog() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true
        p.message = "Choose PresenceLoop profiles or CustomRP presets (.tpp, .crp)"
        if p.runModal() == .OK { importFiles(p.urls) }
    }
    func importFiles(_ urls: [URL]) {
        for u in urls {
            let size = (try? u.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? .max
            let text = size < 4 << 20 ? (try? Data(contentsOf: u)).map { String(decoding: $0, as: UTF8.self) } : nil
            let name = u.deletingPathExtension().lastPathComponent.replacingOccurrences(of: "\n", with: " ")
            if text.flatMap({ send("import", 0, name + "\n" + $0) }) == nil {
                let a = NSAlert()
                a.messageText = "\(u.lastPathComponent) isn't a PresenceLoop or CustomRP profile."
                a.runModal()
            }
        }
        evaluate()
    }
    func export() {
        let p = NSSavePanel()
        p.nameFieldStringValue = s.rows[s.selected].title.replacingOccurrences(of: "/", with: "-") + ".tpp"
        guard p.runModal() == .OK, let u = p.url else { return }
        do {
            try (send("export") ?? "").write(to: u, atomically: true, encoding: .utf8)
        } catch {
            NSAlert(error: error).runModal()
        }
    }
}

extension CommandLine {
    static func value(after name: String) -> String? {
        guard let i = arguments.firstIndex(of: name), i + 1 < arguments.count else { return nil }
        return arguments[i + 1]
    }
}
