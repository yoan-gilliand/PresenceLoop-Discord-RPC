import AppKit

/// Pictures for the preview, fetched while the window is open. Kept in memory only.
final class Pictures: ObservableObject {
    static let shared = Pictures()
    enum Got { case loading, ready(NSImage), failed }
    @Published private var pictures: [String: Got] = [:]
    /// Pictures uploaded to a Discord application: name and number.
    @Published private var lists: [String: [Asset]] = [:]
    struct Asset: Decodable { let id, name: String }

    private let session: URLSession = {
        let c = URLSessionConfiguration.ephemeral
        c.timeoutIntervalForRequest = 20
        c.httpShouldSetCookies = false
        return URLSession(configuration: c)
    }()

    private func load(_ url: URL, _ max: Int, _ done: @escaping (Data?) -> Void) {
        session.dataTask(with: url) { data, response, _ in
            let ok = (response as? HTTPURLResponse)?.statusCode == 200
            DispatchQueue.main.async { done(ok && (data?.count ?? .max) <= max ? data : nil) }
        }.resume()
    }

    /// The picture behind a link, or behind the name of one uploaded to application `app`.
    func find(_ app: String, _ key: String) -> Got {
        guard Core.shared.isOn(.pictures), !key.isEmpty, !key.contains("{") else { return .failed }
        let link = key.contains("://") ? key : uploaded(app).first { $0.name == key }.map { "https://cdn.discordapp.com/app-assets/\(app)/\($0.id).png?size=256" }
        guard let link, let url = URL(string: link), url.scheme == "https" else { return .failed }
        if let g = pictures[link] { return g }
        // Called while the window is being drawn, so the change has to wait a moment.
        DispatchQueue.main.async {
            guard self.pictures[link] == nil else { return }
            if self.pictures.count > 150 { self.pictures = [:] }
            self.pictures[link] = .loading
            self.load(url, 12 << 20) { data in
                self.pictures[link] = data.flatMap { NSImage(data: $0) }.map { .ready($0) } ?? .failed
            }
        }
        return .loading
    }
    /// Pictures uploaded to the application, once they have arrived.
    func uploaded(_ app: String) -> [Asset] {
        // The built-in application has none to offer.
        guard Core.shared.isOn(.pictures), !app.isEmpty, Core.shared.s.fields[Field.appId.rawValue] == app else { return lists[app] ?? [] }
        if let l = lists[app] { return l }
        DispatchQueue.main.async {
            guard self.lists[app] == nil, let url = URL(string: "https://discord.com/api/v9/oauth2/applications/\(app)/assets") else { return }
            self.lists[app] = []
            self.load(url, 2 << 20) { data in
                self.lists[app] = data.flatMap { try? JSONDecoder().decode([Asset].self, from: $0) } ?? []
            }
        }
        return []
    }
    /// Tries again what didn't load, when the window is opened.
    func retry() {
        pictures = pictures.filter { if case .failed = $0.value { return false } else { return true } }
    }
}
