@preconcurrency import AVFoundation
@preconcurrency import CoreImage
import SwiftUI

/// A page as a picture or a video of 1080 x 1920, the way it looks in the app.
enum StoryFile {
    case picture(URL)
    case video(URL)

    var url: URL {
        switch self {
        case .picture(let url), .video(let url): url
        }
    }
}

private struct NotShareable: LocalizedError {
    var errorDescription: String? { "This story couldn't be prepared. Check your connection and try again." }
}

extension StoryFile {
    private static let scale: CGFloat = 3

    @MainActor
    static func make(of page: StoryPage, brand: StoryBrand) async throws -> StoryFile {
        switch page.content {
        case .media(let media, let caption, _) where media.isVideo:
            let overlay = ImageRenderer(content: StoryCaptionView(caption: caption, brand: brand))
            overlay.scale = scale
            guard let video = try await localVideo(media), let png = overlay.uiImage?.pngData() else { throw NotShareable() }
            return .video(try await export(video, under: png))
        case .media(let media, let caption, let look):
            guard let image = await StoryFiles.photo(media) else { throw NotShareable() }
            return try picture(
                of: StoryPhoto(image: image, isShot: media.isShot, caption: caption, look: look, brand: brand)
            )
        case .wrapped(let page):
            return try picture(of: WrappedCanvas(page: page, brand: brand, time: 0))
        }
    }

    @MainActor
    private static func picture(of content: some View) throws -> StoryFile {
        let renderer = ImageRenderer(content: content)
        renderer.scale = scale
        renderer.isOpaque = true
        guard let jpeg = renderer.uiImage?.jpegData(compressionQuality: 0.9) else { throw NotShareable() }
        let url = URL.temporaryDirectory.appending(path: "story.jpg")
        try jpeg.write(to: url)
        return .picture(url)
    }

    /// Videos are only reliably exported from a file on the phone.
    private static func localVideo(_ media: StoryMedia) async throws -> AVAsset? {
        guard case .video(let url, _) = media else { return await StoryFiles.video(media) }
        let (download, _) = try await URLSession.shared.download(from: url)
        let file = URL.temporaryDirectory.appending(path: "original").appendingPathExtension(url.pathExtension)
        try? FileManager.default.removeItem(at: file)
        try FileManager.default.moveItem(at: download, to: file)
        return AVURLAsset(url: file)
    }

    /// The first 15 seconds of it.
    private static func export(_ video: AVAsset, under png: Data) async throws -> URL {
        let size = CGSize(width: StoryCanvas.size.width * scale, height: StoryCanvas.size.height * scale)
        guard
            let overlay = CIImage(data: png),
            let session = AVAssetExportSession(asset: video, presetName: AVAssetExportPresetHighestQuality)
        else { throw NotShareable() }

        let composition = AVMutableVideoComposition(asset: video, applyingCIFiltersWithHandler: { request in
            let frame = request.sourceImage
            let zoom = max(size.width / frame.extent.width, size.height / frame.extent.height)
            let filling = frame.transformed(by: CGAffineTransform(scaleX: zoom, y: zoom))
            let centred = filling.transformed(by: CGAffineTransform(
                translationX: size.width / 2 - filling.extent.midX,
                y: size.height / 2 - filling.extent.midY
            ))
            request.finish(with: overlay.composited(over: centred).cropped(to: CGRect(origin: .zero, size: size)), context: nil)
        })
        composition.renderSize = size
        session.videoComposition = composition
        let length = try await video.load(.duration)
        let longest = CMTime(seconds: StoryFiles.longestVideo, preferredTimescale: 600)
        session.timeRange = CMTimeRange(start: .zero, duration: min(length, longest))

        let url = URL.temporaryDirectory.appending(path: "story.mp4")
        try? FileManager.default.removeItem(at: url)
        try await session.export(to: url, as: .mp4)
        return url
    }
}

/// Opens Instagram with a story that is ready to be posted.
@MainActor
enum Instagram {
    private static var link: URL? {
        guard let app = Bundle.main.object(forInfoDictionaryKey: "FacebookAppID") as? String, !app.isEmpty else { return nil }
        return URL(string: "instagram-stories://share?source_application=\(app)")
    }

    static var isAvailable: Bool {
        link.map { UIApplication.shared.canOpenURL($0) } ?? false
    }

    static func open(with file: StoryFile) async throws {
        guard let link else { return }
        let key = switch file {
        case .picture: "com.instagram.sharedSticker.backgroundImage"
        case .video: "com.instagram.sharedSticker.backgroundVideo"
        }
        let data = try Data(contentsOf: file.url)
        UIPasteboard.general.setItems([[key: data]], options: [.expirationDate: Date.now.addingTimeInterval(5 * 60)])
        await UIApplication.shared.open(link)
    }
}

struct ShareSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
