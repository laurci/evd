import Evd
import SwiftUI

/// A page of the wrapped, at a moment of its background's movement.
struct WrappedCanvas: View {
    let page: WrappedPage
    let brand: StoryBrand
    let time: TimeInterval

    var body: some View {
        let paint = WrappedPaint(page)
        ZStack {
            WrappedBackdrop(paint: paint, time: time)
            VStack(alignment: .leading, spacing: 12) {
                Text(brand.name.uppercased())
                    .font(.system(size: 11, weight: .heavy))
                    .fontWidth(.expanded)
                    .tracking(1.5)
                    .opacity(0.8)
                Spacer()
                content
            }
            .foregroundStyle(paint.ink)
            .frame(maxWidth: .infinity, alignment: .leading)
            .storyMargins()
        }
        .frame(width: StoryCanvas.size.width, height: StoryCanvas.size.height)
        .clipped()
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private var content: some View {
        switch page {
        case .opening(let festival, let year):
            big(festival, size: 46)
            big("Wrapped", size: 46)
            huge(year)
            small("This was your festival.")
        case .time(let minutes, let days):
            small("You were here for")
            if minutes < 120 {
                huge(minutes.formatted())
                big("minutes", size: 34)
            } else {
                huge((minutes / 60).formatted())
                big("hours", size: 34)
            }
            if minutes >= 180 {
                small(days > 1 ? "Over \(days) days. That's \(minutes / 90) football matches." : "That's \(minutes / 90) football matches.")
            }
        case .artists(let count, let top):
            small("You saw")
            huge(count.formatted())
            big(count == 1 ? "artist" : "artists", size: 34)
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(top.enumerated()), id: \.offset) { index, artist in
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text((index + 1).formatted()).opacity(0.6)
                        Text(artist).lineLimit(1).minimumScaleFactor(0.6)
                    }
                    .font(.system(size: 19, weight: .heavy))
                }
            }
            .padding(.top, 8)
        case .favourite(let artist, let stage, let minutes):
            small("Nobody kept you longer than")
            big(artist, size: 56)
            small("\(minutes.formatted()) minutes at \(stage)")
        case .base(let place, let kind, let minutes):
            Text(kind.emoji).font(.system(size: 80))
            small("Your home base")
            big(place, size: 48)
            small(minutes < 120 ? "\(minutes) minutes, and you'd do it again." : "\(minutes / 60) hours, and you'd do it again.")
        case .night(let latest, let walks):
            small("Your latest night ended at")
            huge(latest.formatted(date: .omitted, time: .shortened))
            small("On \(latest.formatted(.dateTime.weekday(.wide))). Sleep is for after the festival.")
            if walks > 1 {
                small("You changed places \(walks.formatted()) times.")
            }
        case .people(let people):
            small("You were one of")
            huge(people.formatted())
            small("people at \(brand.name).")
        case .summary(let festival, let year, let lines):
            big("\(festival) wrapped \(year)", size: 30)
            VStack(alignment: .leading, spacing: 12) {
                ForEach(lines, id: \.label) { line in
                    VStack(alignment: .leading, spacing: 0) {
                        Text(line.label).font(.system(size: 13, weight: .semibold)).opacity(0.85)
                        Text(line.value)
                            .font(.system(size: 25, weight: .black))
                            .fontWidth(.expanded)
                            .lineLimit(1)
                            .minimumScaleFactor(0.5)
                    }
                }
            }
            .padding(.top, 8)
        }
    }

    private func huge(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 108, weight: .black))
            .fontWidth(.expanded)
            .monospacedDigit()
            .lineLimit(1)
            .minimumScaleFactor(0.3)
    }

    private func big(_ text: String, size: CGFloat) -> some View {
        Text(text)
            .font(.system(size: size, weight: .black))
            .fontWidth(.expanded)
            .lineLimit(3)
            .minimumScaleFactor(0.4)
    }

    private func small(_ text: String) -> some View {
        Text(text).font(.system(size: 18, weight: .bold)).fixedSize(horizontal: false, vertical: true)
    }
}

private extension Evd_V1_PlaceKind {
    var emoji: String {
        switch self {
        case .stage: "🎸"
        case .bar: "🍻"
        case .food: "🍔"
        case .shop: "🛍️"
        case .entrance: "🎟️"
        case .camping: "⛺️"
        default: "📍"
        }
    }
}

/// The colors of a page, and the shapes behind its text.
struct WrappedPaint {
    enum Pattern {
        case rings, bars, ridges, discs
    }

