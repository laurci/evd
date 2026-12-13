import Evd
import Foundation

/// What is written on a page.
struct StoryCaption: Equatable {
    enum Style: CaseIterable {
        case poster, ticket, neon, marker
    }

    let text: String
    let detail: String
    let emoji: String
    let style: Style
}

/// What is done to the colors of a photo.
enum StoryLook: CaseIterable {
    case vivid, golden, duotone, film
}

/// Writes about a stop. It says the same every time, and something else about every other stop.
struct StoryWriter {
    private let story: Evd_V1_Story
    private let seed: Int

    init(_ story: Evd_V1_Story) {
        self.story = story
        seed = Int(story.placeID) * 7 + Int(story.period.startsAt.seconds / 60)
    }

    func caption(_ index: Int, for media: StoryMedia) -> StoryCaption {
        let styles = StoryCaption.Style.allCases
        let emoji = emojis[(seed + index) % emojis.count]
        if case .shot(let shot) = media {
            return StoryCaption(
                text: index == 0 ? story.name : Self.ofShots[(seed + index) % Self.ofShots.count],
                detail: "\(Self.clock(shot.takenAt)) · \(story.place)",
                emoji: emoji,
                style: .marker
            )
        }
        if index == 0 {
            return StoryCaption(text: story.name, detail: detail, emoji: emoji, style: .poster)
        }
        return StoryCaption(
            text: lines[(seed + index) % lines.count],
            detail: detail,
            emoji: emoji,
            style: styles[(seed + index) % styles.count]
        )
    }

    func look(_ index: Int) -> StoryLook {
        StoryLook.allCases[(seed + index) % StoryLook.allCases.count]
    }

    private static let ofShots = ["Through your eyes", "Shot by you", "Your view", "Keep this one", "Remember this?"]

    private static func clock(_ date: Date) -> String {
        date.formatted(date: .omitted, time: .shortened)
    }

    private var detail: String {
        let start = story.period.startsAt.date
        return "\(story.place) · \(start.formatted(.dateTime.weekday(.wide)))"
    }

    private var lines: [String] {
        let start = story.period.startsAt.date
        let duration = Duration.seconds(story.period.endsAt.date.timeIntervalSince(start))
            .formatted(.units(allowed: [.hours, .minutes], width: .wide))
        guard story.hasShow else {
            return ["Between two shows", "\(duration) at \(story.place)", "Nowhere else to be"]
        }
        let artist = story.show.artist
        let others = story.show.people > 1 ? ["You and \((story.show.people - 1).formatted()) others"] : []
        return others + [
            "You stayed for \(duration)",
            "Still hearing \(artist)?",
            "You were there",
            "\(artist), from up close",
            "Worth every step",
        ]
    }

    private static let byWord: [(word: String, emoji: String)] = [
        ("fire", "🔥"), ("rap", "🎤"), ("hip", "🎤"), ("rock", "🎸"), ("metal", "🤘"), ("jazz", "🎷"), ("techno", "🪩"),
        ("electr", "🪩"), ("disco", "🪩"), ("forest", "🌲"), ("wood", "🌲"), ("lake", "🌊"), ("river", "🌊"),
        ("mountain", "🏔️"), ("sun", "☀️"), ("night", "🌙"), ("moon", "🌙"), ("beer", "🍻"), ("wine", "🍷"),
        ("coffee", "☕️"), ("pizza", "🍕"), ("burger", "🍔"), ("taco", "🌮"), ("ice", "🍦"),
    ]

    private var emojis: [String] {
        let words = "\(story.name) \(story.place)".lowercased().split { !$0.isLetter }
        let fitting = Self.byWord.filter { entry in words.contains { $0.hasPrefix(entry.word) } }.map(\.emoji)
        let usual = switch story.kind {
        case .bar: ["🍻", "🍹", "🥂"]
        case .food: ["🍔", "🍟", "😋"]
        case .shop: ["🛍️", "👕"]
        case .entrance: ["🎟️", "👋"]
        case .camping: ["⛺️", "😴"]
        default: ["🎶", "🙌", "⚡️", "❤️‍🔥"]
        }
        return fitting + usual
    }
}
