import SwiftUI

/// Days, hours and minutes until the first artist plays.
struct Countdown: View {
    let left: TimeLeft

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
        VStack(alignment: .leading, spacing: 2) {
            Text("See you in")
                .font(.caption)
                .foregroundStyle(Theme.muted)
            HStack(spacing: 12) {
                ForEach(parts) { part in
                    HStack(alignment: .firstTextBaseline, spacing: 2) {
                        Text(part.value.formatted(.number.precision(.integerLength(2...)).grouping(.never)))
                            .font(.system(size: 28, weight: .black))
                            .fontWidth(.expanded)
                            .monospacedDigit()
                            .foregroundStyle(Theme.highlight)
                        Text(part.id.prefix(1))
                            .font(.subheadline.bold())
                            .foregroundStyle(Theme.muted)
                    }
                }
            }
            .lineLimit(1)
            .minimumScaleFactor(0.6)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("See you in " + parts.map { "\($0.value) \($0.id)" }.joined(separator: ", "))
    }
}
