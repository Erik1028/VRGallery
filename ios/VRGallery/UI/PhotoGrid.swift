import SwiftUI
import Combine

/// One list of photos from the PC, a page at a time, grouped by day.
@MainActor
final class PhotoList: ObservableObject {
    let query: PhotoQuery
    @Published private(set) var items: [PhotoItem] = []
    @Published private(set) var total = 0
    @Published private(set) var loading = false
    @Published private(set) var failed = false
    @Published private(set) var days: [Day] = []
    private(set) var done = false
    private var bag: AnyCancellable?

    struct Day: Identifiable {
        let id: String              // YYYY-MM-DD
        var items: [PhotoItem]
    }

    init(_ query: PhotoQuery) { self.query = query }

    func attach(_ model: AppModel) {
        guard bag == nil else { return }
        bag = model.changes.sink { [weak self] change in self?.apply(change) }
    }

    func reload(_ api: API?) async {
        items = []; days = []; total = 0; done = false; failed = false
        await more(api)
    }

    func more(_ api: API?) async {
        guard let api, !loading, !done else { return }
        loading = true
        defer { loading = false }
        do {
            let page = try await api.photos(query, offset: items.count)
            total = page.total
            items.append(contentsOf: page.items)
            done = items.count >= total || page.items.isEmpty
            regroup()
            failed = false
        } catch {
            failed = true
        }
    }

    func moreIfNeeded(after item: PhotoItem, _ api: API?) {
        guard !done, !loading, let i = items.firstIndex(where: { $0.id == item.id }), i >= items.count - 30 else { return }
        Task { await more(api) }
    }

    private func regroup() {
        var out: [Day] = []
        for it in items {
            if out.last?.id == it.d { out[out.count - 1].items.append(it) } else { out.append(Day(id: it.d, items: [it])) }
        }
        days = out
    }

    private func apply(_ change: PhotoChange) {
        switch change {
        case .favorite(let ids, let on):
            let set = Set(ids)
            var hit = false
            for i in items.indices where set.contains(items[i].id) { items[i].f = on; hit = true }
            if query == .favorites && !on {
                items.removeAll { set.contains($0.id) }
                total = max(0, total - ids.count)
            }
            if hit { regroup() }
        case .gone(let ids):
            let set = Set(ids)
            let before = items.count
            items.removeAll { set.contains($0.id) }
            if items.count != before { total = max(0, total - (before - items.count)); regroup() }
        case .albumsChanged:
            break
        }
    }
}

/// The grid itself: days with sticky headers, square tiles, pinch to change how many to a row.
struct PhotoGrid: View {
    @EnvironmentObject var model: AppModel
    @ObservedObject var list: PhotoList
    var header: AnyView? = nil
    var emptyTitle = "No photos yet"
    var emptyText = ""

    @AppStorage("gridColumns") private var columns = 3
    @State private var viewer: ViewerStart?
    @State private var selecting = false
    @State private var picked = Set<Int>()
    @State private var pinch: CGFloat = 1
    @State private var albumFor: [Int]?
    @State private var confirmRecycle: [Int]?
    @State private var sharing: ShareItems?
    @Namespace private var zoom

