import SwiftUI

/// The front page: the latest photo, the figures, this day in other years, where you have
/// been lately, who you were with, and a way into a random day.
struct HomeView: View {
    @EnvironmentObject var model: AppModel
    @State private var home: HomeData?
    @State private var failed = false
    @State private var showSettings = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let home {
                    content(home)
                } else if failed {
                    VStack(spacing: 10) {
                        Text("Couldn't load from your PC").font(.headline)
                        Button("Try again") { Task { await load() } }
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.top, 120)
                } else {
                    RoundedRectangle(cornerRadius: 28, style: .continuous)
                        .fill(Theme.surface)
                        .aspectRatio(16 / 10, contentMode: .fit)
                        .padding(.horizontal, 16)
                        .redacted(reason: .placeholder)
                }
            }
            .padding(.bottom, 30)
        }
        .navigationTitle("VR Gallery")
        .toolbar {
            ToolbarItem(placement: .navigationBarTrailing) {
                Button { showSettings = true } label: { Image(systemName: "gearshape") }
                    .accessibilityLabel("Settings")
            }
        }
        .refreshable { await load() }
        .task { if home == nil { await load() } }
        .sheet(isPresented: $showSettings) { SettingsSheet().environmentObject(model) }
    }

    private func load() async {
        guard let api = model.api else { return }
        do {
            let h = try await api.home()
            withAnimation(Theme.spring) { home = h; failed = false }
        } catch {
            if home == nil { failed = true }
            model.handle(error)
        }
    }

    @ViewBuilder
    private func content(_ h: HomeData) -> some View {
        if let latest = h.latest {
            NavigationLink(destination: PhotoListScreen(.all)) { Hero(latest: latest) }
                .buttonStyle(PressStyle())
                .padding(.horizontal, 16)
                .padding(.top, 4)
        }

        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: 4), spacing: 8) {
            Stat(value: Words.number(h.photos), label: "photos")
            Stat(value: Words.number(h.days), label: "days")
            Stat(value: Words.number(h.worlds), label: "worlds")
            NavigationLink(destination: PhotoListScreen(.favorites)) {
                Stat(value: Words.number(h.favorites), label: "favorites", accent: true)
            }
            .buttonStyle(PressStyle())
        }
        .padding(.horizontal, 16)
        .padding(.top, 12)

        if !h.on_this_day.isEmpty {
            SectionHeader(title: "On This Day")
            Strip {
                ForEach(h.on_this_day) { m in
                    NavigationLink(destination: PhotoListScreen(.day(m.day), cover: m.cover)) {
                        MiniCard(cover: m.cover, badge: m.years == 1 ? "1 year ago" : "\(m.years) years ago",
                                 title: Words.shortDay(m.day), sub: Words.count(m.n, "photo"))
                    }
                    .buttonStyle(PressStyle())
                }
            }
        }

        if !h.recent.isEmpty {
            SectionHeader(title: "Where You've Been")
            Strip {
                ForEach(h.recent) { w in
                    NavigationLink(destination: PhotoListScreen(.world(w.id, w.name), cover: w.cover)) {
                        MiniCard(cover: w.cover, badge: nil, title: w.name, sub: Words.count(w.n, "photo") + " · " + Words.ago(w.last))
                    }
                    .buttonStyle(PressStyle())
                }
            }
        }

        if !h.people.isEmpty {
            SectionHeader(title: "People You Were With")
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 16) {
                    ForEach(h.people) { p in
                        NavigationLink(destination: PhotoListScreen(.person(p.name), cover: p.cover)) {
                            Face(person: p)
                        }
                        .buttonStyle(PressStyle())
                    }
                }
                .padding(.horizontal, 16)
            }
        }

        if !h.random_day.isEmpty {
            NavigationLink(destination: RandomDayScreen()) {
                Label("Take Me to a Random Day", systemImage: "shuffle")
                    .font(.headline)
                    .frame(maxWidth: .infinity)
                    .frame(height: 52)
                    .glassSurface(Capsule(), interactive: true)
            }
            .buttonStyle(PressStyle())
            .padding(.horizontal, 16)
            .padding(.top, 26)
        }
    }
}

