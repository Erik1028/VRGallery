import SwiftUI

struct RootView: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        ZStack {
            Backdrop()
            if model.link == nil || model.status == .refused {
                ConnectView()
                    .transition(.opacity)
            } else {
                MainTabs()
                    .transition(.opacity)
            }
            ToastOverlay()
        }
        .animation(Theme.spring, value: model.link)
        .animation(Theme.spring, value: model.status)
        .fullScreenCover(isPresented: $model.showScanner) {
            ScannerScreen()
                .environmentObject(model)
        }
    }
}

struct MainTabs: View {
    @EnvironmentObject var model: AppModel
    @State private var tab: Int = {
        switch AppModel.screen {
        case "photos", "months", "select", "viewer", "info": return 1
        case "worlds": return 2
        case "people": return 3
        case "albums": return 4
        default: return 0
        }
    }()

    var body: some View {
        TabView(selection: $tab) {
            NavStack { HomeView() }
                .tabItem { Label("Home", systemImage: "house.fill") }
                .tag(0)
            NavStack { PhotosTab() }
                .tabItem { Label("Photos", systemImage: "photo.on.rectangle.angled") }
                .tag(1)
            NavStack { WorldsView() }
                .tabItem { Label("Worlds", systemImage: "globe.europe.africa.fill") }
                .tag(2)
            NavStack { PeopleView() }
                .tabItem { Label("People", systemImage: "person.2.fill") }
                .tag(3)
            NavStack { AlbumsView() }
                .tabItem { Label("Albums", systemImage: "rectangle.stack.fill") }
                .tag(4)
        }
        .overlay(alignment: .top) {
            if model.status == .unreachable { OfflineBanner() }
        }
    }
}

/// The PC is not answering: say so, and offer to try again.
struct OfflineBanner: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "wifi.exclamationmark")
            VStack(alignment: .leading, spacing: 1) {
                Text("Can't reach your PC").font(.subheadline.weight(.semibold))
                Text("Is VR Gallery running, on the same Wi-Fi?").font(.caption).foregroundStyle(Theme.dim)
            }
            Spacer()
            Button("Retry") { Task { await model.check() } }
                .font(.subheadline.weight(.semibold))
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .glassSurface(RoundedRectangle(cornerRadius: 20, style: .continuous))
        .padding(.horizontal, 12)
        .padding(.top, 4)
        .transition(.move(edge: .top).combined(with: .opacity))
    }
}
