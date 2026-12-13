import Evd
import SwiftUI

/// The festival's name and colors.
struct StoryBrand: Equatable {
    let name: String
    let primary: Color
    let highlight: Color

    init(_ festival: Evd_V1_FestivalLook) {
        name = festival.name
        primary = Color(css: festival.primaryColor) ?? Theme.primary
        highlight = Color(css: festival.highlightColor) ?? Theme.highlight
    }
}

private extension Color {
    /// "#rrggbb"
    init?(css: String) {
        guard css.count == 7, let hex = UInt32(css.dropFirst(), radix: 16) else { return nil }
        self.init(hex: hex)
    }
}

/// Every page is laid out at this size, and scaled to fit the phone or the picture that people share.
enum StoryCanvas {
    static let size = CGSize(width: 360, height: 640)
}

extension View {
    /// Keeps text away from where Instagram puts its own.
    func storyMargins() -> some View {
        padding(.horizontal, 24)
            .padding(.top, 84)
            .padding(.bottom, 92)
    }
}

/// A photo with everything that goes on it.
struct StoryPhoto: View {
    let image: UIImage
    let isShot: Bool
    let caption: StoryCaption
    let look: StoryLook
    let brand: StoryBrand
    var zoom: CGFloat = 1

    var body: some View {
        ZStack {
            if isShot {
                Print(image: image, seed: caption.text.count)
            } else {
                Image(uiImage: image)
                    .resizable()
                    .scaledToFill()
                    .scaleEffect(zoom)
                    .frame(width: StoryCanvas.size.width, height: StoryCanvas.size.height)
                    .clipped()
                    .modifier(Looked(look: look, brand: brand))
            }
            StoryCaptionView(caption: caption, brand: brand)
        }
        .frame(width: StoryCanvas.size.width, height: StoryCanvas.size.height)
        .clipped()
    }
}

/// An instant photo in front of a blurred copy of itself. Fits photos of any shape.
private struct Print: View {
    let image: UIImage
    let seed: Int

    private var paper: CGSize {
        image.size.width > image.size.height ? CGSize(width: 290, height: 218) : CGSize(width: 224, height: 280)
    }

    var body: some View {
        ZStack {
            Image(uiImage: image)
                .resizable()
                .scaledToFill()
                .frame(width: StoryCanvas.size.width, height: StoryCanvas.size.height)
                .blur(radius: 30, opaque: true)
                .overlay(Color.black.opacity(0.35))
                .clipped()
            Image(uiImage: image)
                .resizable()
                .scaledToFill()
                .frame(width: paper.width, height: paper.height)
                .clipped()
                .padding(.horizontal, 12)
                .padding(.top, 12)
                .padding(.bottom, 44)
                .background(Color.white)
                .shadow(color: .black.opacity(0.5), radius: 18, y: 10)
                .rotationEffect(.degrees(seed.isMultiple(of: 2) ? -3 : 2.5))
                .offset(y: -42)
        }
    }
}

private struct Looked: ViewModifier {
    let look: StoryLook
    let brand: StoryBrand

    func body(content: Content) -> some View {
        switch look {
        case .vivid:
            content.saturation(1.25).contrast(1.08)
        case .golden:
            content.saturation(1.1).overlay {
                tint(brand.highlight, .clear, brand.primary).blendMode(.softLight)
            }
            .compositingGroup()
        case .duotone:
            content.grayscale(1).contrast(1.2).overlay {
                tint(brand.highlight, brand.primary).blendMode(.color)
            }
            .compositingGroup()
        case .film:
            content.saturation(0.75).contrast(1.12).overlay {
                RadialGradient(colors: [.clear, .black.opacity(0.6)], center: .center, startRadius: 160, endRadius: 400)
            }
        }
    }

    private func tint(_ colors: Color...) -> LinearGradient {
        LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing)
    }
}

/// The text of a page. Transparent everywhere else, so that it also goes on top of a video.
struct StoryCaptionView: View {
    let caption: StoryCaption
    let brand: StoryBrand

    var body: some View {
        ZStack {
            LinearGradient(
                stops: [
                    .init(color: .black.opacity(0.45), location: 0),
                    .init(color: .clear, location: 0.25),
                    .init(color: .clear, location: 0.5),
                    .init(color: .black.opacity(0.75), location: 1),
                ],
                startPoint: .top,
                endPoint: .bottom
            )
            VStack(alignment: .leading, spacing: 10) {
                Text(brand.name.uppercased())
                    .font(.system(size: 11, weight: .heavy))
                    .fontWidth(.expanded)
                    .tracking(1.5)
                    .foregroundStyle(.white.opacity(0.85))
                Spacer()
                text
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .storyMargins()
        }
        .frame(width: StoryCanvas.size.width, height: StoryCanvas.size.height)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(caption.text). \(caption.detail)")
    }

    @ViewBuilder
    private var text: some View {
        switch caption.style {
        case .poster:
            VStack(alignment: .leading, spacing: 8) {
                Text(caption.emoji).font(.system(size: 44))
                Text(caption.text.uppercased())
                    .font(.system(size: 44, weight: .black))
                    .fontWidth(.expanded)
                    .lineLimit(4)
                    .minimumScaleFactor(0.5)
                detail
            }
            .foregroundStyle(.white)
        case .ticket:
            HStack(spacing: 14) {
                Text(caption.emoji).font(.system(size: 38))
                VStack(alignment: .leading, spacing: 4) {
                    Text(caption.text)
                        .font(.system(size: 21, weight: .heavy))
                        .lineLimit(3)
                        .minimumScaleFactor(0.7)
                    Text(caption.detail).font(.system(size: 12, weight: .semibold)).opacity(0.75)
                }
            }
            .foregroundStyle(Theme.ink)
            .padding(16)
            .background(brand.highlight, in: .rect(cornerRadius: 18))
            .rotationEffect(.degrees(-2.5))
        case .neon:
            VStack(alignment: .leading, spacing: 10) {
                Text("\(caption.text) \(caption.emoji)")
                    .font(.system(size: 34, weight: .bold, design: .rounded))
                    .foregroundStyle(.white)
                    .shadow(color: brand.highlight, radius: 4)
                    .shadow(color: brand.highlight, radius: 16)
                    .lineLimit(4)
                    .minimumScaleFactor(0.6)
                detail.foregroundStyle(.white)
            }
        case .marker:
            VStack(alignment: .leading, spacing: 4) {
                Text("\(caption.text) \(caption.emoji)")
                    .font(.custom("MarkerFelt-Wide", fixedSize: 34))
                    .lineLimit(3)
                    .minimumScaleFactor(0.6)
                detail
            }
            .foregroundStyle(.white)
            .shadow(color: .black.opacity(0.6), radius: 6)
            .rotationEffect(.degrees(-2))
        }
    }

    private var detail: some View {
        Text(caption.detail).font(.system(size: 14, weight: .semibold)).opacity(0.9)
    }
}
