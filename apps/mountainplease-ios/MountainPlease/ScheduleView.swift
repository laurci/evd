import Evd
import SwiftUI

/// Everyone who plays, one festival day at a time.
struct ScheduleView: View {
    @Environment(LineupStore.self) private var store
    @AppStorage(BraceletKey.id) private var braceletID: String?
    @State private var pickedDay: Date?

    var body: some View {
        NavigationStack {
            Group {
                switch store.load {
                case .loading:
                    ProgressView()
                case .failed(let message):
                    LineupFailed(message: message)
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
            .task { await store.reload() }
        }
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
            if braceletID == nil && lineup.performances.contains(where: \.isFavourite) {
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
                    PerformanceRow(performance: performance, now: now)
                }
            } footer: {
                Text("Tap the heart and your bracelet reminds you before they start.")
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .refreshable { await store.reload() }
    }
}

struct LineupFailed: View {
    let message: String

    @Environment(LineupStore.self) private var store

    var body: some View {
        ContentUnavailableView {
            Label("Couldn't load the schedule", systemImage: "wifi.slash")
        } description: {
            Text(message)
        } actions: {
            Button("Try again") { Task { await store.reload() } }
        }
    }
}
