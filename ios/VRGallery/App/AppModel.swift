import SwiftUI
import Combine

/// A change made from this phone that every list on screen should show at once.
enum PhotoChange {
    case favorite([Int], Bool)
    case gone([Int])
    case albumsChanged
}

@MainActor
final class AppModel: ObservableObject {
    enum Status: Equatable { case checking, ok, unreachable, refused }

    @Published private(set) var link: PCLink?
    @Published private(set) var info: ServerInfo?
    @Published private(set) var status: Status = .checking
    @Published var showScanner = false
    @Published var toast: String?

    /// Lists listen here, so a favorite or a deletion shows everywhere at once.
    let changes = PassthroughSubject<PhotoChange, Never>()

    private var toastTask: Task<Void, Never>?

    /// The simulator job's launch arguments (.github/workflows/ios.yml): `-vrgLink <link>` pairs
    /// without saving anything, `-vrgScreen <name>` opens one state for its screenshot. A phone
    /// never starts the app with them.
    static let screen = UserDefaults.standard.string(forKey: "vrgScreen") ?? ""

    init() {
        if let s = UserDefaults.standard.string(forKey: "vrgLink"), let l = PCLink(s) {
            link = l
        } else {
            link = PCLink.saved()
        }
        if link != nil { Task { await check() } }
    }

    var api: API? { link.map(API.init) }
    var canEdit: Bool { info?.edit ?? false }
    var pcName: String { info?.name ?? "VR Gallery" }

    /// A code from the scanner or a pasted link. Saved only once the PC answers to it.
    func use(_ text: String) async -> String? {
        guard let l = PCLink(text) else { return "That is not a VR Gallery link. Use the code in VR Gallery > Settings > Phone access." }
        let api = API(link: l)
        do {
            let i = try await api.info()
            l.save()
            link = l
            info = i
            status = .ok
            showScanner = false
            Haptics.success()
            return nil
        } catch {
            Haptics.error()
            return (error as? APIError)?.errorDescription ?? error.localizedDescription
        }
    }

    func check() async {
        guard let api else { return }
        status = .checking
        do {
            info = try await api.info()
            status = .ok
        } catch APIError.refused {
            status = .refused
        } catch {
            status = .unreachable
        }
    }

    func forget() {
        PCLink.forget()
        link = nil
        info = nil
        status = .checking
    }

    /// An error from any screen: a refused key sends the phone back to pairing.
    func handle(_ error: Error) {
        if error is CancellationError { return }
        let e = error as? APIError
        if e == .refused { status = .refused; return }
        if e == .unreachable { status = .unreachable }
        say(e?.errorDescription ?? error.localizedDescription)
    }

    func say(_ text: String) {
        toastTask?.cancel()
        withAnimation(.spring(response: 0.35, dampingFraction: 0.85)) { toast = text }
        toastTask = Task {
            try? await Task.sleep(nanoseconds: 2_600_000_000)
            if Task.isCancelled { return }
            withAnimation(.easeOut(duration: 0.25)) { toast = nil }
        }
    }

    // MARK: changes on the PC

    func setFavorite(_ ids: [Int], _ on: Bool) async -> Bool {
        guard let api, !ids.isEmpty else { return false }
        changes.send(.favorite(ids, on))             // at once; undone if the PC says no
        do {
            try await api.act("fav", ids: ids, extra: ["on": on])
            Haptics.tap()
            return true
        } catch {
            changes.send(.favorite(ids, !on))
            handle(error)
            return false
        }
    }

    func rate(_ id: Int, _ stars: Int) async -> Bool {
        guard let api else { return false }
        do {
            try await api.act("rate", ids: [id], extra: ["stars": stars])
            Haptics.tap()
            return true
        } catch { handle(error); return false }
    }

    func addToAlbum(_ ids: [Int], album: Album) async -> Bool {
        guard let api else { return false }
        do {
            try await api.act("album_add", ids: ids, extra: ["album": album.id])
            changes.send(.albumsChanged)
            say(ids.count == 1 ? "Added to \(album.name)" : "\(ids.count) photos added to \(album.name)")
            Haptics.success()
            return true
        } catch { handle(error); return false }
    }

    func newAlbum(_ name: String, with ids: [Int]) async -> Bool {
        guard let api else { return false }
        do {
            try await api.act("album_new", ids: ids, extra: ["name": name])
            changes.send(.albumsChanged)
            say("Added to \(name)")
            Haptics.success()
            return true
        } catch { handle(error); return false }
    }

    func removeFromAlbum(_ ids: [Int], album: Int) async -> Bool {
        guard let api else { return false }
        do {
            try await api.act("album_remove", ids: ids, extra: ["album": album])
            changes.send(.gone(ids))                 // gone from this album's list
            changes.send(.albumsChanged)
            Haptics.tap()
            return true
        } catch { handle(error); return false }
    }

    /// Into the Recycle Bin on the PC -- never deleted outright; restorable there.
    func recycle(_ ids: [Int]) async -> [Int] {
        guard let api, !ids.isEmpty else { return [] }
        do {
            let out = try await api.act("recycle", ids: ids)
            let gone = out.removed ?? []
            changes.send(.gone(gone))
            say(gone.count == 1 ? "Moved to the Recycle Bin" : "\(gone.count) moved to the Recycle Bin")
            Haptics.success()
            return gone
        } catch { handle(error); return [] }
    }
}

enum Haptics {
    static func tap() { UIImpactFeedbackGenerator(style: .light).impactOccurred() }
    static func success() { UINotificationFeedbackGenerator().notificationOccurred(.success) }
    static func error() { UINotificationFeedbackGenerator().notificationOccurred(.error) }
}
