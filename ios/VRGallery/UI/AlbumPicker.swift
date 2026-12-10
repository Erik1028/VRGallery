import SwiftUI
import Photos

/// Choose an album for the photos, or make a new one.
struct AlbumPicker: View {
    @EnvironmentObject var model: AppModel
    @Environment(\.dismiss) private var dismiss
    let ids: [Int]
    var onDone: () -> Void = {}

    @State private var albums: [Album] = []
    @State private var loading = true
    @State private var newName = ""
    @State private var naming = false

    var body: some View {
        NavStack {
            List {
                Section {
                    Button { naming = true } label: {
                        Label("New Album…", systemImage: "plus.rectangle.on.rectangle")
                    }
                    if naming {
                        HStack {
                            TextField("Album name", text: $newName)
                                .submitLabel(.done)
                                .onSubmit(makeNew)
                            Button("Add", action: makeNew).disabled(newName.trimmingCharacters(in: .whitespaces).isEmpty)
                        }
                    }
                }
                Section(albums.isEmpty ? "" : "Albums") {
                    if loading { ProgressView() }
                    ForEach(albums) { a in
                        Button {
                            Task { if await model.addToAlbum(ids, album: a) { onDone(); dismiss() } }
                        } label: {
                            HStack(spacing: 12) {
                                RemoteImage(url: a.cover.flatMap { model.api?.thumbURL($0) })
                                    .frame(width: 44, height: 44)
                                    .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
                                VStack(alignment: .leading) {
                                    Text(a.name).foregroundStyle(Color.white)
                                    Text(Words.count(a.n, "photo")).font(.caption).foregroundStyle(Theme.dim)
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle(ids.count == 1 ? "Add to Album" : "Add \(ids.count) to Album")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .navigationBarLeading) { Button("Cancel") { dismiss() } } }
        }
        .halfSheet()
        .task {
            guard let api = model.api else { return }
            do { albums = try await api.albums() } catch { model.handle(error) }
            loading = false
        }
    }

    private func makeNew() {
        let name = newName.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty else { return }
        Task { if await model.newAlbum(name, with: ids) { onDone(); dismiss() } }
    }
}

// MARK: - sharing and saving

struct ShareItems: Identifiable {
    let id = UUID()
    let urls: [URL]
}

/// The system share sheet: Messages, Discord, AirDrop, Files...
struct ShareSheet: UIViewControllerRepresentable {
    let items: [URL]

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: items, applicationActivities: nil)
    }

    func updateUIViewController(_ vc: UIActivityViewController, context: Context) {}
}

/// Originals from the PC into Photos, as they are (a PNG stays a PNG).
enum Saver {
    @MainActor
    static func save(_ items: [PhotoItem], model: AppModel) async {
        guard let api = model.api, !items.isEmpty else { return }
        let ok: Bool = await withCheckedContinuation { c in
            PHPhotoLibrary.requestAuthorization(for: .addOnly) { s in c.resume(returning: s == .authorized || s == .limited) }
        }
        guard ok else { model.say("Allow VR Gallery to add to Photos in Settings."); return }
        model.say(items.count == 1 ? "Saving…" : "Saving \(items.count)…")
        var saved = 0
        for it in items {
            do {
                let name = "VRChat " + it.t.prefix(19).replacingOccurrences(of: ":", with: "-")
                let file = try await api.download(it.id, original: true, name: name)
                try await PHPhotoLibrary.shared().performChanges {
                    let req = PHAssetCreationRequest.forAsset()
                    req.addResource(with: it.v ? .video : .photo, fileURL: file, options: nil)
                }
                saved += 1
            } catch {
                model.handle(error)
            }
        }
        if saved > 0 {
            Haptics.success()
            model.say(saved == 1 ? "Saved to Photos" : "\(saved) saved to Photos")
        }
    }
}
