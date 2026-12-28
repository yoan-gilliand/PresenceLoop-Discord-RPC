import AppKit

/// Positions of a profile's text fields; the same order as `F` in src/model.rs.
enum Field: Int {
    case title, appId, name, details, detailsUrl, state, stateUrl, partySize, partyMax
    case largeKey, largeText, largeUrl, smallKey, smallText, smallUrl
    case b1Text, b1Url, b2Text, b2Url, start, end, minutes, programs, hours, days, elapsed
}
enum Choice: Int { case type, display, time }
enum Global: Int { case rotateSeconds, idleMinutes, refreshSeconds, hotkeyToggle, hotkeyNext, banner }
enum Setting: Int { case theme, accent, scale, pipe, language }
enum Switch: Int { case shuffle, startup, startHidden, showOnLaunch, closeToTray, topMost, updates, pictures }
/// What is open next to the card.
enum Bubble: Equatable { case banner, verb, big, small, line(Int), timer, buttons, when, more }

/// A text of the interface in the user's language; see src/lang.rs.
func t(_ s: String, _ args: String...) -> String {
    let text = Texts.known[s] ?? { let v = owned(pl_tr(s)) ?? s; Texts.known[s] = v; return v }()
    return args.enumerated().reduce(text) { $0.replacingOccurrences(of: "{\($1.offset)}", with: $1.element) }
}
enum Texts { static var known: [String: String] = [:] }

