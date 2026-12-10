import Foundation
import UIKit

/// Where VR Gallery on the PC answers, and the key it gave this phone -- read from
/// the QR code in VR Gallery > Settings > Phone access: http://<pc>:8772/?k=<key>
struct PCLink: Equatable, Codable {
    let base: URL          // http://192.168.1.111:8772
    let key: String

    init?(_ text: String) {
        let s = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let comps = URLComponents(string: s),
              let scheme = comps.scheme?.lowercased(), scheme == "http" || scheme == "https",
              let host = comps.host, !host.isEmpty,
              let key = comps.queryItems?.first(where: { $0.name == "k" })?.value, !key.isEmpty
        else { return nil }
        var b = URLComponents()
        b.scheme = scheme
        b.host = host
        b.port = comps.port
        guard let url = b.url else { return nil }
        self.base = url
        self.key = key
    }

    var hostLabel: String {
        let h = base.host ?? "?"
        if let p = base.port { return "\(h):\(p)" }
        return h
    }

    private static let store = "pcLink"

    static func saved() -> PCLink? {
        guard let data = UserDefaults.standard.data(forKey: store) else { return nil }
        return try? JSONDecoder().decode(PCLink.self, from: data)
    }

    func save() {
        if let data = try? JSONEncoder().encode(self) {
            UserDefaults.standard.set(data, forKey: PCLink.store)
        }
    }

    static func forget() { UserDefaults.standard.removeObject(forKey: store) }
}

enum APIError: Error, LocalizedError {
    case unreachable          // no answer: the PC is off, VR Gallery is closed, another network
    case refused              // the key is old: scan the code again
    case server(String)       // the PC said no, with a reason
    case bad

    var errorDescription: String? {
        switch self {
        case .unreachable: return "Can't reach VR Gallery on your PC. Is it running, and is the phone on the same Wi-Fi?"
        case .refused: return "This phone's link is no longer valid. Scan the QR code in VR Gallery again."
        case .server(let why): return why
        case .bad: return "VR Gallery answered something this app does not understand."
        }
    }
}

/// Every request to the PC: the key as a bearer header, JSON in, JSON out.
struct API {
    let link: PCLink

    static let session: URLSession = {
        let c = URLSessionConfiguration.default
        c.timeoutIntervalForRequest = 12
        c.waitsForConnectivity = false
        c.httpMaximumConnectionsPerHost = 6
        c.urlCache = URLCache(memoryCapacity: 48 << 20, diskCapacity: 400 << 20)
        c.requestCachePolicy = .useProtocolCachePolicy
        return URLSession(configuration: c)
    }()

    func url(_ path: String, _ query: [URLQueryItem] = []) -> URL {
        var c = URLComponents(url: link.base.appendingPathComponent(path), resolvingAgainstBaseURL: false)!
        if !query.isEmpty { c.queryItems = query }
        return c.url!
    }

    func request(_ url: URL) -> URLRequest {
        var r = URLRequest(url: url)
        r.setValue("Bearer \(link.key)", forHTTPHeaderField: "Authorization")
        return r
    }

    func thumbURL(_ id: Int) -> URL { url("t/\(id)") }
    func viewURL(_ id: Int) -> URL { url("v/\(id)") }
    func originalURL(_ id: Int) -> URL { url("o/\(id)") }

    func data(_ url: URL) async throws -> Data {
        let (data, resp): (Data, URLResponse)
        do {
            (data, resp) = try await API.session.data(for: request(url))
        } catch {
            if (error as? URLError)?.code == .cancelled { throw CancellationError() }
            throw APIError.unreachable
        }
        let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
        if code == 403 || code == 429 { throw APIError.refused }
        guard (200..<300).contains(code) else { throw APIError.bad }
        return data
    }

    func get<T: Decodable>(_ path: String, _ query: [URLQueryItem] = [], as: T.Type = T.self) async throws -> T {
        let d = try await data(url(path, query))
        do { return try JSONDecoder().decode(T.self, from: d) } catch { throw APIError.bad }
    }

    func info() async throws -> ServerInfo { try await get("api/info") }
    func home() async throws -> HomeData { try await get("api/home") }
    func worlds() async throws -> [World] { try await get("api/worlds") }
    func people() async throws -> [Person] { try await get("api/people") }
    func albums() async throws -> [Album] { try await get("api/albums") }
    func months() async throws -> [Month] { try await get("api/months") }
    func detail(_ id: Int) async throws -> PhotoDetail { try await get("api/photo/\(id)") }

    func photos(_ q: PhotoQuery, offset: Int, limit: Int = 150) async throws -> PhotoPage {
        try await get("api/photos", q.params + [URLQueryItem(name: "offset", value: String(offset)),
                                                 URLQueryItem(name: "limit", value: String(limit))])
    }

    /// A change on the PC (only when VR Gallery > Settings > Phone access allows it).
    @discardableResult
    func act(_ what: String, ids: [Int], extra: [String: Any] = [:]) async throws -> ActResult {
        var r = request(url("api/act"))
        r.httpMethod = "POST"
        r.setValue("application/json", forHTTPHeaderField: "Content-Type")
        r.setValue("1", forHTTPHeaderField: "X-VRG")      // the server's own header, see phoneweb.do_POST
        var body: [String: Any] = ["do": what, "ids": ids]
        for (k, v) in extra { body[k] = v }
        r.httpBody = try JSONSerialization.data(withJSONObject: body)
        let (data, resp): (Data, URLResponse)
        do { (data, resp) = try await API.session.data(for: r) } catch { throw APIError.unreachable }
        let code = (resp as? HTTPURLResponse)?.statusCode ?? 0
        let out = try? JSONDecoder().decode(ActResult.self, from: data)
        if let out, out.ok { return out }
        if code == 403, out == nil { throw APIError.refused }
        throw APIError.server(out?.error ?? "That did not work.")
    }

    /// The photo saved into a temporary file under its own name -- for sharing and saving.
    func download(_ id: Int, original: Bool, name: String) async throws -> URL {
        let d = try await data(original ? originalURL(id) : viewURL(id))
        let base = (name as NSString).deletingPathExtension
        let ext = original ? (name as NSString).pathExtension : "jpg"
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("share", isDirectory: true)
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let file = dir.appendingPathComponent(base.isEmpty ? "photo-\(id)" : base).appendingPathExtension(ext.isEmpty ? "png" : ext)
        try d.write(to: file, options: .atomic)
        return file
    }
}