    var body: some View {
        ScrollView {
            if let header { header }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 2), count: columns),
                      spacing: 2, pinnedViews: [.sectionHeaders]) {
                ForEach(list.days) { day in
                    Section(header: DayHeader(day: day.id, count: day.items.count)) {
                        ForEach(day.items) { item in tile(item) }
                    }
                }
            }
            .scaleEffect(pinch, anchor: .center)
            footer
        }
        .simultaneousGesture(
            MagnificationGesture()
                .onChanged { v in pinch = min(1.15, max(0.85, v)) }
                .onEnded { v in
                    withAnimation(Theme.spring) {
                        pinch = 1
                        if v > 1.12 { columns = max(2, columns - 1) } else if v < 0.88 { columns = min(6, columns + 1) }
                    }
                    Haptics.tap()
                }
        )
        .refreshable { await list.reload(model.api) }
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                Button(selecting ? "Done" : "Select") {
                    withAnimation(Theme.snappy) { selecting.toggle(); picked.removeAll() }
                }
                .disabled(list.items.isEmpty)
            }
        }
        .safeAreaInset(edge: .bottom) {
            if selecting { selectionBar.transition(.move(edge: .bottom).combined(with: .opacity)) }
        }
        .hideTabBar(selecting)
        .fullScreenCover(item: $viewer) { start in
            ViewerView(list: list, start: start.index)
                .environmentObject(model)
                .zoomTransition(start.id, in: zoom)
        }
        .sheet(item: Binding(get: { albumFor.map(IDs.init) }, set: { albumFor = $0?.ids })) { ids in
            AlbumPicker(ids: ids.ids) { selecting = false; picked.removeAll() }
                .environmentObject(model)
        }
        .sheet(item: $sharing) { s in ShareSheet(items: s.urls) }
        .confirmationDialog(recycleTitle, isPresented: Binding(get: { confirmRecycle != nil }, set: { if !$0 { confirmRecycle = nil } }),
                            titleVisibility: .visible) {
            Button("Move to Recycle Bin", role: .destructive) {
                let ids = confirmRecycle ?? []
                Task { _ = await model.recycle(ids); selecting = false; picked.removeAll() }
            }
        } message: { Text("On your PC. You can restore from there.") }
        .task {
            list.attach(model)
            if list.items.isEmpty { await list.more(model.api) }
            simulatorScreen()
        }
    }

    private static var screenShown = false

    /// For the simulator job's screenshots only (see AppModel.screen).
    private func simulatorScreen() {
        guard list.query == .all, !PhotoGrid.screenShown, !list.items.isEmpty else { return }
        switch AppModel.screen {
        case "select":
            PhotoGrid.screenShown = true
            selecting = true
            picked = Set(list.items.prefix(3).map(\.id))
        case "viewer", "info":
            PhotoGrid.screenShown = true
            viewer = ViewerStart(id: list.items[0].id, index: 0)
        default:
            break
        }
    }

    private var albumID: Int? {
        if case .album(let id, _) = list.query { return id }
        return nil
    }

    private var recycleTitle: String {
        let n = confirmRecycle?.count ?? 0
        return n == 1 ? "Move this photo to the Recycle Bin?" : "Move \(n) photos to the Recycle Bin?"
    }

    @ViewBuilder
    private func tile(_ item: PhotoItem) -> some View {
        Button {
            if selecting {
                if picked.contains(item.id) { picked.remove(item.id) } else { picked.insert(item.id) }
                Haptics.tap()
            } else if let i = list.items.firstIndex(of: item) {
                viewer = ViewerStart(id: item.id, index: i)
            }
        } label: {
            Tile(item: item, selecting: selecting, picked: picked.contains(item.id))
        }
        .buttonStyle(PressStyle())
        .zoomSource(item.id, in: zoom)
        .contextMenu { if !selecting { menu(for: item) } }
        .onAppear { list.moreIfNeeded(after: item, model.api) }
    }

    @ViewBuilder
    private func menu(for item: PhotoItem) -> some View {
        Button { share([item.id], original: false) } label: { Label("Share", systemImage: "square.and.arrow.up") }
        Button { Task { await Saver.save([item], model: model) } } label: { Label("Save to Photos", systemImage: "square.and.arrow.down") }
        if model.canEdit {
            Button { Task { _ = await model.setFavorite([item.id], !item.f) } } label: {
                Label(item.f ? "Remove from Favorites" : "Favorite", systemImage: item.f ? "heart.slash" : "heart")
            }
            Button { albumFor = [item.id] } label: { Label("Add to Album", systemImage: "rectangle.stack.badge.plus") }
            if let aid = albumID {
                Button { Task { _ = await model.removeFromAlbum([item.id], album: aid) } } label: {
                    Label("Remove from this Album", systemImage: "rectangle.stack.badge.minus")
                }
            }
            Divider()
            Button(role: .destructive) { confirmRecycle = [item.id] } label: { Label("Move to Recycle Bin", systemImage: "trash") }
        }
    }

    private var selectionBar: some View {
        GlassGroup(spacing: 8) {
            HStack(spacing: 8) {
                Text(picked.isEmpty ? "Select photos" : Words.count(picked.count, "photo"))
                    .font(.subheadline.weight(.semibold))
                    .padding(.horizontal, 16)
                    .frame(height: 46)
                    .glassSurface(Capsule())
                Spacer(minLength: 0)
                GlassIconButton(systemName: "square.and.arrow.up", label: "Share") { share(Array(picked), original: false) }
                if model.canEdit {
                    GlassIconButton(systemName: "heart", label: "Favorite") {
                        let ids = Array(picked)
                        let on = !list.items.filter { picked.contains($0.id) }.allSatisfy(\.f)
                        Task { if await model.setFavorite(ids, on) { selecting = false; picked.removeAll() } }
                    }
                    GlassIconButton(systemName: "rectangle.stack.badge.plus", label: "Add to Album") { albumFor = Array(picked) }
                    GlassIconButton(systemName: "trash", activeColor: Theme.danger, label: "Recycle Bin") { confirmRecycle = Array(picked) }
                }
            }
        }
        .disabled(picked.isEmpty)
        .padding(.horizontal, 14)
        .padding(.bottom, 6)
    }

    private func share(_ ids: [Int], original: Bool) {
        guard let api = model.api, !ids.isEmpty else { return }
        let names = Dictionary(uniqueKeysWithValues: list.items.map { ($0.id, "VRChat \($0.t.prefix(19).replacingOccurrences(of: ":", with: "-"))") })
        model.say(ids.count == 1 ? "Getting the photo…" : "Getting \(ids.count) photos…")
        Task {
            var urls: [URL] = []
            for id in ids.prefix(60) {
                if let u = try? await api.download(id, original: original, name: names[id] ?? "photo-\(id)") { urls.append(u) }
            }
            if urls.isEmpty { model.say("Could not get the photos from the PC."); return }
            sharing = ShareItems(urls: urls)
        }
    }

    @ViewBuilder
    private var footer: some View {
        if list.failed {
            VStack(spacing: 10) {
                Text("Couldn't load from your PC").font(.headline)
                Button("Try again") { Task { await list.more(model.api) } }
            }
            .padding(.vertical, 40)
        } else if list.loading {
            ProgressView().padding(.vertical, 30)
        } else if list.items.isEmpty && list.done {
            VStack(spacing: 6) {
                Image(systemName: "photo.on.rectangle.angled").font(.system(size: 40)).foregroundStyle(Theme.faint)
                Text(emptyTitle).font(.headline).padding(.top, 6)
                if !emptyText.isEmpty { Text(emptyText).font(.subheadline).foregroundStyle(Theme.dim) }
            }
            .multilineTextAlignment(.center)
            .padding(40)
        } else {
            Color.clear.frame(height: 24)
        }
    }
}

