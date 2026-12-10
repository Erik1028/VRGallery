import SwiftUI

/// Everything about one photo: where, when, who; and, when the PC allows it, its rating,
/// albums and the Recycle Bin. The world and the people open their own photos.
struct InfoSheet: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    let item: PhotoItem
    @ObservedObject var list: PhotoList
    let share: (PhotoItem, Bool) -> Void
    let recycle: () -> Void
    let addToAlbum: () -> Void

    @State private var detail: PhotoDetail?
    @State private var rating = 0

    var body: some View {
        NavStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(item.w.isEmpty ? "Unknown world" : item.w).font(.title2.weight(.bold))
                        Text(Words.when(item.t)).font(.subheadline).foregroundStyle(Theme.dim)
                    }

                    GlassGroup {
                        HStack(spacing: 10) {
                            GlassPillButton(title: "Share", systemName: "square.and.arrow.up", prominent: true) {
                                dismiss()
                                share(item, false)
                            }
                            GlassPillButton(title: "Save", systemName: "square.and.arrow.down") {
                                Task { await Saver.save([item], model: model) }
                            }
                        }
                    }

                    if model.canEdit { editRow }

                    if let d = detail { facts(d) } else { ProgressView().frame(maxWidth: .infinity).padding(.top, 20) }
                }
                .padding(20)
            }
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) { Button("Done") { dismiss() } }
            }
            .background(Theme.bg.opacity(0.001))
        }
        .task {
            guard let api = model.api else { return }
            do {
                let d = try await api.detail(item.id)
                detail = d
                rating = d.rating
            } catch { model.handle(error) }
        }
    }

    private var editRow: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 6) {
                ForEach(1...5, id: \.self) { k in
                    Button {
                        let nv = rating == k ? 0 : k
                        let old = rating
                        withAnimation(Theme.snappy) { rating = nv }
                        Task {
                            let ok = await model.rate(item.id, nv)
                            if !ok { rating = old }
                        }
                    } label: {
                        Image(systemName: k <= rating ? "star.fill" : "star")
                            .font(.system(size: 26, weight: .semibold))
                            .foregroundStyle(k <= rating ? Theme.star : Theme.faint)
                            .frame(width: 40, height: 40)
                    }
                    .buttonStyle(PressStyle())
                    .accessibilityLabel("\(k) stars")
                }
                Spacer()
            }
            GlassGroup {
                HStack(spacing: 10) {
                    GlassPillButton(title: "Add to Album", systemName: "rectangle.stack.badge.plus") {
                        dismiss()
                        addToAlbum()
                    }
                    GlassPillButton(title: "Recycle Bin", systemName: "trash", destructive: true) { recycle() }
                }
            }
        }
    }

    @ViewBuilder
    private func facts(_ d: PhotoDetail) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            if let wid = d.world_id, !wid.isEmpty {
                fact("World") {
                    NavigationLink(destination: PhotoListScreen(.world(wid, d.w), cover: d.id)) {
                        Chip(text: d.w.isEmpty ? "Unknown world" : d.w, accent: true)
                    }
                }
            }
            if !d.people.isEmpty {
                fact("With") {
                    FlowChips(names: d.people)
                }
            }
            if let a = d.avatar, !a.isEmpty { fact("Avatar") { Text(a) } }
            if let i = d.instance, !i.isEmpty { fact("Instance") { Text(i) } }
            fact("Size") {
                Text(d.wh.count == 2 && d.wh[0] > 0 ? "\(d.wh[0]) × \(d.wh[1]) · \(Words.bytes(d.size))" : Words.bytes(d.size))
            }
            fact("File") { Text(d.file).font(.footnote).foregroundStyle(Theme.dim).textSelection(.enabled) }
        }
        .padding(16)
        .card(20)
    }

    private func fact<V: View>(_ label: String, @ViewBuilder _ value: () -> V) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(label)
                .font(.footnote.weight(.semibold))
                .foregroundStyle(Theme.dim)
                .frame(width: 70, alignment: .leading)
            value().font(.subheadline)
            Spacer(minLength: 0)
        }
    }
}

struct Chip: View {
    let text: String
    var accent = false

    var body: some View {
        Text(text)
            .font(.subheadline.weight(.medium))
            .foregroundStyle(accent ? Theme.accent : Color.white)
            .lineLimit(1)
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Theme.surface2, in: Capsule())
            .overlay(Capsule().strokeBorder(accent ? Theme.accent.opacity(0.5) : Theme.line, lineWidth: 0.8))
    }
}

/// The people in a photo as chips that wrap; each opens their photos.
struct FlowChips: View {
    let names: [String]

    var body: some View {
        // a simple wrap for iOS 15 (Layout is iOS 16+): rows of chips by name length
        VStack(alignment: .leading, spacing: 6) {
            ForEach(rows(), id: \.self) { row in
                HStack(spacing: 6) {
                    ForEach(row, id: \.self) { name in
                        NavigationLink(destination: PhotoListScreen(.person(name))) { Chip(text: name) }
                    }
                }
            }
        }
    }

    private func rows() -> [[String]] {
        var out: [[String]] = [[]]
        var width = 0
        for n in names {
            let w = min(28, n.count) + 4
            if width + w > 30, !(out.last?.isEmpty ?? true) { out.append([]); width = 0 }
            out[out.count - 1].append(n)
            width += w
        }
        return out
    }
}
