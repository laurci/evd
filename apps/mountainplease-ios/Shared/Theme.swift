import SwiftUI

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255
        )
    }
}

/// Same values as apps/dashboard/src/index.css. `primary` is for things you can
/// tap, `highlight` for what is current or live. Both need `ink` text on top:
/// white fails contrast on either.
enum Theme {
    static let primaryHex: UInt32 = 0x96A1DD
    static let highlightHex: UInt32 = 0xE0833C
    static let primary = Color(hex: primaryHex)
    static let highlight = Color(hex: highlightHex)
    static let ink = Color(hex: 0x0E101A)
    static let background = Color(hex: 0x0E101A)
    static let card = Color(hex: 0x161825)
    static let raised = Color(hex: 0x202333)
    static let control = Color(hex: 0x727898)
    static let text = Color(hex: 0xF0F1F7)
    static let muted = Color(hex: 0xABB0C5)
    static let danger = Color(hex: 0xF76689)
}

struct PrimaryButtonStyle: ButtonStyle {
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.headline)
            .frame(maxWidth: .infinity, minHeight: 52)
            .foregroundStyle(isEnabled ? Theme.ink : Theme.muted)
            .background(isEnabled ? Theme.primary : Theme.raised, in: .rect(cornerRadius: 14))
            .opacity(configuration.isPressed ? 0.8 : 1)
    }
}

struct SubmitButton: View {
    let title: String
    let busy: Bool
    let action: @MainActor () -> Void

    var body: some View {
        Button(action: action) {
            if busy {
                ProgressView().tint(Theme.muted)
            } else {
                Text(title)
            }
        }
        .buttonStyle(PrimaryButtonStyle())
    }
}

struct ErrorLabel: View {
    let message: String

    var body: some View {
        Label(message, systemImage: "exclamationmark.triangle.fill")
            .font(.subheadline)
            .foregroundStyle(Theme.danger)
    }
}

extension View {
    func fieldStyle(focused: Bool) -> some View {
        padding(.horizontal, 16)
            .frame(minHeight: 52)
            .background(Theme.card, in: .rect(cornerRadius: 14))
            .overlay {
                RoundedRectangle(cornerRadius: 14)
                    .strokeBorder(focused ? Theme.primary : Theme.control, lineWidth: focused ? 2 : 1)
            }
    }

    func screenBackground() -> some View {
        frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Theme.background.ignoresSafeArea())
    }
}

/// The ridge line above the wordmark.
struct Ridge: Shape {
    func path(in rect: CGRect) -> Path {
        let skyline: [(x: CGFloat, y: CGFloat)] = [
            (0, 0.78), (0.14, 0.5), (0.21, 0.6), (0.39, 0.08), (0.5, 0.42), (0.57, 0.3), (0.72, 0.7), (0.83, 0.48), (1, 0.86),
        ]
        return Path { path in
            path.addLines(skyline.map {
                CGPoint(x: rect.minX + $0.x * rect.width, y: rect.minY + $0.y * rect.height)
            })
        }
    }
}

struct FestivalName: View {
    var body: some View {
        Text("Mountain\nPlease")
            .font(.system(size: 44, weight: .black))
            .fontWidth(.expanded)
            .foregroundStyle(Theme.text)
    }
}

struct Wordmark: View {
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Ridge()
                .stroke(Theme.highlight, style: StrokeStyle(lineWidth: 3, lineCap: .round, lineJoin: .round))
                .frame(height: 72)
            FestivalName()
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Mountain Please")
    }
}
