import Evd
import SwiftUI

/// The balance, the cards to top it up with, and everything paid with the bracelet.
struct WalletView: View {
    private enum Load {
        case loading
        case loaded(Evd_V1_AttendeeWallet)
        case failed(String)
    }

    @Environment(SessionStore.self) private var session
    @State private var load = Load.loading

    var body: some View {
        Group {
            switch load {
            case .loading:
                ProgressView()
            case .failed(let message):
                ContentUnavailableView {
                    Label("Couldn't load your balance", systemImage: "wifi.slash")
                } description: {
                    Text(message)
                } actions: {
                    Button("Try again") { Task { await reload() } }
                }
            case .loaded(let wallet):
                list(wallet)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .screenBackground()
        .navigationTitle("Balance")
        .task { await reload() }
    }

    private func list(_ wallet: Evd_V1_AttendeeWallet) -> some View {
        List {
            Section {
                Text(money(wallet.balanceCents))
                    .font(.largeTitle.bold())
                    .monospacedDigit()
                    .foregroundStyle(Theme.text)
            } footer: {
                Text("Top-ups are coming soon. Until then, you can pay with your bracelet without a balance.")
            }
            .listRowBackground(Theme.card)
            Section {
                Text("No card yet").foregroundStyle(Theme.muted)
                Button("Add a card", systemImage: "plus") {}.disabled(true)
            } header: {
                Text("Cards")
            } footer: {
                Text("You'll add and remove your cards here once top-ups are ready.")
            }
            .listRowBackground(Theme.card)
            Section("Payments") {
                if wallet.payments.isEmpty {
                    Text("What you pay with your bracelet shows up here.").foregroundStyle(Theme.muted)
                }
                ForEach(wallet.payments, id: \.id) { payment in
                    row(payment, merchant: wallet.merchants[payment.merchantID] ?? "")
                }
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .refreshable { await reload() }
    }

    private func row(_ payment: Evd_V1_Charge, merchant: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                Text(merchant).foregroundStyle(Theme.text)
                if !payment.lines.isEmpty {
                    Text(payment.lines.map { "\($0.quantity) × \($0.name)" }.joined(separator: ", "))
                        .font(.subheadline)
                        .foregroundStyle(Theme.muted)
                }
                Text(payment.createdAt.date.formatted(date: .abbreviated, time: .shortened))
                    .font(.caption)
                    .foregroundStyle(Theme.muted)
            }
            Spacer()
            Text(money(payment.amountCents))
                .monospacedDigit()
                .foregroundStyle(Theme.text)
        }
    }

    private func reload() async {
        do {
            load = .loaded(try await session.wallet())
        } catch {
            if case .loaded = load { return }
            load = .failed(error.localizedDescription)
        }
    }
}
