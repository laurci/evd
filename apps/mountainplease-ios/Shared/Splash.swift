import SwiftUI

extension View {
    /// Covers the app while it starts, at least until the splash has drawn itself once.
    func splash(while start: @escaping @MainActor () async -> Void) -> some View {
        modifier(Splash(start: start))
    }
}

private struct Splash: ViewModifier {
    let start: @MainActor () async -> Void

    @State private var isShown = true

    func body(content: Content) -> some View {
        content
            .overlay {
                if isShown {
                    SplashView().transition(.opacity.combined(with: .scale(scale: 1.1)))
                }
            }
            .task {
                async let drawn: Void? = try? Task.sleep(for: SplashView.length)
                await start()
                await drawn
                withAnimation(.easeIn(duration: 0.3)) { isShown = false }
            }
    }
}

/// The app icon coming to life: the ridge draws itself, then the moon rises behind it and plays until the app is ready.
private struct SplashView: View {
    static let length = Duration.seconds(1.3)
    private static let moon: CGFloat = 76

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var appeared = Date.now
    @State private var isUp = false

    var body: some View {
        VStack(spacing: 32) {
            GeometryReader { scene in
                ZStack {
                    glow
                    rings
                    Circle().fill(Theme.text).frame(width: Self.moon)
                }
                .opacity(isUp ? 1 : 0)
                .position(x: scene.size.width * 0.64, y: isUp ? 85 : 225)
                .animation(reduceMotion ? nil : .spring(duration: 0.8, bounce: 0.25).delay(0.25), value: isUp)
            }
            .frame(height: 260)
            .overlay(alignment: .bottom) {
                ZStack {
                    Mountains().fill(Theme.background)
                    Ridge()
                        .trim(from: 0, to: isUp ? 1 : 0)
                        .stroke(Theme.highlight, style: StrokeStyle(lineWidth: 7, lineCap: .round, lineJoin: .round))
                        .animation(reduceMotion ? nil : .easeOut(duration: 0.9), value: isUp)
                }
                .frame(height: 150)
            }
            FestivalName()
                .multilineTextAlignment(.center)
                .opacity(isUp ? 1 : 0)
                .offset(y: isUp ? 0 : 12)
                .animation(reduceMotion ? nil : .easeOut(duration: 0.5).delay(0.55), value: isUp)
        }
        .frame(maxWidth: 480)
        .screenBackground()
        .onAppear { isUp = true }
    }

    private var glow: some View {
        RadialGradient(colors: [Theme.primary.opacity(0.35), .clear], center: .center, startRadius: 20, endRadius: 150)
            .frame(width: 300, height: 300)
    }

    private var rings: some View {
        TimelineView(.animation(paused: reduceMotion)) { context in
            let seconds = reduceMotion ? 0 : context.date.timeIntervalSince(appeared)
            ZStack {
                ForEach(0..<3, id: \.self) { ring in
                    let way = (seconds / 2.4 + Double(ring) / 3).truncatingRemainder(dividingBy: 1)
                    Circle()
                        .stroke(Theme.text.opacity(0.5 * (1 - way)), lineWidth: 4)
                        .frame(width: Self.moon * (0.9 + 2 * way))
                }
            }
        }
    }
}

/// What is below the ridge, to hide the moon until it rises.
private struct Mountains: Shape {
    func path(in rect: CGRect) -> Path {
        var path = Ridge().path(in: rect)
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY + 40))
        path.addLine(to: CGPoint(x: rect.minX, y: rect.maxY + 40))
        path.closeSubpath()
        return path
    }
}
