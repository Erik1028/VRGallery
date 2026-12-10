import SwiftUI

// Liquid Glass on iOS 26 (the real material, SwiftUI glassEffect), and a blurred material that looks
// close to it on iOS 15-18. Every custom glass surface in the app goes through these helpers; the
// tab bar, navigation bars, toolbars, menus and sheets are the system's own, glass on iOS 26 by themselves.
// (The same helper as the Focal app's, so the two read as one family.)

@available(iOS 26.0, *)
private func galleryGlass(tint: Color?, interactive: Bool) -> Glass {
    var g = Glass.regular
    if let tint {
        g = g.tint(tint)
    }
    if interactive {
        g = g.interactive()
    }
    return g
}

extension View {
    /// A glass surface in the given shape. `tint` colours the glass (the one prominent action,
    /// active toggles); `interactive` makes it answer touches on iOS 26.
    @ViewBuilder
    func glassSurface<S: Shape>(_ shape: S, tint: Color? = nil, interactive: Bool = false) -> some View {
        if #available(iOS 26.0, *) {
            self.glassEffect(galleryGlass(tint: tint, interactive: interactive), in: shape)
        } else {
            self
                .background(shape.fill((tint ?? Color.clear).opacity(tint == nil ? 0 : 0.55)))
                .background(.ultraThinMaterial, in: shape)
                .overlay(shape.stroke(Color.white.opacity(0.14), lineWidth: 0.6))
        }
    }
}

/// Groups glass shapes so that, on iOS 26, neighbouring pieces blend and morph into each other.
struct GlassGroup<Content: View>: View {
    var spacing: CGFloat = 10
    @ViewBuilder var content: () -> Content

    var body: some View {
        if #available(iOS 26.0, *) {
            GlassEffectContainer(spacing: spacing) {
                content()
            }
        } else {
            content()
        }
    }
}

/// A round glass button with an SF Symbol.
struct GlassIconButton: View {
    let systemName: String
    var active: Bool = false
    var activeColor: Color = Theme.accent
    var size: CGFloat = 46
    var label: String = ""
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: systemName)
                .font(.system(size: size * 0.38, weight: .semibold))
                .foregroundStyle(active ? activeColor : Color.white)
                .frame(width: size, height: size)
                .contentShape(Circle())
                .glassSurface(Circle(), interactive: true)
        }
        .buttonStyle(PressStyle())
        .accessibilityLabel(label.isEmpty ? systemName : label)
    }
}

/// A wide pill button: the prominent one is tinted with the accent.
struct GlassPillButton: View {
    let title: String
    var systemName: String? = nil
    var prominent: Bool = false
    var destructive: Bool = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if let systemName { Image(systemName: systemName) }
                Text(title).lineLimit(1).minimumScaleFactor(0.8)
            }
            .font(.system(size: 16, weight: .semibold))
            .foregroundStyle(prominent ? Theme.onAccent : (destructive ? Theme.danger : Color.white))
            .frame(maxWidth: .infinity)
            .frame(height: 50)
            .contentShape(Capsule())
            .glassSurface(Capsule(), tint: prominent ? Theme.accent : (destructive ? Theme.danger.opacity(0.35) : nil),
                          interactive: true)
        }
        .buttonStyle(PressStyle())
    }
}

/// The press every tappable thing shares: a little sink, a spring back.
struct PressStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .scaleEffect(configuration.isPressed ? 0.95 : 1)
            .animation(configuration.isPressed ? .easeOut(duration: 0.1) : Theme.snappy, value: configuration.isPressed)
    }
}
