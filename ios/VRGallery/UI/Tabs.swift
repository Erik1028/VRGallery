import SwiftUI

/// Photos: everything, the favorites, or month by month -- and the search.
struct PhotosTab: View {
    @EnvironmentObject var model: AppModel
    enum Mode: String, CaseIterable, Identifiable {
        case all = "All", favorites = "Favorites", months = "Months"
        var id: String { rawValue }
    }

    @State private var mode: Mode = AppModel.screen == "months" ? .months : .all
    @StateObject private var all = PhotoList(.all)
    @StateObject private var favs = PhotoList(.favorites)
    @State private var query = ""
    @State private var search: PhotoList?

    var body: some View {
        Group {
            if let search {
                PhotoGrid(list: search, header: AnyView(SearchMatches(query: query)),
                          emptyTitle: "Nothing matches", emptyText: "Try a world, a person or part of a file name.")
                    .id(search.query)
            } else {
                switch mode {
                case .all: PhotoGrid(list: all, header: AnyView(picker))
                case .favorites:
                    PhotoGrid(list: favs, header: AnyView(picker), emptyTitle: "No favorites yet",
                              emptyText: model.canEdit ? "Tap the heart on a photo." : "Star photos in VR Gallery on your PC.")
                case .months: MonthsView(header: AnyView(picker))
                }
            }
        }
        .navigationTitle("Photos")
        .searchable(text: $query, prompt: "Worlds, people, file names")
        .onSubmit(of: .search) {
            let q = query.trimmingCharacters(in: .whitespaces)
            if q.count >= 2 { search = PhotoList(.search(q)) }
        }
        .onChange(of: query) { q in if q.isEmpty { search = nil } }
    }

    private var picker: some View {
        Picker("Show", selection: $mode) {
            ForEach(Mode.allCases) { Text($0.rawValue).tag($0) }
        }
        .pickerStyle(.segmented)
        .padding(.horizontal, 16)
        .padding(.bottom, 6)
    }
}

/// Worlds and people whose names match a search, above the matching photos.
struct SearchMatches: View {
    @EnvironmentObject var model: AppModel
    let query: String
    @State private var worlds: [World] = []
    @State private var people: [Person] = []

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !worlds.isEmpty {
                SectionHeader(title: "Worlds")
                Strip {
                    ForEach(worlds) { w in
                        NavigationLink(destination: PhotoListScreen(.world(w.id, w.name), cover: w.cover)) {
                            MiniCard(cover: w.cover, badge: nil, title: w.name, sub: Words.count(w.n, "photo"))
                        }
                        .buttonStyle(PressStyle())
                    }
                }
            }
            if !people.isEmpty {
                SectionHeader(title: "People")
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 16) {
                        ForEach(people) { p in
                            NavigationLink(destination: PhotoListScreen(.person(p.name), cover: p.cover)) { Face(person: p) }
                                .buttonStyle(PressStyle())
                        }
                    }
                    .padding(.horizontal, 16)
                }
            }
            if !worlds.isEmpty || !people.isEmpty { SectionHeader(title: "Photos") }
        }
        .task(id: query) {
            guard let api = model.api else { return }
            let q = query.lowercased()
            async let w = try? api.worlds()
            async let p = try? api.people()
            let (ws, ps) = await (w, p)
            worlds = Array((ws ?? []).filter { $0.name.lowercased().contains(q) }.prefix(10))
            people = Array((ps ?? []).filter { $0.name.lowercased().contains(q) }.prefix(12))
        }
    }
}

/// Month by month, a card each, under its year.
struct MonthsView: View {
    @EnvironmentObject var model: AppModel
    var header: AnyView? = nil
    @State private var months: [Month] = []
    @State private var loaded = false

    private var years: [(String, [Month])] {
        var out: [(String, [Month])] = []
        for m in months {
            let y = String(m.k.prefix(4))
            if out.last?.0 == y { out[out.count - 1].1.append(m) } else { out.append((y, [m])) }
        }
        return out
    }

    var body: some View {
        ScrollView {
            if let header { header }
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(years, id: \.0) { entry in
                    let year = entry.0, ms = entry.1
                    Text(year)
                        .font(.title.weight(.heavy))
                        .padding(.horizontal, 16)
                        .padding(.top, 18)
                        .padding(.bottom, 8)
                    LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                        ForEach(ms) { m in
                            NavigationLink(destination: PhotoListScreen(.month(m.k), cover: m.cover)) {
                                CoverCard(cover: m.cover, title: Words.monthName(m.k), sub: Words.count(m.n, "photo"))
                            }
                            .buttonStyle(PressStyle())
                        }
                    }
                    .padding(.horizontal, 16)
                }
            }
            if !loaded { ProgressView().padding(40) }
        }
        .refreshable { await load() }
        .task { if !loaded { await load() } }
    }

    private func load() async {
        guard let api = model.api else { return }
        do { months = try await api.months() } catch { model.handle(error) }
        loaded = true
    }
}

/// A card with a cover picture, a title and a line under it.
struct CoverCard: View {
    @EnvironmentObject var model: AppModel
    let cover: Int?
    let title: String
    let sub: String
    var round = false

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            RemoteImage(url: cover.flatMap { model.api?.thumbURL($0) })
                .aspectRatio(round ? 1 : 16 / 11, contentMode: .fit)
                .clipped()
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.subheadline.weight(.semibold)).lineLimit(1).foregroundStyle(Color.white)
                Text(sub).font(.caption).foregroundStyle(Theme.dim).lineLimit(1)
            }
            .padding(.horizontal, 11)
            .padding(.vertical, 9)
        }
        .card(20)
        .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
    }
}

