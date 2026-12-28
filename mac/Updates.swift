import AppKit

/// Optional updates from this project's GitHub releases. Apart from Pictures.swift, the only Mac code that uses the internet.
/// Nothing is downloaded or replaced until the user asks for it.
final class Updates: ObservableObject {
    static let shared = Updates()
    enum State: Equatable {
        case unknown, current, downloading
        case available(version: String, hash: String)
        case failed(String)
    }
    @Published private(set) var state = State.unknown
    private var timer: Timer?
    /// The user pressed "Later"; opening the window brings the question back.
    @Published var later = false
    private var checked = Date.distantPast
    private var asked = false
    private let launched = ProcessInfo.processInfo.systemUptime

    #if PL_TEST
    private let releases = ProcessInfo.processInfo.environment["PL_RELEASES"]!
    #else
    private let releases = "https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases"
    #endif
    static let page = URL(string: "https://github.com/yoan-gilliand/PresenceLoop-Discord-RPC/releases/latest")!

    /// Title of the page about the update, unless the user said "Later".
    var asking: String? {
        if later { return nil }
        if case .available(let v, _) = state { return t("PresenceLoop {0} is ready", v) }
        return label
    }
    /// The window is being opened.
    func opened() {
        later = false
        if checked != .distantPast, checked.timeIntervalSinceNow < -1800 { schedule(now: true) }
    }
    /// Text of the update button, or nil when there is nothing to offer.
    var label: String? {
        switch state {
        case .available(let v, _): return t("Update to {0}", v)
        case .downloading: return t("Updating...")
        default: return nil
        }
    }

    /// Looks once now (or shortly after launch) and then every six hours, but only while the setting is on.
    func schedule(now: Bool) {
        timer?.invalidate()
        timer = nil
        guard Core.shared.isOn(.updates) else { return }
        if now { check() }
        wait(now ? 6 * 3600 : 3)
    }
    private func wait(_ seconds: Double) {
        timer?.invalidate()
        let t = Timer(timeInterval: seconds, repeats: false) { _ in Updates.shared.schedule(now: true) }
        t.tolerance = seconds / 10
        RunLoop.main.add(t, forMode: .common)
        timer = t
    }

    private func get(_ path: String, _ done: @escaping (Result<Data, Error>) -> Void) {
        var r = URLRequest(url: URL(string: releases + path)!)
        r.cachePolicy = .reloadIgnoringLocalCacheData
        URLSession.shared.dataTask(with: r) { data, response, error in
            DispatchQueue.main.async {
                let code = (response as? HTTPURLResponse)?.statusCode ?? 200
                if let data, error == nil, code == 200 {
                    done(.success(data))
                } else {
                    done(.failure(error ?? Problem("GitHub answered with error \(code).")))
                }
            }
        }.resume()
    }
    struct Problem: LocalizedError {
        let errorDescription: String?
        init(_ s: String) { errorDescription = s }
    }

    private func check() {
        if state == .downloading { return }
        checked = Date()
        get("/latest/download/latest-mac.txt") { r in
            switch r {
            case .failure(let e):
                self.state = .failed(e.localizedDescription)
                self.wait(600) // often there is no network yet right after the computer starts
            case .success(let d):
                let found = (Core.shared.send("newer", 0, String(decoding: d.prefix(4096), as: UTF8.self)) ?? "").split(separator: " ").map(String.init)
                self.state = found.count == 2 ? .available(version: found[0], hash: found[1]) : .current
                if found.count == 2 {
                    AppDelegate.shared.updateMenuBarIcon()
                    #if PL_TEST
                    self.install()
                    #else
                    // The window does the asking: it opens by itself right after launch, but doesn't get in the way later on.
                    if !self.asked && ProcessInfo.processInfo.systemUptime - self.launched < 900 {
                        self.asked = true
                        AppDelegate.shared.showWindow()
                    } else {
                        NSApp.requestUserAttention(.informationalRequest)
                    }
                    #endif
                }
            }
        }
    }

    func install() {
        guard case .available(let version, let hash) = state else { return }
        state = .downloading
        later = false
        Core.shared.open(nil)
        get("/download/v\(version)/PresenceLoop-mac.zip") { r in
            do {
                try self.replace(with: try r.get(), hash: hash)
            } catch {
                self.state = .failed(error.localizedDescription)
                #if PL_TEST
                print("UPDATE FAILED: \(error.localizedDescription)")
                exit(3)
                #else
                let a = NSAlert()
                a.messageText = "The update wasn't installed."
                a.informativeText = error.localizedDescription
                a.addButton(withTitle: "Open download page")
                a.addButton(withTitle: "Cancel")
                if a.runModal() == .alertFirstButtonReturn { NSWorkspace.shared.open(Self.page) }
                #endif
            }
        }
    }

    private func replace(with zip: Data, hash: String) throws {
        let actual = zip.withUnsafeBytes { owned(pl_sha256($0.bindMemory(to: UInt8.self).baseAddress, zip.count)) }
        guard actual == hash else { throw Problem("The download doesn't match the release.") }
        let app = Bundle.main.bundleURL
        if app.path.contains("/AppTranslocation/") {
            throw Problem("Move PresenceLoop to your Applications folder, open it from there, and try again.")
        }
        let fm = FileManager.default
        let work = try fm.url(for: .itemReplacementDirectory, in: .userDomainMask, appropriateFor: app, create: true)
        defer { try? fm.removeItem(at: work) }
        let file = work.appendingPathComponent("update.zip")
        try zip.write(to: file)
        let unzip = Process()
        unzip.executableURL = URL(fileURLWithPath: "/usr/bin/ditto")
        unzip.arguments = ["-x", "-k", file.path, work.path]
        try unzip.run()
        unzip.waitUntilExit()
        let new = work.appendingPathComponent("PresenceLoop.app")
        guard unzip.terminationStatus == 0, Bundle(url: new)?.bundleIdentifier == Bundle.main.bundleIdentifier else {
            throw Problem("The download is damaged.")
        }
        Core.shared.send("save")
        _ = try fm.replaceItemAt(app, withItemAt: new)
        let c = NSWorkspace.OpenConfiguration()
        c.createsNewApplicationInstance = true
        c.arguments = AppDelegate.shared.isWindowVisible ? [] : ["--hidden"]
        NSWorkspace.shared.openApplication(at: app, configuration: c) { _, _ in
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
    }
}
