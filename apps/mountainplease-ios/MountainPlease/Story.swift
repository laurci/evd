import Evd
import Foundation

enum StoryMedia: Equatable {
    /// From the organizers, each with a small picture of it.
    case photo(URL, cover: URL), video(URL, cover: URL)
    /// From the attendee.
    case shot(Shot)
}

/// One screen of a story.
struct StoryPage: Identifiable, Equatable {
    enum Content: Equatable {
        case media(StoryMedia, StoryCaption, StoryLook)
        case wrapped(WrappedPage)
    }

    let id: String
    let content: Content
}

/// A circle on the home screen, and what plays behind it: one stop of someone's night, or the whole festival.
struct StoryReel: Identifiable, Equatable {
    let id: String
    let title: String
    let subtitle: String
    let pages: [StoryPage]
}

extension StoryReel {
    private static let mostShots = 6

    /// Nil when neither the organizers nor the attendee have anything from this stop.
    init?(_ story: Evd_V1_Story) {
        let (start, end) = (story.period.startsAt.date, story.period.endsAt.date)
        let shots = CameraRoll.shots(from: start, to: end, limit: Self.mostShots).map(StoryMedia.shot)
        let media = Self.mix(story.media.compactMap(StoryMedia.init), shots)
        guard !media.isEmpty else { return nil }

        let id = "\(story.placeID)-\(story.period.startsAt.seconds)"
        let writer = StoryWriter(story)
        self.id = id
        title = story.name
        subtitle = start.formatted(.dateTime.weekday(.wide).hour().minute())
        pages = media.enumerated().map { index, media in
            StoryPage(id: "\(id)-\(index)", content: .media(media, writer.caption(index, for: media), writer.look(index)))
        }
    }

    /// Spreads both evenly, and keeps each in its own order.
    static func mix<Item>(_ media: [Item], _ shots: [Item]) -> [Item] {
        let media = media.enumerated().map { (at: (Double($0.offset) + 0.4) / Double(media.count), $0.element) }
        let shots = shots.enumerated().map { (at: (Double($0.offset) + 0.5) / Double(shots.count), $0.element) }
        return (media + shots).sorted { $0.at < $1.at }.map(\.1)
    }
}

private extension StoryMedia {
    init?(_ files: Evd_V1_MediaFiles) {
        guard let cover = Server.url(files.cover) else { return nil }
        let file: StoryMedia? = switch files.kind {
        case .photo(let path): Server.url(path).map { .photo($0, cover: cover) }
        case .video(let path): Server.url(path).map { .video($0, cover: cover) }
        case nil: nil
        }
        guard let file else { return nil }
        self = file
    }
}

extension Evd_V1_Story {
    /// The artist they saw, or where they were.
    var name: String { hasShow ? show.artist : place }
}
