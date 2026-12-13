import Evd
import Foundation

/// One screen of the festival, wrapped.
enum WrappedPage: Equatable {
    case opening(festival: String, year: String)
    case time(minutes: Int, days: Int)
    case artists(count: Int, top: [String])
    case favourite(artist: String, stage: String, minutes: Int)
    case base(place: String, kind: Evd_V1_PlaceKind, minutes: Int)
    case people(Int)
    case night(latest: Date, walks: Int)
    case summary(festival: String, year: String, lines: [Line])

    struct Line: Equatable {
        let label: String
        let value: String
    }
}

extension StoryReel {
    init(_ wrapped: Evd_V1_Wrapped) {
        let year = wrapped.period.startsAt.date.formatted(.dateTime.year())
        let (minutes, days, artists) = (Int(wrapped.minutes), Int(wrapped.days), wrapped.artists)
        let base = wrapped.places.first { $0.kind != .toilets }
        let hours = "\((minutes / 60).formatted()) h \((minutes % 60).formatted()) min"

        var pages: [WrappedPage] = [.opening(festival: wrapped.festival, year: year), .time(minutes: minutes, days: days)]
        if !artists.isEmpty {
            pages.append(.artists(count: artists.count, top: artists.prefix(5).map(\.artist)))
        }
        if let first = artists.first {
            pages.append(.favourite(artist: first.artist, stage: first.stage, minutes: Int(first.minutes)))
        }
        if let base {
            pages.append(.base(place: base.place, kind: base.kind, minutes: Int(base.minutes)))
        }
        if wrapped.hasLatest {
            pages.append(.night(latest: wrapped.latest.date, walks: Int(wrapped.walks)))
        }
        if wrapped.people > 1 {
            pages.append(.people(Int(wrapped.people)))
        }
        let lines: [WrappedPage.Line?] = [
            .init(label: "Time there", value: hours),
            .init(label: artists.count == 1 ? "Artist" : "Artists", value: artists.count.formatted()),
            artists.first.map { .init(label: "Most of", value: $0.artist) },
            base.map { .init(label: "Home base", value: $0.place) },
            .init(label: days == 1 ? "Day" : "Days", value: days.formatted()),
        ]
        pages.append(.summary(festival: wrapped.festival, year: year, lines: lines.compactMap { $0 }))

        self.init(
            id: "wrapped-\(wrapped.period.startsAt.seconds)",
            title: "\(wrapped.festival) wrapped \(year)",
            subtitle: "",
            pages: pages.enumerated().map { index, page in
                StoryPage(id: "wrapped-\(index)", content: .wrapped(page))
            }
        )
    }
}
