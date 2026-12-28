import SwiftUI

final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate, NSMenuDelegate {
    static let shared = AppDelegate()
    static let title = "PresenceLoop - Custom Discord Rich Presence (RPC)"
    private var window: NSWindow!
    private var item: NSStatusItem!
    private let core = Core.shared

    var isWindowVisible: Bool { window.isVisible }

    func applicationDidFinishLaunching(_ n: Notification) {
        NSApp.mainMenu = mainMenu()
        core.applyTheme()

        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 987, height: 610), styleMask: [.titled, .closable, .miniaturizable], backing: .buffered, defer: false)
        window.title = Self.title
        window.contentView = NSHostingView(rootView: RootView())
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.center()
        window.setFrameAutosaveName("main")
        applyLevel()

        item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        updateMenuBarIcon()
        let menu = NSMenu()
        menu.delegate = self
        item.menu = menu

        // The user may have changed the login item in System Settings.
        if core.isOn(.startup) != LoginItem.enabled { core.send("switch", Switch.startup.rawValue) }
        core.start()
        Hotkeys.update()
        Updates.shared.schedule(now: false)
        if !CommandLine.arguments.contains("--hidden") && !core.isOn(.startHidden) { showWindow() } else { NSApp.setActivationPolicy(.accessory) }
        NSWorkspace.shared.notificationCenter.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in Core.shared.evaluate() }
        if let path = CommandLine.value(after: "--snapshot") { snapshot(to: path) }
    }

    func applicationShouldHandleReopen(_ a: NSApplication, hasVisibleWindows: Bool) -> Bool {
        showWindow()
        return false
    }
    func applicationShouldTerminateAfterLastWindowClosed(_ a: NSApplication) -> Bool { !core.isOn(.closeToTray) }
    func application(_ a: NSApplication, open urls: [URL]) { core.importFiles(urls) }
    func applicationWillTerminate(_ n: Notification) {
        core.send("quit")
        Thread.sleep(forTimeInterval: 0.1) // lets the goodbye to Discord go out
    }

    func rebuildMenu() { NSApp.mainMenu = mainMenu() }
    @objc func showWindow() {
        if !window.isVisible { Updates.shared.opened() }
        NSApp.setActivationPolicy(.regular)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }
    func applyLevel() { window.level = core.isOn(.topMost) ? .floating : .normal }
    func windowWillClose(_ n: Notification) {
        core.open(nil)
        core.send("save")
        core.setVisible(false)
        if core.isOn(.closeToTray) { NSApp.setActivationPolicy(.accessory) } // no Dock icon while hidden
    }
    func windowDidChangeOcclusionState(_ n: Notification) { core.setVisible(window.occlusionState.contains(.visible)) }

    /// The logo's open ring and dot, drawn as a template so it follows the menu bar's colours.
    func updateMenuBarIcon() {
        let update = Updates.shared.label != nil
        let i = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
            let p = NSBezierPath()
            p.lineWidth = 2.4
            p.lineCapStyle = .round
            p.appendArc(withCenter: NSPoint(x: 9, y: 9), radius: 6, startAngle: 5, endAngle: -95)
            NSColor.black.setStroke()
            p.stroke()
            NSColor.black.setFill()
            NSBezierPath(ovalIn: NSRect(x: 11.2, y: 2.4, width: 4.4, height: 4.4)).fill()
            if update { NSBezierPath(ovalIn: NSRect(x: 13, y: 13, width: 5, height: 5)).fill() }
            return true
        }
        i.isTemplate = true
        item.button?.image = i
        item.button?.setAccessibilityLabel("PresenceLoop")
    }

    // MARK: The menu bar menu

    func menuNeedsUpdate(_ menu: NSMenu) {
        core.refresh()
        menu.removeAllItems()
        let status = NSMenuItem(title: core.s.status, action: nil, keyEquivalent: "")
        status.isEnabled = false
        menu.addItem(status)
        menu.addItem(.separator())
        for (i, r) in core.s.rows.prefix(40).enumerated() {
            let m = add(menu, r.title, #selector(showProfile(_:)))
            m.tag = i
            m.state = r.showing ? .on : .off
        }
        menu.addItem(.separator())
        add(menu, core.s.on ? t("Hide my status") : t("Show my status"), #selector(toggleStatus))
        add(menu, t("Next status"), #selector(nextProfile))
        add(menu, t("Open PresenceLoop"), #selector(showWindow))
        if let l = Updates.shared.label { add(menu, l, #selector(update)) }
        menu.addItem(.separator())
        menu.addItem(withTitle: t("Quit PresenceLoop"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
    }
    @discardableResult
    private func add(_ m: NSMenu, _ title: String, _ action: Selector, _ key: String = "") -> NSMenuItem {
        let i = m.addItem(withTitle: title, action: action, keyEquivalent: key)
        i.target = self
        return i
    }
    @objc private func showProfile(_ m: NSMenuItem) { core.act("show", m.tag) }
    @objc private func toggleStatus() { core.act("on", core.s.on ? 0 : 1) }
    @objc private func nextProfile() { core.act("next") }
    @objc private func update() { Updates.shared.install() }
    @objc private func newProfile() { showWindow(); core.newStatus() }
    @objc private func importProfile() { core.importDialog() }
    @objc private func saveAndShow() { core.act("saveshow") }
    @objc private func duplicate() { core.act("duplicate") }
    @objc private func openSettings() { core.open(nil); core.settings = true; showWindow() }
    @objc private func openFolder() { core.send("save"); NSWorkspace.shared.open(core.settingsFolder) }

    private func mainMenu() -> NSMenu {
        let bar = NSMenu()
        func sub(_ title: String) -> NSMenu {
            let m = NSMenu(title: title)
            let i = bar.addItem(withTitle: title, action: nil, keyEquivalent: "")
            i.submenu = m
            return m
        }
        let app = sub("PresenceLoop")
        app.addItem(withTitle: t("About PresenceLoop"), action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        app.addItem(.separator())
        add(app, t("Settings"), #selector(openSettings), ",")
        add(app, t("Settings folder"), #selector(openFolder))
        app.addItem(.separator())
        app.addItem(withTitle: t("Hide PresenceLoop"), action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: t("Quit PresenceLoop"), action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let profile = sub(t("Status"))
        add(profile, t("New status"), #selector(newProfile), "n")
        add(profile, t("Import statuses"), #selector(importProfile), "o")
        add(profile, t("Duplicate"), #selector(duplicate), "d")
        add(profile, t("Show now"), #selector(saveAndShow), "s")
        add(profile, t("Next status"), #selector(nextProfile), "]")
        let edit = sub(t("Edit"))
        edit.addItem(withTitle: t("Undo"), action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: t("Redo"), action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(.separator())
        edit.addItem(withTitle: t("Cut"), action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: t("Copy"), action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: t("Paste"), action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: t("Select All"), action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        let win = sub(t("Window"))
        win.addItem(withTitle: t("Minimize"), action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        win.addItem(withTitle: t("Close"), action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        NSApp.windowsMenu = win
        return bar
    }

    /// `--snapshot folder` saves a picture of every bubble and quits; used by the automatic checks.
    private func snapshot(to folder: String) {
        let c = core
        let today = (Calendar.current.component(.weekday, from: Date()) + 5) % 7
        func say(_ s: String) { print("CHECK \(s) | \(c.s.mayShow) | \(c.s.status) | days=\(c.field(.days)) hours=\(c.field(.hours)) programs=\(c.field(.programs))"); fflush(stdout) }
        func day(_ d: Int) { c.send("day", d); c.apply() }
        func hours(_ h: String) { c.set(.hours, h); c.apply() }
        var steps: [(String, () -> Void)] = [
            ("window", {}), ("m0", { c.open(.more); say("none") }),
            ("m1", { day((today + 1) % 7); say("tomorrow only: wait") }),
            ("m2", { day(today); say("today too: show") }),
            ("m3", { (0..<7).filter { !c.s.days[$0] }.forEach(day); say("all seven: no condition") }),
            ("m4", { day(today); say("all but today: wait") }),
            ("m5", { (0..<7).filter { c.s.days[$0] }.forEach(day); say("none left: no condition") }),
            ("m6", { hours("00:00-24:00"); say("all day: show") }),
            ("m7", { hours("09:00-09:00"); say("equal ends: show") }),
            ("m8", { hours(""); c.set(.programs, "PresenceLoop"); c.apply(); say("open app: show") }),
            ("m9", { c.set(.programs, "Not Running"); c.apply(); say("closed app: wait") }),
            ("p0", { c.set(.programs, ""); hours("22:00-02:00"); c.open(.more) }),
            ("p1", { hours("9-17, 20-22"); c.open(.more) }),
            ("p2", { hours(""); c.set(.start, "2026-12-28 20:30"); c.set(.end, "2026-12-30 22:45"); c.set(Choice.time, 5); c.open(.timer) }),
            ("p3", { c.set(Choice.time, 7); c.set(.minutes, "95") }),
            ("p4", { c.set(Setting.language, 2); c.open(.more); hours("22:00-02:00") }),
            ("p5", { c.set(Setting.language, 3); hours("") }),
            ("p6", { c.set(Setting.language, 7) }),
            ("p7", { c.set(Setting.language, 2); c.open(.big) }),
            ("n0", { c.set(.programs, ""); c.apply(); say("none") }),
        ]
        func next() {
            guard !steps.isEmpty else { return NSApp.terminate(nil) }
            let (name, go) = steps.removeFirst()
            go()
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.2) {
                let v = self.window.contentView!
                let r = v.bitmapImageRepForCachingDisplay(in: v.bounds)!
                v.cacheDisplay(in: v.bounds, to: r)
                try? r.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(name).png"))
                next()
            }
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 3) { next() }
    }
}

signal(SIGPIPE, SIG_IGN)
let app = NSApplication.shared
app.delegate = AppDelegate.shared
app.run()
