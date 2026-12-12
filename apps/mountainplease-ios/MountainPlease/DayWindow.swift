import Evd
import Foundation

/// The twelve hours before and after the moment the app was opened.
struct DayWindow {
    static let reach: TimeInterval = 12 * 60 * 60

    let opened: Date

    var start: Date { opened - Self.reach }
    var end: Date { opened + Self.reach }

    var fullHours: [Date] {
        guard let first = Calendar.current.dateInterval(of: .hour, for: start)?.end else { return [] }
        return Array(stride(from: first, to: end, by: 60 * 60))
    }

    /// How far into the window a moment is, in hours. Moments outside it count as its edge.
    func hours(to moment: Date) -> Double {
        min(max(moment, start), end).timeIntervalSince(start) / (60 * 60)
    }
}

/// A performance in a day's calendar. Those on at the same time share the width.
struct CalendarSlot: Identifiable {
    let performance: Evd_V1_ScheduledPerformance
    let column: Int
    let columns: Int

    var id: UInt32 { performance.id }

    static func arrange(_ performances: [Evd_V1_ScheduledPerformance], in window: DayWindow) -> [CalendarSlot] {
        var slots: [CalendarSlot] = []
        var together: [(performance: Evd_V1_ScheduledPerformance, column: Int)] = []
        var columnEnds: [Date] = []

        func close() {
            slots += together.map { CalendarSlot(performance: $0.performance, column: $0.column, columns: columnEnds.count) }
            together = []
            columnEnds = []
        }

        let shown = performances.filter { $0.start < window.end && $0.end > window.start }
        for performance in shown.sorted(by: { ($0.start, $1.end) < ($1.start, $0.end) }) {
            if columnEnds.allSatisfy({ $0 <= performance.start }) { close() }
            let column = columnEnds.firstIndex { $0 <= performance.start } ?? columnEnds.count
            if column == columnEnds.count {
                columnEnds.append(performance.end)
            } else {
                columnEnds[column] = performance.end
            }
            together.append((performance, column))
        }
        close()
        return slots
    }
}

/// What is left until a moment, with a started minute counted as a whole one.
struct TimeLeft: Equatable {
    let days: Int
    let hours: Int
    let minutes: Int

    init?(until moment: Date, from now: Date) {
        guard moment > now else { return nil }
        let total = Int((moment.timeIntervalSince(now) / 60).rounded(.up))
        (days, hours, minutes) = (total / (24 * 60), total / 60 % 24, total % 60)
    }
}
