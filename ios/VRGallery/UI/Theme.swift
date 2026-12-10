import SwiftUI

/// The colours of the desktop app's dark look and its icon (cyan to blue).
enum Theme {
    static let bg = Color(red: 0.024, green: 0.027, blue: 0.047)
    static let surface = Color.white.opacity(0.06)
    static let surface2 = Color.white.opacity(0.09)
    static let line = Color.white.opacity(0.10)
    static let text = Color.white
    static let dim = Color.white.opacity(0.62)
    static let faint = Color.white.opacity(0.40)
    static let accent = Color(red: 0.353, green: 0.784, blue: 1.0)     // #5ac8ff, the icon's light end
    static let accentDeep = Color(red: 0.239, green: 0.545, blue: 1.0) // #3d8bff, VR Blue
    static let onAccent = Color(red: 0.03, green: 0.05, blue: 0.09)
    static let star = Color(red: 1.0, green: 0.82, blue: 0.40)
    static let danger = Color(red: 1.0, green: 0.42, blue: 0.42)

    static let spring = Animation.spring(response: 0.38, dampingFraction: 0.86)
    static let snappy = Animation.spring(response: 0.28, dampingFraction: 0.9)
}

/// The ground behind every screen: near black, with soft colour the glass can catch.
struct Backdrop: View {
    var body: some View {
        ZStack {
            Theme.bg
            RadialGradient(colors: [Color(red: 0.34, green: 0.50, blue: 1.0).opacity(0.28), .clear],
                           center: UnitPoint(x: 0.08, y: -0.05), startRadius: 0, endRadius: 520)
            RadialGradient(colors: [Color(red: 0.70, green: 0.36, blue: 1.0).opacity(0.20), .clear],
                           center: UnitPoint(x: 1.05, y: 0.32), startRadius: 0, endRadius: 460)
            RadialGradient(colors: [Color(red: 0.15, green: 0.77, blue: 0.84).opacity(0.18), .clear],
                           center: UnitPoint(x: 0.35, y: 1.08), startRadius: 0, endRadius: 520)
        }
        .ignoresSafeArea()
    }
}

/// A card's ground: a quiet surface with a hairline, not glass -- glass is for controls.
struct CardBackground: ViewModifier {
    var radius: CGFloat = 18
    func body(content: Content) -> some View {
        content
            .background(Theme.surface, in: RoundedRectangle(cornerRadius: radius, style: .continuous))
            .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(Theme.line, lineWidth: 0.6))
    }
}

extension View {
    func card(_ radius: CGFloat = 18) -> some View { modifier(CardBackground(radius: radius)) }
}

/// A section heading the way Photos and Music set theirs.
struct SectionHeader: View {
    let title: String
    var action: String? = nil
    var onAction: (() -> Void)? = nil

    var body: some View {
        HStack(alignment: .firstTextBaseline) {
            Text(title).font(.title3.weight(.bold))
            Spacer()
            if let action, let onAction {
                Button(action, action: onAction).font(.subheadline.weight(.semibold))
            }
        }
        .padding(.horizontal, 16)
        .padding(.top, 22)
        .padding(.bottom, 8)
    }
}

/// Quietly says what went wrong or what happened, over the tab bar.
struct ToastOverlay: View {
    @EnvironmentObject var model: AppModel

    var body: some View {
        VStack {
            Spacer()
            if let text = model.toast {
                Text(text)
                    .font(.subheadline.weight(.semibold))
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 18)
                    .padding(.vertical, 12)
                    .glassSurface(Capsule())
                    .padding(.horizontal, 24)
                    .padding(.bottom, 96)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                    .onTapGesture { withAnimation { model.toast = nil } }
            }
        }
        .allowsHitTesting(model.toast != nil)
    }
}
