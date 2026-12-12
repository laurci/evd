import Evd
import SwiftUI

/// The balance, how to add to it, and everything that went in and out.
struct WalletView: View {
    private enum Load {
        case loading
        case loaded(Evd_V1_AttendeeWallet)
        case failed(String)
    }

    private enum Entry: Identifiable {
        case payment(Evd_V1_Charge)
        case topUp(Evd_V1_TopUp)

        var id: String {
            switch self {
            case .payment(let payment): "payment \(payment.id)"
            case .topUp(let topUp): "topUp \(topUp.id)"
            }
        }

        var date: Date {
            switch self {
            case .payment(let payment): payment.createdAt.date
            case .topUp(let topUp): topUp.paidAt.date
            }
        }
    }

    @Environment(SessionStore.self) private var session
    @State private var load = Load.loading
    @State private var toppingUp = false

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
        .onChange(of: topUps) { toppingUp = false }
        .sensoryFeedback(trigger: topUps) { before, _ in before == nil ? nil : .success }
    }

    private var topUps: Int? {
        if case .loaded(let wallet) = load { wallet.topUps.count } else { nil }
    }

    private func list(_ wallet: Evd_V1_AttendeeWallet) -> some View {
        List {
            Section {
                Text(amount(wallet.balanceCents, wallet))
                    .font(.largeTitle.bold())
                    .monospacedDigit()
                    .foregroundStyle(Theme.text)
                if wallet.hasTopUpTerms {
                    Button("Top up", systemImage: "plus") { toppingUp = true }
                }
                LabeledContent("Spent so far") {
                    Text(amount(wallet.spentCents, wallet)).monospacedDigit()
                }
            } footer: {
                if !wallet.hasTopUpTerms {
                    Text("Top-ups are coming soon. Until then, you can pay with your bracelet without a balance.")
                }
            }
            .listRowBackground(Theme.card)
            Section("History") {
                let entries = history(wallet)
                if entries.isEmpty {
                    Text("Your top-ups and what you pay with your bracelet show up here.").foregroundStyle(Theme.muted)
                }
                ForEach(entries) { entry in
                    row(entry, merchants: wallet.merchants)
                }
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .refreshable { await reload() }
        .sheet(isPresented: $toppingUp) {
            TopUpView(terms: wallet.topUpTerms, returned: reload)
        }
    }

    private func amount(_ cents: Int64, _ wallet: Evd_V1_AttendeeWallet) -> String {
        wallet.hasTopUpTerms ? money(cents, in: wallet.topUpTerms.currency) : money(cents)
    }

    private func history(_ wallet: Evd_V1_AttendeeWallet) -> [Entry] {
        (wallet.payments.map(Entry.payment) + wallet.topUps.map(Entry.topUp)).sorted { $0.date > $1.date }
    }

    private func row(_ entry: Entry, merchants: [UInt32: String]) -> some View {
        HStack(alignment: .firstTextBaseline) {
            VStack(alignment: .leading, spacing: 2) {
                switch entry {
                case .payment(let payment):
                    Text(merchants[payment.merchantID] ?? "").foregroundStyle(Theme.text)
                    if !payment.lines.isEmpty {
                        Text(payment.lines.map { "\($0.quantity) × \($0.name)" }.joined(separator: ", "))
                            .font(.subheadline)
                            .foregroundStyle(Theme.muted)
                    }
                case .topUp:
                    Text("Top-up").foregroundStyle(Theme.text)
                }
                Text(entry.date.formatted(date: .abbreviated, time: .shortened))
                    .font(.caption)
                    .foregroundStyle(Theme.muted)
            }
            Spacer()
            Group {
                switch entry {
                case .payment(let payment): Text("−\(money(payment.amountCents))")
                case .topUp(let topUp): Text("+\(money(topUp.amountCents))").bold()
                }
            }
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
