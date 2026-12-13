@preconcurrency import AVFoundation
@preconcurrency import Photos
import UIKit

/// A photo or a video that the attendee took.
struct Shot: Equatable, Sendable {
    /// In the phone's photos.
    let id: String
    let isVideo: Bool
    let takenAt: Date
}

/// The phone's own photos. Nothing here leaves the phone, unless someone shares a story.
enum CameraRoll {
    private static var access: PHAuthorizationStatus {
        PHPhotoLibrary.authorizationStatus(for: .readWrite)
    }

    /// The phone asks only once.
    static var canAskForAccess: Bool { access == .notDetermined }

    static func askForAccess() async {
        _ = await PHPhotoLibrary.requestAuthorization(for: .readWrite)
    }

    /// At most `limit` of what was taken then, spread over that time, the oldest first. Without access there is nothing.
    static func shots(from start: Date, to end: Date, limit: Int) -> [Shot] {
        guard access == .authorized || access == .limited else { return [] }
        let options = PHFetchOptions()
        options.predicate = NSPredicate(format: "creationDate >= %@ AND creationDate < %@", start as NSDate, end as NSDate)
        options.sortDescriptors = [NSSortDescriptor(key: "creationDate", ascending: true)]
        options.includeAssetSourceTypes = .typeUserLibrary
        let found = PHAsset.fetchAssets(with: options)
        let shots = (0..<found.count).map { found.object(at: $0) }.compactMap(Shot.init)
        guard shots.count > limit else { return shots }
        return (0..<limit).map { shots[$0 * shots.count / limit] }
    }

    static func image(of id: String, size: CGSize) async -> UIImage? {
        guard let asset = asset(id) else { return nil }
        let options = PHImageRequestOptions()
        options.deliveryMode = .highQualityFormat
        options.isNetworkAccessAllowed = true
        return await withCheckedContinuation { continuation in
            PHImageManager.default().requestImage(
                for: asset,
                targetSize: size,
                contentMode: .aspectFill,
                options: options
            ) { image, _ in
                continuation.resume(returning: image)
            }
        }
    }

    static func video(of id: String) async -> AVAsset? {
        guard let asset = asset(id) else { return nil }
        let options = PHVideoRequestOptions()
        options.deliveryMode = .highQualityFormat
        options.isNetworkAccessAllowed = true
        return await withCheckedContinuation { continuation in
            PHImageManager.default().requestAVAsset(forVideo: asset, options: options) { video, _, _ in
                nonisolated(unsafe) let video = video
                continuation.resume(returning: video)
            }
        }
    }

    private static func asset(_ id: String) -> PHAsset? {
        PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject
    }
}

private extension Shot {
    init?(_ asset: PHAsset) {
        guard let takenAt = asset.creationDate, !asset.mediaSubtypes.contains(.photoScreenshot) else { return nil }
        switch asset.mediaType {
        case .image: self.init(id: asset.localIdentifier, isVideo: false, takenAt: takenAt)
        case .video: self.init(id: asset.localIdentifier, isVideo: true, takenAt: takenAt)
        default: return nil
        }
    }
}
