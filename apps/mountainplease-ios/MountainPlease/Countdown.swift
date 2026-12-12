import SwiftUI

/// Days, hours and minutes until the festival starts.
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
                            .foregroundStyle(Theme.highlight)
                        Text(part.id)
                            .font(.caption)
                            .fontWidth(.standard)
                            .foregroundStyle(Theme.muted)
                    }
                }
            }
            .font(.system(size: 40, weight: .black))
            .fontWidth(.expanded)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Theme.card, in: .rect(cornerRadius: 14))
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("See you in " + parts.map { "\($0.value) \($0.id)" }.joined(separator: ", "))
    }
}