struct Options: Decodable {
    let types, times, themes, pipes, accents, tokens, tokenHelp, languages: [String]
    let accentColours: [Int]
    let version: String
}
/// One thing that can be set about a status, and its present value.
struct Setup: Decodable { let label, value: String }
struct Row: Decodable, Identifiable, Equatable {
    let id: Int
    let title, sub, image, app: String
    let mode: Int
    /// On Discord right now; and its time is running because others follow.
    let live, turn: Bool
    var on: Bool { mode != 2 }
}
struct Card: Decodable {
    let kind: Int
    let name, details, state, large, small, largeText, party: String
    let buttons: [String]
    let start, end, now: Int
}
struct Snapshot: Decodable {
    let on: Bool
    let selected, tone: Int
    /// 0 for on, 1 for in turn and 2 for off, like the mode of each row.
    let mode: Int
    let status, every, app, appName, user, username, avatar, ornament, mayShow, memberText: String
    let fields, globals, problems, images, displays: [String]
    let choices, settings, lines, timers: [Int]
    let switches, days: [Bool]
    let turn: Double
    let rows: [Row]
    let view: Card
    let overview: [Setup]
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
    @Published var settings = false
    @Published private(set) var bubble: Bubble?
    private var wake: Timer?
    /// Runs once, shortly after the last key press in a text box.
    private var soon: Timer?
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
            a.messageText = t("Couldn't read your settings, so PresenceLoop stopped to keep them safe.")
            a.informativeText = path
            a.runModal()
            exit(1)
        }
        _ = owned(pl_do("language", 0, Locale.preferredLanguages.first ?? "en"))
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
        Pictures.shared.retry()
        refresh()
    }

    // MARK: Reading and writing single values

    func field(_ f: Field) -> String { s.fields[f.rawValue] }
    func set(_ f: Field, _ v: String) {
        if v == field(f) { return }
        send("field", f.rawValue, String(v.prefix(1000)))
        refresh()
        soon?.invalidate()
        let timer = Timer(timeInterval: 0.8, repeats: false) { _ in Core.shared.apply() }
        RunLoop.main.add(timer, forMode: .common)
        soon = timer
    }
    /// Saves the changes made so far and lets Discord know.
    func apply() {
        soon?.invalidate()
        soon = nil
        act("apply")
    }
    func open(_ b: Bubble?) {
        if b == bubble { return }
        bubble = b
        send("hold", b == nil ? 0 : 1)
        apply()
    }
    func set(_ c: Choice, _ v: Int) {
        send("choice", c.rawValue * 100 + v)
        apply()
    }
    func set(_ g: Global, _ v: String) {
        act("global", g.rawValue, v)
        if g == .hotkeyToggle || g == .hotkeyNext { Hotkeys.update() }
    }
    func set(_ x: Setting, _ v: Int) {
        act("setting", x.rawValue * 100 + v)
        if x == .theme { applyTheme() }
        if x == .language {
            Texts.known = [:]
            refresh()
            AppDelegate.shared.rebuildMenu()
        }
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

    /// Asks Discord for the real banner; see src/account.rs, which also explains what is kept.
    func login() {
        let say = { (text: String) in
            let a = NSAlert()
            a.messageText = text
            a.runModal()
        }
        guard let page = owned(pl_login()).flatMap(URL.init(string:)) else { return say(t("Another program is in the way. Try again in a moment.")) }
        NSWorkspace.shared.open(page)
        let session = URLSession(configuration: .ephemeral)
        let failed = { DispatchQueue.main.async { say(t("Discord didn't answer as expected. Try again later, or paste a link to your banner.")) } }
        func post(_ path: String, _ form: String) -> URLRequest {
            var r = URLRequest(url: URL(string: "https://discord.com/api/v10/oauth2/" + path)!)
            r.httpMethod = "POST"
            r.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
            r.httpBody = Data(form.utf8)
            return r
        }
        DispatchQueue.global().async {
            guard let form = owned(pl_login_wait()) else { return } // the user said no
            session.dataTask(with: post("token", form)) { data, _, _ in
                struct Access: Decodable { let access_token: String }
                guard let token = data.flatMap({ try? JSONDecoder().decode(Access.self, from: $0) })?.access_token else { return failed() }
                var ask = URLRequest(url: URL(string: "https://discord.com/api/v10/users/@me")!)
                ask.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
                session.dataTask(with: ask) { profile, response, _ in
                    // Give the access back whatever happened.
                    let id = form.split(separator: "&").first ?? ""
                    session.dataTask(with: post("token/revoke", "\(id)&token=\(token)")).resume()
                    guard let profile, (response as? HTTPURLResponse)?.statusCode == 200 else { return failed() }
                    let banner = owned(pl_banner(String(decoding: profile, as: UTF8.self))) ?? ""
                    DispatchQueue.main.async {
                        if banner.isEmpty { say(t("Your Discord profile has no banner.")) } else { Core.shared.set(.banner, banner) }
                        AppDelegate.shared.showWindow()
                    }
                }.resume()
            }.resume()
        }
    }

    // MARK: Actions on profiles

    func index(_ id: Int) -> Int? { s.rows.firstIndex { $0.id == id } }
    /// Edits another status, without showing it yet.
    func select(_ id: Int) {
        open(nil)
        settings = false
        if let i = index(id), i != s.selected { act("select", i) }
    }
    func rename() {
        settings = false
        open(.more)
    }
    func newStatus() {
        open(nil)
        settings = false
        act("new")
        open(.line(0))
    }
    func deleteSelected() {
        let a = NSAlert()
        let title = s.rows[s.selected].title
        if s.rows.count < 2 {
            a.messageText = t("This is your only status. Add another one before deleting it.")
            a.runModal()
            return
        }
        a.messageText = t("Delete \"{0}\"? This can't be undone.", title)
        a.alertStyle = .warning
        a.addButton(withTitle: t("Delete")).hasDestructiveAction = true
        a.addButton(withTitle: t("Cancel"))
        if a.runModal() == .alertFirstButtonReturn {
            open(nil)
            act("delete")
        }
    }
    func importDialog() {
        let p = NSOpenPanel()
        p.allowsMultipleSelection = true
        p.message = "PresenceLoop, CustomRP (.tpp, .crp)"
        if p.runModal() == .OK { importFiles(p.urls) }
    }
    func importFiles(_ urls: [URL]) {
        for u in urls {
            let size = (try? u.resourceValues(forKeys: [.fileSizeKey]))?.fileSize ?? .max
            let text = size < 4 << 20 ? (try? Data(contentsOf: u)).map { String(decoding: $0, as: UTF8.self) } : nil
            let name = u.deletingPathExtension().lastPathComponent.replacingOccurrences(of: "\n", with: " ")
            if text.flatMap({ send("import", 0, name + "\n" + $0) }) == nil {
                let a = NSAlert()
                a.messageText = u.lastPathComponent
                a.informativeText = t("That file isn't a PresenceLoop or CustomRP status.")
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
