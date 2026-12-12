import Evd
import SwiftUI

/// Who plays, when and where, with a heart to be reminded of it.
struct PerformanceRow: View {
    let performance: Evd_V1_ScheduledPerformance
    let now: Date

    @Environment(LineupStore.self) private var store
    @State private var customizes = false
    @State private var problem: String?

    private var started: Bool { performance.start <= now }
    private var ended: Bool { performance.end <= now }

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                Text(performance.artist)
                    .font(.headline)
                    .foregroundStyle(Theme.text)
                Text(details)
                    .font(.subheadline)
                    .monospacedDigit()
                    .foregroundStyle(Theme.muted)
                if started && !ended {
                    Text("On now")
                        .font(.subheadline.bold())
                        .foregroundStyle(Theme.highlight)
                } else if performance.isFavourite && !started {
                    reminderMenu
                }
            }
            Spacer()
            if performance.isFavourite || !started {
                Button {
                    change {
                        if performance.isFavourite {
                            try await store.forget(performance.id)
                        } else {
                            try await store.remind(of: performance.id, minutes: nil)
                        }
                    }
                } label: {
                    Image(systemName: performance.isFavourite ? "heart.fill" : "heart")
                        .font(.title3)
                        .foregroundStyle(Theme.primary)
                        .frame(width: 44, height: 44)
                        .contentShape(.rect)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Favourite \(performance.artist)")
                .accessibilityAddTraits(performance.isFavourite ? .isSelected : [])
            }
        }
        .opacity(ended ? 0.5 : 1)
        .sheet(isPresented: $customizes) {
            CustomReminder(performance: performance) { minutes in remind(minutes) }
        }
        .alert("Couldn't change your reminder", isPresented: showsProblem, presenting: problem) { _ in
            Button("OK") {}
        } message: { problem in
            Text(problem)
        }
    }

    private var showsProblem: Binding<Bool> {
        Binding(get: { problem != nil }, set: { if !$0 { problem = nil } })
    }

    private var details: String {
        let times = "\(clock(performance.start)) – \(clock(performance.end))"
        return performance.stage.isEmpty ? times : "\(times) · \(performance.stage)"
    }

    private var reminderMenu: some View {
        Menu {
            ForEach(Reminder.presets, id: \.self) { minutes in
                Button {
                    remind(minutes)
                } label: {
                    if minutes == performance.remindMinutesBefore {
                        Label("\(Reminder.text(minutes)) before", systemImage: "checkmark")
                    } else {
                        Text("\(Reminder.text(minutes)) before")
                    }
                }
            }
            Button("Another time…") { customizes = true }
        } label: {
            Label("\(Reminder.text(performance.remindMinutesBefore)) before", systemImage: "bell.fill")
                .font(.subheadline)
                .foregroundStyle(Theme.primary)
        }
        .buttonStyle(.borderless)
        .accessibilityLabel("Reminder, \(Reminder.text(performance.remindMinutesBefore)) before")
    }

    private func remind(_ minutes: UInt32) {
        change { try await store.remind(of: performance.id, minutes: minutes) }
    }

    private func change(_ request: @escaping @MainActor () async throws -> Void) {
        Task {
            do {
                try await request()
            } catch {
                problem = error.localizedDescription
                await store.reload()
            }
        }
    }
}

func clock(_ date: Date) -> String {
    date.formatted(date: .omitted, time: .shortened)
}

private struct CustomReminder: View {
    let performance: Evd_V1_ScheduledPerformance
    let onSave: @MainActor (UInt32) -> Void

    @Environment(\.dismiss) private var dismiss
    @State private var hours: UInt32
    @State private var minutes: UInt32

    init(performance: Evd_V1_ScheduledPerformance, onSave: @escaping @MainActor (UInt32) -> Void) {
        self.performance = performance
        self.onSave = onSave
        _hours = State(initialValue: performance.remindMinutesBefore / 60)
        _minutes = State(initialValue: performance.remindMinutesBefore % 60)
    }

    private var total: UInt32 { hours * 60 + minutes }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Remind me before \(performance.artist)")
                .font(.title3.bold())
                .foregroundStyle(Theme.text)
            HStack(spacing: 0) {
                wheel("Hours", unit: "h", selection: $hours, values: 0...(Reminder.longest / 60))
                wheel("Minutes", unit: "min", selection: $minutes, values: 0...59)
            }
            SubmitButton(title: "Save", busy: false) {
                onSave(total)
                dismiss()
            }
            .disabled(!(1...Reminder.longest).contains(total))
        }
        .padding(24)
        .screenBackground()
        .presentationDetents([.medium])
    }

    private func wheel(_ title: String, unit: String, selection: Binding<UInt32>, values: ClosedRange<UInt32>) -> some View {
        Picker(title, selection: selection) {
            ForEach(Array(values), id: \.self) { Text("\($0) \(unit)") }
        }
        .pickerStyle(.wheel)
        .frame(maxWidth: .infinity)
    }
}
