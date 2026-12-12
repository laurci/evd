import SwiftUI

/// Keeps the space for the videos and photos that people will be offered.
struct StoriesRow: View {
    private static let size: CGFloat = 64

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 14) {
                ForEach(0..<6) { _ in
                    VStack(spacing: 6) {
                        Image(systemName: "play.fill")
                            .foregroundStyle(Theme.control)
                            .frame(width: Self.size - 8, height: Self.size - 8)
                            .background(Theme.card, in: .circle)
                            .frame(width: Self.size, height: Self.size)
                            .overlay { Circle().strokeBorder(Theme.control, style: StrokeStyle(lineWidth: 2, dash: [4, 4])) }
                        Text("Soon")
                            .font(.caption2)
                            .foregroundStyle(Theme.muted)
                    }
                }
            }
            .padding(.horizontal, 24)
        }
        .scrollIndicators(.hidden)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Stories are coming soon")
    }
}