    /// From the top left corner to the bottom right one.
    let colors: [Color]
    let ink: Color
    let pattern: Pattern

    private init(_ colors: [UInt32], ink: UInt32, _ pattern: Pattern) {
        self.colors = colors.map { Color(hex: $0) }
        self.ink = Color(hex: ink)
        self.pattern = pattern
    }

    init(_ page: WrappedPage) {
        self = switch page {
        case .opening: Self([0xD63A14, 0xD6155F, 0x7A1FFF, 0x2A0A6B], ink: 0xFFFFFF, .ridges)
        case .time: Self([0xD8FF3E, 0x7DF27A, 0x1FD6A8, 0x12B5C9], ink: 0x0B1F1A, .rings)
        case .artists: Self([0xE0186C, 0xA3129C, 0x7209B7, 0x3B0CA3], ink: 0xFFFFFF, .bars)
        case .favourite: Self([0xFFD23F, 0xFF9F1C, 0xFF5D5D, 0xFF3D9A], ink: 0x2B0A1E, .discs)
        case .base: Self([0x00798A, 0x0068CC, 0x3A4BFF, 0x5B2EFF], ink: 0xFFFFFF, .rings)
        case .night: Self([0x0B1340, 0x1E2A8A, 0x5B2A9D, 0xC2417C], ink: 0xFFFFFF, .ridges)
        case .people: Self([0xFFB3D9, 0xFF7AB6, 0xFF6F61, 0xFFC15E], ink: 0x35081F, .discs)
        case .summary: Self([0x10122B, 0x4316A8, 0x8E1699, 0xC22A3A], ink: 0xFFFFFF, .bars)
        }
    }
}

/// A gradient that flows slowly, with shapes that move along. `time` is in seconds.
struct WrappedBackdrop: View {
    let paint: WrappedPaint
    let time: TimeInterval

    var body: some View {
        MeshGradient(width: 3, height: 3, points: points, colors: mesh)
            .overlay { Canvas { context, size in draw(in: &context, size: size) } }
    }

    private var points: [SIMD2<Float>] {
        let (x, y) = (Float(sin(time * 0.7)) * 0.14, Float(cos(time * 0.5)) * 0.14)
        return [
            [0, 0], [0.5 + x, 0], [1, 0],
            [0, 0.5 - y], [0.5 - x, 0.5 + y], [1, 0.5 + x],
            [0, 1], [0.5 - y, 1], [1, 1],
        ]
    }

    private var mesh: [Color] {
        let colors = paint.colors
        return [colors[0], colors[0], colors[1], colors[1], colors[2], colors[2], colors[2], colors[3], colors[3]]
    }

    private func draw(in context: inout GraphicsContext, size: CGSize) {
        let shade = GraphicsContext.Shading.color(paint.ink.opacity(0.13))
        switch paint.pattern {
        case .rings:
            for ring in 0..<7 {
                let radius = size.width * (0.16 + 0.15 * CGFloat(ring) + 0.02 * sin(time + Double(ring)))
                context.stroke(circle(x: size.width * 0.88, y: size.height * 0.2, radius: radius), with: shade, lineWidth: 12)
            }
        case .discs:
            for disc in 0..<3 {
                let turn = time * 0.35 + Double(disc) * 2.1
                let x = size.width * (0.62 + 0.28 * cos(turn)), y = size.height * (0.24 + 0.13 * sin(turn))
                context.fill(circle(x: x, y: y, radius: size.width * (0.2 + 0.09 * CGFloat(disc))), with: shade)
            }
        case .bars:
            let width = size.width / 12
            for bar in 0..<12 {
                let height = size.height * (0.13 + 0.09 * sin(time * 1.6 + Double(bar) * 0.9))
                let rect = CGRect(x: CGFloat(bar) * width + 3, y: 0, width: width - 6, height: height)
                context.fill(Path(roundedRect: rect, cornerRadius: 4), with: shade)
            }
        case .ridges:
            for ridge in 0..<4 {
                let drift = 14 * sin(time * 0.4 + Double(ridge))
                let rect = CGRect(x: -20 + drift, y: 70 + CGFloat(ridge) * 46, width: size.width + 40, height: 130)
                context.stroke(
                    Ridge().path(in: rect),
                    with: shade,
                    style: StrokeStyle(lineWidth: 6, lineCap: .round, lineJoin: .round)
                )
            }
        }
    }

    private func circle(x: CGFloat, y: CGFloat, radius: CGFloat) -> Path {
        Path(ellipseIn: CGRect(x: x - radius, y: y - radius, width: radius * 2, height: radius * 2))
    }
}
