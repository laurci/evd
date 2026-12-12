import SwiftUI

/// Days, hours and minutes until the festival starts.
struct Countdown: View {
    let left: TimeLeft
    /// On one line, for when the festival is about to start.
    let isShort: Bool

    private struct Part: Identifiable {
        let value: Int
        let id: String

        init(_ value: Int, _ unit: String) {
            self.value = value
            id = value == 1 ? unit : unit + "s"
        }
    }

    private var parts: [Part] {
        let clock = [Part(left.hours, "hour"), Part(left.minutes, "minute")]
        return left.days == 0 ? clock : [Part(left.days, "day")] + clock
    }

    var body: some View {
        Group {
            if isShort {
                Text("See you in \(Reminder.text(UInt32(left.hours * 60 + left.minutes)))")
                    .font(.subheadline.bold())
                    .foregroundStyle(Theme.highlight)
            } else {
                numbers
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("See you in " + parts.map { "\($0.value) \($0.id)" }.joined(separator: ", "))
    }

    private var numbers: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("See you in")
                .font(.subheadline)
                .foregroundStyle(Theme.muted)
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                ForEach(parts) { part in
                    if part.id != parts[0].id {
                        Text(":").foregroundStyle(Theme.control)
                    }
                    VStack(spacing: 0) {
                        Text(part.value.formatted(.number.precision(.integerLength(2...)).grouping(.never)))
                            .monospacedDigit()
                            .lineLimit(1)
                            .minimumScaleFactor(0.6)
                            .foregroundStyle(Theme.highlight)
                        Text(part.id)
                            .font(.caption)
                            .fontWidth(.standard)
                            .foregroundStyle(Theme.muted)
                    }
                }
            }
            .font(.system(size: 34, weight: .black))
            .fontWidth(.expanded)
        }
    }
}
