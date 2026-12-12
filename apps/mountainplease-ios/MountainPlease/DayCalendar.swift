import Evd
import SwiftUI

/// Who plays in the twelve hours before and after the app was opened, and then the way to the full schedule.
struct DayCalendar: View {
    let performances: [Evd_V1_ScheduledPerformance]
    let window: DayWindow
    let now: Date
    let onPick: @MainActor (Evd_V1_ScheduledPerformance) -> Void
    let onFullSchedule: @MainActor () -> Void

    private static let hourHeight: CGFloat = 76
    private static let labelsWidth: CGFloat = 56
    private static let gap: CGFloat = 2
    private static let shortest: CGFloat = 26

    var body: some View {
        ScrollView {
            VStack(spacing: 0) {
                GeometryReader { area in
                    ZStack(alignment: .topLeading) {
                        ForEach(window.fullHours, id: \.self) { hour in
                            hourLine(hour).offset(y: y(hour) - 10)
                        }
                        nowLine.offset(x: Self.labelsWidth - 4, y: y(now) - 4)
                        ForEach(CalendarSlot.arrange(performances, in: window)) { slot in
                            block(slot, width: area.size.width - Self.labelsWidth)
                        }
                    }
                }
                .frame(height: y(window.end))
                end
            }
            .padding(.horizontal, 24)
        }
        .defaultScrollAnchor(.center, for: .initialOffset)
    }

    private func y(_ moment: Date) -> CGFloat {
        window.hours(to: moment) * Self.hourHeight
    }

    private func hourLine(_ hour: Date) -> some View {
        let isMidnight = Calendar.current.startOfDay(for: hour) == hour
        return HStack(spacing: 0) {
            Text(isMidnight ? hour.formatted(.dateTime.weekday(.abbreviated).day()) : clock(hour))
                .font(.caption.weight(isMidnight ? .bold : .regular))
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .foregroundStyle(isMidnight ? Theme.text : Theme.muted)
                .frame(width: Self.labelsWidth - 8, alignment: .leading)
            Rectangle()
                .fill(Theme.raised)
                .frame(height: 1)
                .padding(.leading, 8)
        }
        .frame(height: 20)
    }

    private var nowLine: some View {
        HStack(spacing: 0) {
            Circle().frame(width: 8, height: 8)
            Rectangle().frame(height: 2)
        }
        .foregroundStyle(Theme.highlight)
        .padding(.trailing, Self.labelsWidth - 4)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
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
            Text("That's the next 12 hours. Want to see everything?")
                .font(.subheadline)
                .multilineTextAlignment(.center)
                .foregroundStyle(Theme.muted)
            SubmitButton(title: "See the full schedule", busy: false, action: onFullSchedule)
        }
        .padding(.vertical, 24)
    }
}
