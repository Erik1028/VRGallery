import SwiftUI

// iOS 15 is LiveContainer's floor; the app reaches for the newer pieces where they exist.

/// NavigationStack where there is one (iOS 16+), the stacked NavigationView before.
struct NavStack<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        if #available(iOS 16.0, *) {
            NavigationStack { content() }
        } else {
            NavigationView { content() }.navigationViewStyle(.stack)
        }
    }
}

extension View {
    /// A half-height sheet that can be pulled up (iOS 16+); a full sheet before.
    @ViewBuilder
    func halfSheet() -> some View {
        if #available(iOS 16.0, *) {
            self.presentationDetents([.medium, .large]).presentationDragIndicator(.visible)
        } else {
            self
        }
    }

    /// The tile a photo opens from, for the zoom transition (iOS 18+).
    @ViewBuilder
    func zoomSource(_ id: Int, in ns: Namespace.ID) -> some View {
        if #available(iOS 18.0, *) {
            self.matchedTransitionSource(id: id, in: ns)
        } else {
            self
        }
    }

    /// The viewer grows out of the tapped tile and shrinks back into it, as in Photos (iOS 18+);
    /// before that, the cover slides up.
    @ViewBuilder
    func zoomTransition(_ id: Int, in ns: Namespace.ID) -> some View {
        if #available(iOS 18.0, *) {
            self.navigationTransition(.zoom(sourceID: id, in: ns))
        } else {
            self
        }
    }

    /// The tab bar steps aside while photos are being selected, as in Photos (iOS 16+).
    @ViewBuilder
    func hideTabBar(_ hide: Bool) -> some View {
        if #available(iOS 16.0, *) {
            self.toolbar(hide ? .hidden : .visible, for: .tabBar)
        } else {
            self
        }
    }

    /// Lists and forms on the app's own ground rather than the system grey (iOS 16+).
    @ViewBuilder
    func clearListBackground() -> some View {
        if #available(iOS 16.0, *) {
            self.scrollContentBackground(.hidden)
        } else {
            self
        }
    }
}