/// Worlds, People and Albums: a searchable grid of cards, each opening its photos.
struct CardsScreen<Item: Identifiable, Dest: View>: View {
    @EnvironmentObject var model: AppModel
    let title: String
    var note: String? = nil
    let load: (API) async throws -> [Item]
    let name: (Item) -> String
    let card: (Item) -> CoverCard
    let destination: (Item) -> Dest
    var columns: Int = 2
    var emptyText = "Nothing here yet"

    @State private var items: [Item] = []
    @State private var loaded = false
    @State private var filter = ""

    private var shown: [Item] {
        let q = filter.trimmingCharacters(in: .whitespaces).lowercased()
        return q.isEmpty ? items : items.filter { name($0).lowercased().contains(q) }
    }

    var body: some View {
        ScrollView {
            if let note {
                Text(note).font(.footnote).foregroundStyle(Theme.dim)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 16)
            }
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 10), count: columns), spacing: 10) {
                ForEach(shown) { item in
                    NavigationLink(destination: destination(item)) { card(item) }
                        .buttonStyle(PressStyle())
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            if !loaded {
                ProgressView().padding(40)
            } else if items.isEmpty {
                Text(emptyText).foregroundStyle(Theme.dim).padding(60)
            }
        }
        .navigationTitle(title)
        .searchable(text: $filter, prompt: "Filter \(title.lowercased())")
        .refreshable { await reload() }
        .task { if !loaded { await reload() } }
    }

    private func reload() async {
        guard let api = model.api else { return }
        do { items = try await load(api) } catch { model.handle(error) }
        loaded = true
    }
}

struct WorldsView: View {
    var body: some View {
        CardsScreen<World, PhotoListScreen>(title: "Worlds", load: { try await $0.worlds() }, name: { $0.name },
                    card: { w in CoverCard(cover: w.cover, title: w.name, sub: Words.count(w.n, "photo") + " · " + Words.ago(w.last)) },
                    destination: { w in PhotoListScreen(.world(w.id, w.name), cover: w.cover) },
                    emptyText: "No worlds yet")
    }
}

struct PeopleView: View {
    var body: some View {
        CardsScreen<Person, PhotoListScreen>(title: "People", note: "Who was in the instance with you when the photo was taken.",
                    load: { try await $0.people() }, name: { $0.name },
                    card: { p in CoverCard(cover: p.cover, title: p.name, sub: Words.count(p.n, "photo"), round: true) },
                    destination: { p in PhotoListScreen(.person(p.name), cover: p.cover) },
                    columns: 3, emptyText: "Nobody yet")
    }
}

struct AlbumsView: View {
    @EnvironmentObject var model: AppModel
    @State private var stamp = 0

    var body: some View {
        CardsScreen<Album, PhotoListScreen>(title: "Albums", load: { try await $0.albums() }, name: { $0.name },
                    card: { a in CoverCard(cover: a.cover, title: a.name, sub: Words.count(a.n, "photo")) },
                    destination: { a in PhotoListScreen(.album(a.id, a.name), cover: a.cover) },
                    emptyText: "No albums yet. Make them on the PC, or with Add to Album here.")
            .id(stamp)
            .onReceive(model.changes) { c in if case .albumsChanged = c { stamp += 1 } }
    }
}

/// This phone and the PC it talks to.
struct SettingsSheet: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    @AppStorage("gridColumns") private var columns = 3
    @State private var confirmForget = false

    var body: some View {
        NavStack {
            List {
                Section("Your PC") {
                    row("Connected to", model.pcName)
                    row("Address", model.link?.hostLabel ?? "–")
                    if let i = model.info { row("Photos", Words.number(i.photos)) }
                    row("Changes from this phone", model.canEdit ? "Allowed" : "Off")
                    Button("Check the connection") { Task { await model.check(); model.say(model.status == .ok ? "Connected" : "Can't reach your PC") } }
                }
                Section {
                    Stepper("Photos per row: \(columns)", value: $columns, in: 2...6)
                } footer: { Text("You can also pinch the grid.") }
                Section {
                    Button("Scan a New Code") { dismiss(); model.showScanner = true }
                    Button("Forget This PC", role: .destructive) { confirmForget = true }
                } footer: {
                    Text(model.canEdit
                         ? "Deleting from this phone only ever moves photos to the PC's Recycle Bin."
                         : "To favorite, rate, add to albums or delete from this phone, tick “Allow changes from the phone” in VR Gallery > Settings > Phone access on the PC.")
                }
                Section {
                    row("App", "VR Gallery " + (Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""))
                }
            }
            .clearListBackground()
            .background(Backdrop())
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .navigationBarTrailing) { Button("Done") { dismiss() } } }
            .confirmationDialog("Forget this PC?", isPresented: $confirmForget, titleVisibility: .visible) {
                Button("Forget", role: .destructive) { dismiss(); model.forget() }
            } message: { Text("You can pair again by scanning the code.") }
        }
    }

    private func row(_ k: String, _ v: String) -> some View {
        HStack {
            Text(k)
            Spacer()
            Text(v).foregroundStyle(Theme.dim).lineLimit(1)
        }
    }
}
