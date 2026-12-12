import Evd
import Foundation

extension Evd_V1_ScheduledPerformance: @retroactive Identifiable {
    var start: Date { period.startsAt.date }
    var end: Date { period.endsAt.date }
}

/// Who plays, split into the days of the festival.
struct Lineup {
    private(set) var performances: [Evd_V1_ScheduledPerformance]
    private static let nightEnds: TimeInterval = 6 * 60 * 60

    /// The night after a day belongs to it, until 06:00.
    static func festivalDay(_ date: Date) -> Date {
        Calendar.current.startOfDay(for: date - nightEnds)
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
