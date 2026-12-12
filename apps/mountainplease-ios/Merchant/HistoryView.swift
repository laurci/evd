import Evd
import SwiftUI

struct HistoryView: View {
    private enum Load {
        case loading
        case loaded(Evd_V1_TerminalHistoryResponse)
        case failed(String)
    }

    @Environment(TerminalStore.self) private var store
    @State private var load = Load.loading

    var body: some View {
        NavigationStack {
            Group {
                switch load {
                case .loading:
                    ProgressView()
                case .failed(let message):
                    ContentUnavailableView {
                        Label("Couldn't load sales", systemImage: "wifi.slash")
                    } description: {
                        Text(message)
                    } actions: {
                        Button("Try again") { Task { await reload() } }
                    }
                case .loaded(let history) where history.charges.isEmpty:
                    ContentUnavailableView(
                        "No sales yet",
                        systemImage: "clock.arrow.circlepath",
                        description: Text("Charges show up here once a bracelet pays or is declined.")
                    )
                case .loaded(let history):
                    list(history)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .screenBackground()
            .navigationTitle("History")
            .task { await reload() }
        }
    }

    private func list(_ history: Evd_V1_TerminalHistoryResponse) -> some View {
        let today = history.charges.filter { $0.status == .approved && Calendar.current.isDateInToday($0.createdAt.date) }
        return List {
            Section {
                HStack {
                    Text("Taken today").foregroundStyle(Theme.muted)
                    Spacer()
                    Text(money(today.reduce(0) { $0 + $1.amountCents }))
                        .font(.title2.bold())
                        .monospacedDigit()
                        .foregroundStyle(Theme.text)
                }
                Text("\(today.count) paid \(today.count == 1 ? "sale" : "sales")").foregroundStyle(Theme.muted)
            }
            .listRowBackground(Theme.card)
            Section("Sales") {
                ForEach(history.charges, id: \.id) { charge in
                    row(charge, wearer: charge.hasBracelet ? history.wearers[charge.bracelet] : nil)
                }
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .refreshable { await reload() }
    }

    private func row(_ charge: Evd_V1_Charge, wearer: String?) -> some View {
        let approved = charge.status == .approved
        let time = charge.createdAt.date.formatted(date: .abbreviated, time: .shortened)
        return HStack {
            VStack(alignment: .leading, spacing: 2) {
                Text(wearer ?? (approved ? "Unknown" : "Declined"))
                    .foregroundStyle(approved ? Theme.text : Theme.muted)
                Text(charge.status == .balanceTooLow ? "\(time), balance too low" : time)
                    .font(.caption)
                    .foregroundStyle(Theme.muted)
            }
            Spacer()
            Text(money(charge.amountCents))
                .monospacedDigit()
                .strikethrough(!approved)
                .foregroundStyle(approved ? Theme.text : Theme.muted)
        }
    }

    private func reload() async {
        do {
            load = .loaded(try await store.history())
        } catch {
            load = .failed(error.localizedDescription)
        }
    }
}
