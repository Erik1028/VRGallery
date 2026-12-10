import SwiftUI

@main
struct VRGalleryApp: App {
    @StateObject private var model = AppModel()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            RootView()
                .environmentObject(model)
                .preferredColorScheme(.dark)
                .tint(Theme.accent)
        }
        .onChange(of: phase) { p in
            // back from the background: the PC may have been closed, or the phone moved networks
            if p == .active, model.link != nil, model.status != .ok { Task { await model.check() } }
        }
    }
}
