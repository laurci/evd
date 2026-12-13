import Evd
import Foundation

extension Evd_V1_ScheduledPerformance: @retroactive Identifiable {
    var start: Date { period.startsAt.date }
    var end: Date { period.endsAt.date }
    /// Whether the attendee tapped its heart.
    var isFavourite: Bool { hasRemindMinutesBefore }
}

/// Who plays, split into the days of the festival.
struct Lineup {
    private(set) var performances: [Evd_V1_ScheduledPerformance]
    /// Unset until the organizers decide.
    let festivalStart: Date?
    private let festivalEnd: Date?
    private static let nightEnds: TimeInterval = 6 * 60 * 60

    init(_ schedule: Evd_V1_AttendeeSchedule) {
        performances = schedule.performances
        festivalStart = schedule.hasFestival ? schedule.festival.startsAt.date : nil
        festivalEnd = schedule.hasFestival ? schedule.festival.endsAt.date : nil
    }

    /// The night after a day belongs to it, until 06:00.
    static func festivalDay(_ date: Date) -> Date {
        Calendar.current.startOfDay(for: date - nightEnds)
    }

    /// When the first artist plays, or the festival's start while nobody is announced.
    var opening: Date? {
        performances.map(\.start).min() ?? festivalStart
    }

    /// The stories of a night come at 09:00. People wait for them from the last show of the first night, until the morning
    /// after the festival.
    func awaitsStories(at now: Date) -> Bool {
        guard let start = opening, let end = performances.map(\.end).max() ?? festivalEnd else { return false }
        let firstDay = Self.festivalDay(start)
        let lastDay = Self.festivalDay(end - 1)
        let lastShow = performances(on: firstDay).map(\.start).max()
        guard
            let since = lastShow ?? Calendar.current.date(byAdding: .hour, value: 22, to: firstDay),
            let until = Calendar.current.date(byAdding: DateComponents(day: 1, hour: 9), to: lastDay)
        else { return false }
        return since <= now && now < until
    }

    var days: [Date] {
        Set(performances.map { Self.festivalDay($0.start) }).sorted()
    }

    /// Today, or else the first day that is still to come.
    var dayToOpen: Date? {
        let today = Self.festivalDay(.now)
        return days.first { $0 >= today } ?? days.last
    }

    func performances(on day: Date) -> [Evd_V1_ScheduledPerformance] {
        performances.filter { Self.festivalDay($0.start) == day }
    }

    func performance(_ id: UInt32) -> Evd_V1_ScheduledPerformance? {
        performances.first { $0.id == id }
    }

    mutating func replace(_ performance: Evd_V1_ScheduledPerformance) {
        guard let index = performances.firstIndex(where: { $0.id == performance.id }) else { return }
        performances[index] = performance
    }
}

/// How long before the start the bracelet gets its reminder.
enum Reminder {
    static let presets: [UInt32] = [5, 10, 15, 30, 60, 120]
    static let longest: UInt32 = 24 * 60

    static func text(_ minutes: UInt32) -> String {
        Duration.seconds(Int(minutes) * 60).formatted(.units(allowed: [.hours, .minutes], width: .abbreviated))
    }
}
