import Evd
import SwiftUI

struct ScheduleView: View {
    private enum Load {
        case loading
        case loaded(Lineup)
        case failed(String)
    }

    @Environment(SessionStore.self) private var session
    @AppStorage(BraceletKey.id) private var braceletID: String?
    @State private var load = Load.loading
    @State private var pickedDay: Date?
    @State private var customizing: Evd_V1_ScheduledPerformance?
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Group {
                switch load {
                case .loading:
                    ProgressView()
                case .failed(let message):
                    ContentUnavailableView {
                        Label("Couldn't load the schedule", systemImage: "wifi.slash")
                    } description: {
                        Text(message)
                    } actions: {
                        Button("Try again") { Task { await reload() } }
                    }
                case .loaded(let lineup):
                    if let day = lineup.days.first(where: { $0 == pickedDay }) ?? lineup.dayToOpen {
                        TimelineView(.everyMinute) { context in
                            list(lineup, day: day, now: context.date)
                        }
                    } else {
                        ContentUnavailableView(
                            "No schedule yet",
                            systemImage: "calendar",
                            description: Text("Who plays shows up here once the festival announces it.")
                        )
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .screenBackground()
            .navigationTitle("Schedule")
            .task { await reload() }
            .sheet(item: $customizing) { performance in
                CustomReminder(performance: performance) { minutes in
                    Task { await remind(performance, minutes: minutes) }
                }
            }
            .alert("Couldn't change your reminder", isPresented: showsProblem, presenting: problem) { _ in
                Button("OK") {}
            } message: { problem in
                Text(problem)
            }
        }
    }

    private var showsProblem: Binding<Bool> {
        Binding(get: { problem != nil }, set: { if !$0 { problem = nil } })
    }

    private func list(_ lineup: Lineup, day: Date, now: Date) -> some View {
        List {
            if lineup.days.count > 1 {
                Picker("Day", selection: Binding(get: { day }, set: { pickedDay = $0 })) {
                    ForEach(lineup.days, id: \.self) { day in
                        Text(day.formatted(.dateTime.weekday(.abbreviated).day())).tag(day)
                    }
                }
                .pickerStyle(.segmented)
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }
            if braceletID == nil && lineup.performances.contains(where: \.hasRemindMinutesBefore) {
                NavigationLink {
                    PairView()
                } label: {
                    Label("Pair your bracelet to get your reminders", systemImage: "applewatch.radiowaves.left.and.right")
                        .font(.subheadline)
                }
                .listRowBackground(Theme.card)
            }
            Section {
                ForEach(lineup.performances(on: day)) { performance in
                    PerformanceRow(
                        performance: performance,
                        now: now,
                        onInterested: { interested in
                            Task {
                                if interested {
                                    await remind(performance, minutes: nil)
                                } else {
                                    await forget(performance)
                                }
                            }
                        },
                        onRemind: { minutes in Task { await remind(performance, minutes: minutes) } },
                        onCustomize: { customizing = performance }
                    )
                }
            } footer: {
                Text("Tap the heart and your bracelet reminds you before they start.")
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .refreshable { await reload() }
    }

    private func reload() async {
        do {
            load = .loaded(Lineup(performances: try await session.schedule()))
        } catch {
            if case .loaded = load { return }
            load = .failed(error.localizedDescription)
        }
    }

    private func remind(_ performance: Evd_V1_ScheduledPerformance, minutes: UInt32?) async {
        await change { try await session.markInterested(in: performance.id, remindMinutesBefore: minutes) }
    }

    private func forget(_ performance: Evd_V1_ScheduledPerformance) async {
        await change { try await session.unmarkInterested(in: performance.id) }
    }

    private func change(_ request: @MainActor () async throws -> Evd_V1_ScheduledPerformance) async {
        do {
            let changed = try await request()
            guard case .loaded(var lineup) = load else { return }
            lineup.replace(changed)
            load = .loaded(lineup)
        } catch {
            problem = error.localizedDescription
            await reload()
        }
    }
}

private struct PerformanceRow: View {
    let performance: Evd_V1_ScheduledPerformance
    let now: Date
    let onInterested: @MainActor (Bool) -> Void
    let onRemind: @MainActor (UInt32) -> Void
    let onCustomize: @MainActor () -> Void

    private var interested: Bool { performance.hasRemindMinutesBefore }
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
                } else if interested && !started {
                    reminderMenu
                }
            }
            Spacer()
            if interested || !started {
                Button {
                    onInterested(!interested)
                } label: {
                    Image(systemName: interested ? "heart.fill" : "heart")
                        .font(.title3)
                        .foregroundStyle(Theme.primary)
                        .frame(width: 44, height: 44)
                        .contentShape(.rect)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Interested in \(performance.artist)")
                .accessibilityAddTraits(interested ? .isSelected : [])
            }
        }
        .opacity(ended ? 0.5 : 1)
    }

    private var details: String {
        let times = "\(clock(performance.start)) – \(clock(performance.end))"
        return performance.stage.isEmpty ? times : "\(times) · \(performance.stage)"
    }

    private func clock(_ date: Date) -> String {
        date.formatted(date: .omitted, time: .shortened)
    }

    private var reminderMenu: some View {
        Menu {
            ForEach(Reminder.presets, id: \.self) { minutes in
                Button {
                    onRemind(minutes)
                } label: {
                    if minutes == performance.remindMinutesBefore {
                        Label("\(Reminder.text(minutes)) before", systemImage: "checkmark")
                    } else {
                        Text("\(Reminder.text(minutes)) before")
                    }
                }
            }
            Button("Another time…", action: onCustomize)
        } label: {
            Label("\(Reminder.text(performance.remindMinutesBefore)) before", systemImage: "bell.fill")
                .font(.subheadline)
                .foregroundStyle(Theme.primary)
        }
        .buttonStyle(.borderless)
        .accessibilityLabel("Reminder, \(Reminder.text(performance.remindMinutesBefore)) before")
    }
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
