import SwiftUI
import AVKit

/// Full screen, one photo at a time: swipe between them, pinch or double-tap to zoom, pull down
/// to close, one tap to hide the controls. The thumbnail shows at once, the phone-size picture
/// follows, and zooming in fetches the original.
struct ViewerView: View {
    @EnvironmentObject var model: AppModel
    @ObservedObject var list: PhotoList
    @Environment(\.dismiss) private var dismiss

    @State private var index: Int
    @State private var chrome = true
    @State private var zoomed = false
    @State private var drag: CGFloat = 0
    @State private var showInfo = false
    @State private var sharing: ShareItems?
    @State private var albumFor: IDs?
    @State private var confirmRecycle = false
    @State private var playing = false
    private let tick = Timer.publish(every: 4, on: .main, in: .common).autoconnect()

    init(list: PhotoList, start: Int) {
        self.list = list
        _index = State(initialValue: start)
    }

    private var current: PhotoItem? { list.items.indices.contains(index) ? list.items[index] : nil }

    var body: some View {
        ZStack {
            Color.black
                .opacity(1 - min(0.7, Double(drag) / 500))
                .ignoresSafeArea()

            TabView(selection: $index) {
                ForEach(Array(list.items.enumerated()), id: \.element.id) { i, item in
                    ViewerPage(item: item, zoomed: $zoomed, onTap: toggleChrome)
                        .tag(i)
                }
            }
            .tabViewStyle(.page(indexDisplayMode: .never))
            .ignoresSafeArea()
            .offset(y: drag)
            .scaleEffect(1 - min(0.25, drag / 1600))
            .simultaneousGesture(dismissDrag)

            if chrome { bars.transition(.opacity) }
        }
        .statusBar(hidden: !chrome)
        .onChange(of: index) { i in
            if let item = current { list.moreIfNeeded(after: item, model.api) }
            if i >= list.items.count, !list.items.isEmpty { index = list.items.count - 1 }
        }
        .onChange(of: list.items.count) { n in
            if n == 0 { dismiss() } else if index >= n { index = n - 1 }
        }
        .onReceive(tick) { _ in
            guard playing else { return }
            if index + 1 < list.items.count {
                withAnimation(.easeInOut(duration: 0.6)) { index += 1 }
            } else { playing = false }
        }
        .sheet(isPresented: $showInfo) {
            if let item = current {
                InfoSheet(item: item, list: list, share: share, recycle: { confirmRecycle = true },
                          addToAlbum: { albumFor = IDs(ids: [item.id]) })
                    .environmentObject(model)
                    .halfSheet()
            }
        }
        .sheet(item: $albumFor) { ids in AlbumPicker(ids: ids.ids).environmentObject(model) }
        .sheet(item: $sharing) { s in ShareSheet(items: s.urls) }
        .confirmationDialog("Move this photo to the Recycle Bin?", isPresented: $confirmRecycle, titleVisibility: .visible) {
            Button("Move to Recycle Bin", role: .destructive) {
                guard let item = current else { return }
                showInfo = false
                Task { _ = await model.recycle([item.id]) }
            }
        } message: { Text("On your PC. You can restore it from there.") }
        .preferredColorScheme(.dark)
        .task {
            guard AppModel.screen == "info" else { return }     // the simulator job's screenshot
            try? await Task.sleep(nanoseconds: 1_200_000_000)
            showInfo = true
        }
    }

    private func toggleChrome() {
        withAnimation(.easeInOut(duration: 0.2)) { chrome.toggle() }
        playing = false
    }

    private var dismissDrag: some Gesture {
        DragGesture(minimumDistance: 14)
            .onChanged { v in
                guard !zoomed, v.translation.height > 0, abs(v.translation.height) > abs(v.translation.width) * 1.2 else { return }
                drag = v.translation.height
            }
            .onEnded { v in
                guard drag > 0 else { return }
                if drag > 120 || v.predictedEndTranslation.height > 380 {
                    dismiss()
                } else {
                    withAnimation(Theme.spring) { drag = 0 }
                }
            }
    }

    // MARK: the controls