struct ViewerStart: Identifiable { let id: Int; let index: Int }
struct IDs: Identifiable { let ids: [Int]; var id: String { ids.map(String.init).joined(separator: ",") } }

/// One square of the grid.
struct Tile: View {
    @EnvironmentObject var model: AppModel
    let item: PhotoItem
    var selecting = false
    var picked = false

    var body: some View {
        Color.clear
            .aspectRatio(1, contentMode: .fit)
            .overlay {
                if item.v {
                    ZStack {
                        Theme.surface2
                        Image(systemName: "video.fill").font(.title3).foregroundStyle(Theme.dim)
                    }
                } else {
                    RemoteImage(url: model.api?.thumbURL(item.id))
                }
            }
            .clipped()
            .overlay(alignment: .bottomLeading) {
                if item.f {
                    Image(systemName: "heart.fill")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(.white)
                        .shadow(color: .black.opacity(0.6), radius: 3)
                        .padding(6)
                }
            }
            .overlay(alignment: .bottomTrailing) {
                if selecting {
                    Image(systemName: picked ? "checkmark.circle.fill" : "circle")
                        .font(.system(size: 22, weight: .semibold))
                        .symbolRenderingMode(.palette)
                        .foregroundStyle(picked ? Color.white : Color.white, picked ? Theme.accentDeep : Color.black.opacity(0.25))
                        .shadow(color: .black.opacity(0.4), radius: 2)
                        .padding(6)
                }
            }
            .overlay { if picked { Color.white.opacity(0.18) } }
            .contentShape(Rectangle())
    }
}

/// A picture from the PC that fades in once it arrives. It takes exactly the space it is
/// offered and crops into it: a 512 px thumbnail asking for its own size used to push every
/// card wider than its column (and the whole Home page off to the left).
struct RemoteImage: View {
    @EnvironmentObject var model: AppModel
    let url: URL?
    var contentMode: ContentMode = .fill
    @State private var image: UIImage?

    var body: some View {
        Theme.surface2
            .overlay {
                if let image {
                    Image(uiImage: image)
                        .resizable()
                        .aspectRatio(contentMode: contentMode)
                        .transition(.opacity.animation(.easeOut(duration: 0.22)))
                }
            }
            .clipped()
        .task(id: url) {
            guard let url, let api = model.api else { return }
            if let hit = ImagePipeline.shared.cached(url) { image = hit; return }
            let img = await ImagePipeline.shared.image(url, api: api)
            if !Task.isCancelled { withAnimation { image = img } }
        }
    }
}

/// A day, pinned to the top while its photos scroll under it.
struct DayHeader: View {
    let day: String
    let count: Int

    var body: some View {
        HStack {
            Text(Words.day(day))
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .glassSurface(Capsule())
            Spacer()
            Text("\(count)")
                .font(.caption.weight(.semibold))
                .foregroundStyle(Theme.dim)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .glassSurface(Capsule())
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
    }
}

/// A list of photos as its own screen: the title, the grid.
struct PhotoListScreen: View {
    @StateObject private var list: PhotoList
    var cover: Int? = nil

    init(_ query: PhotoQuery, cover: Int? = nil) {
        _list = StateObject(wrappedValue: PhotoList(query))
        self.cover = cover
    }

    var body: some View {
        PhotoGrid(list: list, header: cover.map { AnyView(ListBanner(cover: $0, title: list.query.title, total: list.total)) })
            .navigationTitle(list.query.title)
            .navigationBarTitleDisplayMode(cover == nil ? .large : .inline)
    }
}

/// The blurred cover over a world's, a person's or an album's photos.
struct ListBanner: View {
    @EnvironmentObject var model: AppModel
    let cover: Int
    let title: String
    let total: Int

    var body: some View {
        ZStack(alignment: .bottomLeading) {
            RemoteImage(url: model.api?.thumbURL(cover))
                .frame(height: 190)
                .blur(radius: 3)
                .overlay(LinearGradient(colors: [.clear, .black.opacity(0.75)], startPoint: .center, endPoint: .bottom))
                .clipped()
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.title.weight(.bold)).lineLimit(2)
                if total > 0 { Text(Words.count(total, "photo")).font(.subheadline).foregroundStyle(.white.opacity(0.8)) }
            }
            .padding(16)
        }
        .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
        .padding(.horizontal, 10)
        .padding(.bottom, 6)
    }
}
