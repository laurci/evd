import Evd
import SwiftUI

/// Who plays around now, and then the way to the full schedule. Before the opening it is the festival's first day,
/// and it starts with a countdown.
struct DayCalendar: View {
    let performances: [Evd_V1_ScheduledPerformance]
    /// Unset once the first artist has played.
    let opening: Date?
    let window: DayWindow
    let now: Date
    let onPick: @MainActor (Evd_V1_ScheduledPerformance) -> Void
    let onFullSchedule: @MainActor () -> Void

    private static let hourHeight: CGFloat = 76
    private static let labelsWidth: CGFloat = 56
    private static let gap: CGFloat = 2
    private static let shortest: CGFloat = 26
    /// How close to the hour the now line hides the hour's label, so they don't overlap.
    private static let labelClearance: TimeInterval = 15 * 60

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                GeometryReader { area in
                    ZStack(alignment: .topLeading) {
                        ForEach(window.fullHours, id: \.self) { hour in
                            hourLine(hour).offset(y: y(hour) - 10)
                        }
                        if let opening, let left = TimeLeft(until: opening, from: now) {
                            countdown(left, until: opening, width: area.size.width - Self.labelsWidth)
                        } else {
                            nowLine.offset(y: y(now) - 10)
                        }
                        ForEach(CalendarSlot.arrange(performances, in: window)) { slot in
                            block(slot, width: area.size.width - Self.labelsWidth)
                        }
                    }
                }
                .frame(height: y(window.end))
                if window.end != opening {
                    end
                }
            }
            .padding(.horizontal, 24)
            .padding(.top, 10)
        }
        .defaultScrollAnchor(opening == nil ? .center : .top, for: .initialOffset)
        .scrollBounceBehavior(.basedOnSize)
    }

    private func y(_ moment: Date) -> CGFloat {
        window.hours(to: moment) * Self.hourHeight
    }

    private func hourLine(_ hour: Date) -> some View {
        let isMidnight = Calendar.current.startOfDay(for: hour) == hour
        let isUnderNow = opening == nil && abs(hour.timeIntervalSince(now)) < Self.labelClearance
        return HStack(spacing: 0) {
            Text(isMidnight ? hour.formatted(.dateTime.weekday(.abbreviated).day()) : clock(hour))
                .font(.caption.weight(isMidnight ? .bold : .regular))
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .foregroundStyle(isMidnight ? Theme.text : Theme.muted)
                .frame(width: Self.labelsWidth - 8, alignment: .leading)
                .opacity(isUnderNow ? 0 : 1)
            Rectangle()
                .fill(Theme.raised)
                .frame(height: 1)
                .padding(.leading, 8)
        }
        .frame(height: 20)
    }

    private var nowLine: some View {
        HStack(spacing: 0) {
            Text(clock(now))
                .font(.caption.bold())
                .monospacedDigit()
                .foregroundStyle(Theme.ink)
                .padding(.horizontal, 6)
                .padding(.vertical, 2)
                .background(Theme.highlight, in: .capsule)
                .fixedSize()
                .padding(.leading, -6)
            Rectangle()
                .fill(Theme.highlight)
                .frame(height: 2)
        }
        .frame(height: 20)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func countdown(_ left: TimeLeft, until opening: Date, width: CGFloat) -> some View {
        Countdown(left: left)
            .padding(.horizontal, 14)
            .frame(width: width - Self.gap, height: y(opening) - Self.gap, alignment: .leading)
            .background(Theme.card)
            .overlay(alignment: .leading) {
                Rectangle()
                    .fill(Theme.highlight)
                    .frame(width: 3)
            }
            .clipShape(.rect(cornerRadius: 8))
            .offset(x: Self.labelsWidth)
    }

    private func block(_ slot: CalendarSlot, width: CGFloat) -> some View {
        let performance = slot.performance
        let column = width / CGFloat(slot.columns)
        let height = max(y(performance.end) - y(performance.start) - Self.gap, Self.shortest)
        let isOn = performance.start <= now && now < performance.end
        return Button {
            onPick(performance)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .top, spacing: 4) {
                    Text(performance.artist)
                        .font(.subheadline.bold())
                        .foregroundStyle(Theme.text)
                        .lineLimit(height > 70 ? 2 : 1)
                    Spacer(minLength: 0)
                    if performance.isFavourite {
                        Image(systemName: "heart.fill")
                            .font(.caption)
                            .foregroundStyle(Theme.primary)
                    }
                }
                if height > 44 {
                    Text(performance.stage.isEmpty ? clock(performance.start) : "\(clock(performance.start)) · \(performance.stage)")
                        .font(.caption)
                        .monospacedDigit()
                        .foregroundStyle(Theme.muted)
                        .lineLimit(1)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, height > 44 ? 8 : 3)
            .frame(width: column - Self.gap, height: height, alignment: .topLeading)
            .background(Theme.raised)
            .overlay(alignment: .leading) {
                Rectangle()
                    .fill(isOn ? Theme.highlight : Theme.primary)
                    .frame(width: 3)
            }
            .clipShape(.rect(cornerRadius: 8))
            .opacity(performance.end <= now ? 0.5 : 1)
        }
        .buttonStyle(.plain)
        .offset(x: Self.labelsWidth + CGFloat(slot.column) * column, y: y(performance.start))
        .accessibilityLabel("\(performance.artist), \(clock(performance.start)), \(performance.stage)")
        .accessibilityValue(performance.isFavourite ? "Favourite" : "")
    }

    private var end: some View {
        VStack(spacing: 12) {
            Text("That's \(opening == nil ? "the next 12 hours" : "the first day"). Want to see everything?")
                .font(.subheadline)
                .multilineTextAlignment(.center)
                .foregroundStyle(Theme.muted)
            SubmitButton(title: "See the full schedule", busy: false, action: onFullSchedule)
        }
        .padding(.vertical, 24)
    }
}