    private var bars: some View {
        VStack {
            GlassGroup {
                HStack(spacing: 10) {
                    GlassIconButton(systemName: "xmark", size: 42, label: "Close") { dismiss() }
                    Spacer()
                    if list.total > 0 {
                        Text("\(index + 1) of \(Words.number(list.total))")
                            .font(.footnote.weight(.semibold).monospacedDigit())
                            .padding(.horizontal, 14)
                            .frame(height: 34)
                            .glassSurface(Capsule())
                    }
                    Spacer()
                    GlassIconButton(systemName: playing ? "pause.fill" : "play.fill", size: 42, label: "Slideshow") {
                        playing.toggle()
                        if playing { withAnimation { chrome = false } }
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.top, 6)

            Spacer()

            if let item = current {
                GlassGroup {
                    VStack(spacing: 10) {
                        Button { showInfo = true } label: {
                            VStack(spacing: 2) {
                                Text(item.w.isEmpty ? "Unknown world" : item.w)
                                    .font(.subheadline.weight(.semibold))
                                    .lineLimit(1)
                                Text(Words.when(item.t)).font(.caption).foregroundStyle(Theme.dim)
                            }
                            .padding(.horizontal, 18)
                            .padding(.vertical, 8)
                            .glassSurface(Capsule(), interactive: true)
                        }
                        .buttonStyle(PressStyle())

                        HStack(spacing: 14) {
                            GlassIconButton(systemName: "square.and.arrow.up", label: "Share") { share(item, original: false) }
                            if model.canEdit {
                                GlassIconButton(systemName: item.f ? "heart.fill" : "heart", active: item.f,
                                                activeColor: Color(red: 1, green: 0.36, blue: 0.45), label: "Favorite") {
                                    Task { _ = await model.setFavorite([item.id], !item.f) }
                                }
                            }
                            GlassIconButton(systemName: "info.circle", label: "Details") { showInfo = true }
                            Menu {
                                Button { Task { await Saver.save([item], model: model) } } label: {
                                    Label("Save to Photos", systemImage: "square.and.arrow.down")
                                }
                                Button { share(item, original: true) } label: { Label("Share Original", systemImage: "photo") }
                                if model.canEdit {
                                    Button { albumFor = IDs(ids: [item.id]) } label: { Label("Add to Album", systemImage: "rectangle.stack.badge.plus") }
                                    Divider()
                                    Button(role: .destructive) { confirmRecycle = true } label: { Label("Move to Recycle Bin", systemImage: "trash") }
                                }
                            } label: {
                                Image(systemName: "ellipsis")
                                    .font(.system(size: 17, weight: .semibold))
                                    .foregroundStyle(.white)
                                    .frame(width: 46, height: 46)
                                    .glassSurface(Circle(), interactive: true)
                            }
                        }
                    }
                }
                .padding(.bottom, 8)
            }
        }
    }

    private func share(_ item: PhotoItem, original: Bool) {
        guard let api = model.api else { return }
        model.say("Getting the photo…")
        Task {
            do {
                let name = "VRChat " + item.t.prefix(19).replacingOccurrences(of: ":", with: "-")
                let url = try await api.download(item.id, original: original, name: name)
                sharing = ShareItems(urls: [url])
            } catch { model.handle(error) }
        }
    }
}

/// One page of the viewer: a zoomable picture, or a recording that plays.
struct ViewerPage: View {
    @EnvironmentObject var model: AppModel
    let item: PhotoItem
    @Binding var zoomed: Bool
    let onTap: () -> Void

    @State private var image: UIImage?
    @State private var full = false
    @State private var wantFull = false

    var body: some View {
        Group {
            if item.v {
                VideoPage(item: item)
            } else {
                ZoomableImage(image: image, onTap: onTap) { scale in
                    let z = scale > 1.02
                    if z != zoomed { zoomed = z }
                    if scale > 1.6 && !wantFull { wantFull = true }
                }
                .task(id: item.id) { await load() }
                .task(id: wantFull) { if wantFull { await loadOriginal() } }
            }
        }
    }

    private func load() async {
        guard let api = model.api else { return }
        if image == nil, let t = ImagePipeline.shared.cached(api.thumbURL(item.id)) { image = t }
        if let v = ImagePipeline.shared.cached(api.viewURL(item.id)) { image = v; return }
        if image == nil { image = await ImagePipeline.shared.image(api.thumbURL(item.id), api: api) }
        if let v = await ImagePipeline.shared.image(api.viewURL(item.id), api: api), !full { image = v }
    }

    private func loadOriginal() async {
        guard let api = model.api, !full else { return }
        if let o = await ImagePipeline.shared.image(api.originalURL(item.id), api: api) {
            full = true
            image = o
        }
    }
}

/// A recording from the PC, streamed with the phone's key in the request headers.
struct VideoPage: View {
    @EnvironmentObject var model: AppModel
    let item: PhotoItem
    @State private var player: AVPlayer?

    var body: some View {
        ZStack {
            if let player {
                VideoPlayer(player: player)
            } else {
                ProgressView()
            }
        }
        .onAppear {
            guard player == nil, let api = model.api else { return }
            let asset = AVURLAsset(url: api.originalURL(item.id),
                                   options: ["AVURLAssetHTTPHeaderFieldsKey": ["Authorization": "Bearer \(api.link.key)"]])
            player = AVPlayer(playerItem: AVPlayerItem(asset: asset))
        }
        .onDisappear { player?.pause() }
    }
}
