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

    @objc func showWindow() {
        NSApp.setActivationPolicy(.regular)
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
    }
    func applyLevel() { window.level = core.isOn(.topMost) ? .floating : .normal }
    func windowWillClose(_ n: Notification) {
        core.send("save")
        core.setVisible(false)
        if core.isOn(.closeToTray) { NSApp.setActivationPolicy(.accessory) } // no Dock icon while hidden
    }
    func windowDidChangeOcclusionState(_ n: Notification) { core.setVisible(window.occlusionState.contains(.visible)) }

    /// The logo's "P" loop, drawn as a template so it follows the menu bar's colours.
    func updateMenuBarIcon() {
        let update = Updates.shared.label != nil
        let i = NSImage(size: NSSize(width: 18, height: 18), flipped: false) { _ in
            let p = NSBezierPath()
            p.lineWidth = 2
            p.lineCapStyle = .round
            p.lineJoinStyle = .round
            p.move(to: NSPoint(x: 5, y: 2.5))
            p.line(to: NSPoint(x: 5, y: 11))
            p.appendArc(withCenter: NSPoint(x: 9.5, y: 11), radius: 4.5, startAngle: 180, endAngle: -90, clockwise: true)
            NSColor.black.setStroke()
            p.stroke()
            NSColor.black.setFill()
            NSBezierPath(ovalIn: NSRect(x: 8, y: 9.5, width: 3, height: 3)).fill()
            if update { NSBezierPath(ovalIn: NSRect(x: 13, y: 1, width: 5, height: 5)).fill() }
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
        add(menu, core.s.on ? "Turn Status Off" : "Turn Status On", #selector(toggleStatus))
        add(menu, "Next Profile", #selector(nextProfile))
        add(menu, "Open PresenceLoop", #selector(showWindow))
        if let l = Updates.shared.label { add(menu, l, #selector(update)) }
        menu.addItem(.separator())
        menu.addItem(withTitle: "Quit PresenceLoop", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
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
    @objc private func newProfile() { core.act("new"); core.rename() }
    @objc private func importProfile() { core.importDialog() }
    @objc private func saveAndShow() { core.act("saveshow") }
    @objc private func duplicate() { core.act("duplicate") }
    @objc private func openSettings() { core.page = .settings; showWindow() }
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
        app.addItem(withTitle: "About PresenceLoop", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        app.addItem(.separator())
        add(app, "Settings...", #selector(openSettings), ",")
        add(app, "Show Settings File in Finder", #selector(openFolder))
        app.addItem(.separator())
        app.addItem(withTitle: "Hide PresenceLoop", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: "Quit PresenceLoop", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let profile = sub("Profile")
        add(profile, "New", #selector(newProfile), "n")
        add(profile, "Import...", #selector(importProfile), "o")
        add(profile, "Duplicate", #selector(duplicate), "d")
        add(profile, "Save and Show", #selector(saveAndShow), "s")
        add(profile, "Next Profile", #selector(nextProfile), "]")
        let edit = sub("Edit")
        edit.addItem(withTitle: "Undo", action: Selector(("undo:")), keyEquivalent: "z")
        edit.addItem(withTitle: "Redo", action: Selector(("redo:")), keyEquivalent: "Z")
        edit.addItem(.separator())
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        let win = sub("Window")
        win.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        win.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        NSApp.windowsMenu = win
        return bar
    }

    /// `--snapshot folder` saves a picture of every page and quits; used by the automatic checks.
    private func snapshot(to folder: String) {
        var pages: [Page] = [.text, .images, .timer, .rules, .settings]
        func next() {
            guard !pages.isEmpty else { return NSApp.terminate(nil) }
            let p = pages.removeFirst()
            core.page = p
            DispatchQueue.main.asyncAfter(deadline: .now() + 1.5) {
                let v = self.window.contentView!
                let r = v.bitmapImageRepForCachingDisplay(in: v.bounds)!
                v.cacheDisplay(in: v.bounds, to: r)
                try? r.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: folder).appendingPathComponent("\(p).png"))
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