struct Hero: View {
    @EnvironmentObject var model: AppModel
    let latest: HomeData.Latest

    var body: some View {
        RemoteImage(url: model.api?.viewURL(latest.id))
            .aspectRatio(16 / 10, contentMode: .fit)
            .overlay(alignment: .bottomLeading) {
                VStack(alignment: .leading, spacing: 3) {
                    Text("LATEST · " + Words.ago(latest.t).uppercased())
                        .font(.caption.weight(.bold))
                        .tracking(0.8)
                        .foregroundStyle(.white.opacity(0.8))
                    Text(latest.w.isEmpty ? "Unknown world" : latest.w)
                        .font(.title2.weight(.bold))
                        .lineLimit(2)
                    Text(Words.when(latest.t)).font(.subheadline).foregroundStyle(.white.opacity(0.85))
                }
                .foregroundStyle(.white)
                .padding(18)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(LinearGradient(colors: [.clear, .black.opacity(0.75)], startPoint: .top, endPoint: .bottom))
            }
            .clipShape(RoundedRectangle(cornerRadius: 28, style: .continuous))
            .shadow(color: .black.opacity(0.45), radius: 20, y: 10)
    }
}

struct Stat: View {
    let value: String
    let label: String
    var accent = false

    var body: some View {
        VStack(spacing: 2) {
            Text(value)
                .font(.system(size: 19, weight: .bold, design: .rounded))
                .minimumScaleFactor(0.6)
                .lineLimit(1)
                .foregroundStyle(accent ? Theme.accent : Color.white)
            Text(label).font(.caption2).foregroundStyle(Theme.dim)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 12)
        .card(18)
    }
}

struct Strip<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 12) { content() }
                .padding(.horizontal, 16)
        }
    }
}

struct MiniCard: View {
    @EnvironmentObject var model: AppModel
    let cover: Int?
    let badge: String?
    let title: String
    let sub: String

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            RemoteImage(url: cover.flatMap { model.api?.thumbURL($0) })
                .frame(width: 168, height: 126)
                .clipShape(RoundedRectangle(cornerRadius: 20, style: .continuous))
                .overlay(alignment: .topLeading) {
                    if let badge {
                        Text(badge)
                            .font(.caption.weight(.bold))
                            .padding(.horizontal, 10)
                            .padding(.vertical, 5)
                            .glassSurface(Capsule())
                            .padding(8)
                    }
                }
            Text(title).font(.subheadline.weight(.semibold)).lineLimit(1).foregroundStyle(Color.white)
            Text(sub).font(.caption).foregroundStyle(Theme.dim).lineLimit(1)
        }
        .frame(width: 168)
    }
}

struct Face: View {
    @EnvironmentObject var model: AppModel
    let person: Person

    var body: some View {
        VStack(spacing: 6) {
            RemoteImage(url: person.cover.flatMap { model.api?.thumbURL($0) })
                .frame(width: 68, height: 68)
                .clipShape(Circle())
                .overlay(Circle().strokeBorder(Theme.line, lineWidth: 1))
            Text(person.name).font(.caption.weight(.semibold)).lineLimit(1).foregroundStyle(Color.white)
        }
        .frame(width: 76)
    }
}

/// A day picked at random by the PC, each time this screen opens.
struct RandomDayScreen: View {
    @EnvironmentObject var model: AppModel
    @State private var day: String?

    var body: some View {
        Group {
            if let day {
                PhotoListScreen(.day(day))
            } else {
                ProgressView()
            }
        }
        .task {
            guard day == nil, let api = model.api else { return }
            do { day = try await api.home().random_day } catch { model.handle(error) }
        }
    }
}
