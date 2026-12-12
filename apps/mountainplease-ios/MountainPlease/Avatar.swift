import Evd
import SwiftUI

/// The picture of a person or a group, or a gradient with the first letter of their name.
struct Avatar: View {
    let name: String
    /// The ID of their picture, nil without one.
    let picture: String?
    let size: CGFloat

    @Environment(SessionStore.self) private var session
    @State private var image: UIImage?

    var body: some View {
        AvatarFace(name: name, image: image, size: size)
            .task(id: picture) { image = await load() }
    }

    private func load() async -> UIImage? {
        guard let picture else { return nil }
        if let saved = FriendsCache.load(picture) { return UIImage(data: saved) }
        guard let jpeg = try? await session.signedIn({ try await $0.photo(id: picture) }) else { return nil }
        FriendsCache.save(jpeg, as: picture)
        return UIImage(data: jpeg)
    }
}

struct AvatarFace: View {
    let name: String
    let image: UIImage?
    let size: CGFloat

    var body: some View {
        ZStack {
            if let image {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFill()
            } else {
                let paint = AvatarPaint(name: name)
                MeshGradient(width: 3, height: 3, points: paint.points, colors: paint.colors)
                Text(paint.initial)
                    .font(.system(size: size * 0.46, weight: .bold, design: .rounded))
                    .foregroundStyle(Theme.ink)
            }
        }
        .frame(width: size, height: size)
        .clipShape(.circle)
        .accessibilityHidden(true)
    }
}

/// The same name gets the same colors on every phone. They are all light enough for `Theme.ink` on top.
struct AvatarPaint {
    private let seed: UInt64
    let initial: String

    init(name: String) {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        initial = name.first.map { String($0).uppercased() } ?? ""
        // FNV-1a. Swift's own hashes differ on every launch.
        seed = name.lowercased().utf8.reduce(0xCBF2_9CE4_8422_2325) { ($0 ^ UInt64($1)) &* 0x100_0000_01B3 }
    }

    var points: [SIMD2<Float>] {
        let middle = SIMD2(0.3 + 0.4 * Float(fraction(16)), 0.3 + 0.4 * Float(fraction(24)))
        return [[0, 0], [0.5, 0], [1, 0], [0, 0.5], middle, [1, 0.5], [0, 1], [0.5, 1], [1, 1]]
    }

    /// From one hue in the top left corner to a neighbouring one in the bottom right, brightest in the middle.
    var colors: [Color] {
        let hue = fraction(0)
        let spread = (0.14 + 0.12 * fraction(32)) * (fraction(40) < 0.5 ? 1 : -1)
        let steps: [(along: Double, saturation: Double)] = [
            (0, 0.55), (0.25, 0.5), (0.5, 0.45), (0.25, 0.5), (0.5, 0.25), (0.75, 0.5), (0.5, 0.45), (0.75, 0.5), (1, 0.55),
        ]
        return steps.map { step in
            let turned = hue + spread * step.along + 1
            return Color(hue: turned.truncatingRemainder(dividingBy: 1), saturation: step.saturation, brightness: 0.96)
        }
    }

    /// Eight bits of the seed, from 0 to 1.
    private func fraction(_ bit: UInt64) -> Double {
        Double((seed >> bit) & 0xFF) / 255
    }
}
