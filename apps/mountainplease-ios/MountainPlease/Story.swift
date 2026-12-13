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
    let title: String
    let subtitle: String
    let content: Content
}

/// What plays behind a circle on the home screen: a whole day, or the festival in numbers.
struct StoryReel: Identifiable, Equatable {
    let id: String
    let title: String
    let pages: [StoryPage]

    /// Where to go on watching. From the start when everything was seen.
    func firstPage(unseen seen: Set<StoryPage.ID>) -> Int {
        pages.firstIndex { !seen.contains($0.id) } ?? 0
    }

    func isNew(_ seen: Set<StoryPage.ID>) -> Bool {
        pages.contains { !seen.contains($0.id) }
    }
}

extension StoryReel {
    /// One for every day, with its stops in the order they were made. Days without any pictures are left out.
    static func days(of stops: [Evd_V1_Story]) -> [StoryReel] {
        Dictionary(grouping: stops) { Lineup.festivalDay($0.period.startsAt.date) }
            .sorted { $0.key < $1.key }
            .compactMap { day, stops in
                let pages = stops.flatMap(StoryPage.pages)
                guard !pages.isEmpty else { return nil }
                return StoryReel(
                    id: "day-\(Int(day.timeIntervalSince1970))",
                    title: day.formatted(.dateTime.weekday(.wide)),
                    pages: pages
                )
            }
    }
}

extension StoryPage {
    private static let mostShots = 6

    /// None when neither the organizers nor the attendee have anything from this stop.
    static func pages(of stop: Evd_V1_Story) -> [StoryPage] {
        let (start, end) = (stop.period.startsAt.date, stop.period.endsAt.date)
        let shots = CameraRoll.shots(from: start, to: end, limit: mostShots).map(StoryMedia.shot)
        let media = mix(stop.media.compactMap(StoryMedia.init), shots)
        let writer = StoryWriter(stop)
        return media.enumerated().map { index, media in
            StoryPage(
                id: media.id,
                title: stop.name,
                subtitle: start.formatted(.dateTime.weekday(.wide).hour().minute()),
                content: .media(media, writer.caption(index, for: media), writer.look(index))
            )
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
    var id: String {
        switch self {
        case .photo(let url, _), .video(let url, _): url.lastPathComponent
        case .shot(let shot): shot.id
        }
    }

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
