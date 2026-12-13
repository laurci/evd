@preconcurrency import AVFoundation
import SwiftUI

/// Loads what is behind a page.
enum StoryFiles {
    static let longestVideo: TimeInterval = 15

    static func photo(_ media: StoryMedia) async -> UIImage? {
        switch media {
        case .photo(let url, _): await picture(url)
        case .shot(let shot): await CameraRoll.image(of: shot.id, size: CGSize(width: 1080, height: 1920))
        case .video: nil
        }
    }

    static func cover(of media: StoryMedia) async -> UIImage? {
        switch media {
        case .photo(_, let cover), .video(_, let cover): await picture(cover)
        case .shot(let shot): await CameraRoll.image(of: shot.id, size: CGSize(width: 200, height: 200))
        }
    }

    private static func picture(_ url: URL) async -> UIImage? {
        guard let (jpeg, _) = try? await URLSession.shared.data(from: url) else { return nil }
        return UIImage(data: jpeg)
    }

    static func video(_ media: StoryMedia) async -> AVAsset? {
        switch media {
        case .video(let url, _): AVURLAsset(url: url)
        case .shot(let shot): await CameraRoll.video(of: shot.id)
        case .photo: nil
        }
    }
}

extension StoryMedia {
    var isVideo: Bool {
        switch self {
        case .photo: false
        case .video: true
        case .shot(let shot): shot.isVideo
        }
    }

    var isShot: Bool {
        if case .shot = self { true } else { false }
    }
}

/// A page while it plays. `onReady` gets how many seconds it takes.
struct StoryPageView: View {
    let page: StoryPage
    let brand: StoryBrand
    let isPaused: Bool
    let onReady: @MainActor (TimeInterval) -> Void

    var body: some View {
        switch page.content {
        case .media(let media, let caption, _) where media.isVideo:
            StoryVideo(media: media, isPaused: isPaused, onReady: onReady)
                .overlay { StoryCaptionView(caption: caption, brand: brand) }
        case .media(let media, let caption, let look):
            StoryPhotoView(media: media, caption: caption, look: look, brand: brand, onReady: onReady)
        case .wrapped(let page):
            WrappedView(page: page, brand: brand, isPaused: isPaused)
                .task { onReady(8) }
        }
    }
}

private struct StoryPhotoView: View {
    let media: StoryMedia
    let caption: StoryCaption
    let look: StoryLook
    let brand: StoryBrand
    let onReady: @MainActor (TimeInterval) -> Void

    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var load = StoryLoad<UIImage>.loading
    @State private var zoom: CGFloat = 1

    var body: some View {
        StoryLoading(load: load) { image in
            StoryPhoto(image: image, isShot: media.isShot, caption: caption, look: look, brand: brand, zoom: zoom)
        }
        .task {
            let image = await StoryFiles.photo(media)
            guard !Task.isCancelled else { return }
            load = image.map(StoryLoad.ready) ?? .failed
            onReady(image == nil ? 3 : 6)
            if !reduceMotion { withAnimation(.linear(duration: 7)) { zoom = 1.12 } }
        }
    }
}

private struct StoryVideo: View {
    let media: StoryMedia
    let isPaused: Bool
    let onReady: @MainActor (TimeInterval) -> Void

    @State private var load = StoryLoad<AVPlayer>.loading

    var body: some View {
        StoryLoading(load: load) { PlayerView(player: $0, isPaused: isPaused) }
            .task {
                let video = await StoryFiles.video(media)
                let length = try? await video?.load(.duration).seconds
                guard !Task.isCancelled else { return }
                guard let video, let length, length > 0 else {
                    load = .failed
                    return onReady(3)
                }
                load = .ready(AVPlayer(playerItem: AVPlayerItem(asset: video)))
                onReady(min(length, StoryFiles.longestVideo))
            }
    }
}

private enum StoryLoad<Media> {
    case loading, failed
    case ready(Media)
}

private struct StoryLoading<Media, Content: View>: View {
    let load: StoryLoad<Media>
    @ViewBuilder let content: (Media) -> Content

    var body: some View {
        ZStack {
            Theme.card
            switch load {
            case .loading: ProgressView()
            case .failed: Label("This one couldn't be loaded", systemImage: "wifi.slash").foregroundStyle(Theme.muted)
            case .ready(let media): content(media)
            }
        }
        .frame(width: StoryCanvas.size.width, height: StoryCanvas.size.height)
    }
}

/// `VideoPlayer` would come with buttons.
private struct PlayerView: UIViewRepresentable {
    let player: AVPlayer
    let isPaused: Bool

    final class Surface: UIView {
        override class var layerClass: AnyClass { AVPlayerLayer.self }
    }

    func makeUIView(context: Context) -> Surface {
        Surface()
    }

    func updateUIView(_ surface: Surface, context: Context) {
        guard let layer = surface.layer as? AVPlayerLayer else { return }
        layer.player = player
        layer.videoGravity = .resizeAspectFill
        if isPaused { player.pause() } else { player.play() }
    }

    static func dismantleUIView(_ surface: Surface, coordinator: ()) {
        (surface.layer as? AVPlayerLayer)?.player?.pause()
    }
}

private struct WrappedView: View {
    let page: WrappedPage
    let brand: StoryBrand
    let isPaused: Bool

    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        TimelineView(.animation(minimumInterval: 1 / 30, paused: isPaused || reduceMotion)) { context in
            WrappedCanvas(page: page, brand: brand, time: context.date.timeIntervalSinceReferenceDate)
        }
    }
}
