import Evd
import SwiftUI

struct SellView: View {
    let merchant: Evd_V1_Merchant

    @Environment(TerminalStore.self) private var store
    /// Quantity by item ID.
    @State private var basket: [UInt32: UInt32] = [:]
    @State private var paying: PendingCharge?
    @State private var busy = false
    @State private var error: String?

    private var lines: [(item: Evd_V1_Item, quantity: UInt32)] {
        merchant.items.compactMap { item in basket[item.id].map { (item, $0) } }
    }

    private var total: UInt32 {
        lines.reduce(0) { $0 + $1.item.priceCents * $1.quantity }
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                if merchant.items.isEmpty {
                    ContentUnavailableView(
                        "Nothing to sell yet",
                        systemImage: "list.bullet.rectangle",
                        description: Text("Add what you sell in the Menu tab.")
                    )
                } else {
                    ScrollView {
                        LazyVGrid(columns: [GridItem(.adaptive(minimum: 150), spacing: 12)], spacing: 12) {
                            ForEach(merchant.items, id: \.id) { item in
                                ItemTile(item: item, quantity: basket[item.id] ?? 0) {
                                    basket[item.id, default: 0] += 1
                                }
                            }
                        }
                        .padding(16)
                    }
                    checkout
                }
            }
            .screenBackground()
            .navigationTitle(merchant.name)
            .onChange(of: merchant) { _, menu in
                let sold = Set(menu.items.map(\.id))
                basket = basket.filter { sold.contains($0.key) }
            }
            .fullScreenCover(item: $paying) { pending in
                PayView(charge: pending.charge) { paid in
                    paying = nil
                    if paid {
                        basket = [:]
                    }
                }
            }
        }
    }

    private var checkout: some View {
        VStack(alignment: .leading, spacing: 12) {
            ForEach(lines, id: \.item.id) { line in
                HStack {
                    Button {
                        basket[line.item.id] = line.quantity > 1 ? line.quantity - 1 : nil
                    } label: {
                        Image(systemName: "minus.circle.fill").font(.title2)
                    }
                    .accessibilityLabel("Remove one \(line.item.name)")
                    Text("\(line.quantity) × \(line.item.name)").foregroundStyle(Theme.text)
                    Spacer()
                    Text(money(line.item.priceCents * line.quantity))
                        .monospacedDigit()
                        .foregroundStyle(Theme.muted)
                }
            }
            HStack {
                Text("Total").font(.title2.bold())
                Spacer()
                Text(money(total)).font(.title2.bold()).monospacedDigit()
            }
            .foregroundStyle(Theme.text)
            if let error {
                ErrorLabel(message: error)
            }
            SubmitButton(title: "Charge \(money(total))", busy: busy) {
                Task { await charge() }
            }
            .disabled(total == 0 || busy)
        }
        .padding(16)
        .background(Theme.card)
    }

    private func charge() async {
        busy = true
        error = nil
        let basket = Evd_V1_Basket.with { basket in
            basket.lines = lines.map { line in
                Evd_V1_LineItem.with {
                    $0.itemID = line.item.id
                    $0.quantity = line.quantity
                }
            }
        }
        do {
            paying = PendingCharge(charge: try await store.charge(basket))
        } catch {
            self.error = error.localizedDescription
        }
        busy = false
    }
}

private struct PendingCharge: Identifiable {
    let charge: Evd_V1_Charge
    var id: UInt32 { charge.id }
}

private struct ItemTile: View {
    let item: Evd_V1_Item
    let quantity: UInt32
    let add: () -> Void

    var body: some View {
        Button(action: add) {
            VStack(alignment: .leading, spacing: 6) {
                HStack(alignment: .top) {
                    Text(item.name)
                        .font(.headline)
                        .foregroundStyle(Theme.text)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                    Spacer()
                    if quantity > 0 {
                        Text("\(quantity)")
                            .font(.subheadline.bold())
                            .foregroundStyle(Theme.ink)
                            .padding(.horizontal, 8)
                            .padding(.vertical, 2)
                            .background(Theme.highlight, in: .capsule)
                    }
                }
                Spacer(minLength: 0)
                Text(money(item.priceCents))
                    .monospacedDigit()
                    .foregroundStyle(Theme.muted)
            }
            .frame(maxWidth: .infinity, minHeight: 96, alignment: .topLeading)
            .padding(14)
            .background(Theme.raised, in: .rect(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(item.name), \(money(item.priceCents))")
        .accessibilityValue(quantity > 0 ? "\(quantity) in basket" : "")
    }
}
