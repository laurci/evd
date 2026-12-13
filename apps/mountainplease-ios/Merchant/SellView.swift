import Evd
import SwiftUI

struct SellView: View {
    let merchant: Evd_V1_Merchant

    @Environment(TerminalStore.self) private var store
    @Environment(\.horizontalSizeClass) private var sizeClass
    /// Quantity by item ID.
    @State private var basket: [UInt32: UInt32] = [:]
    @State private var paying: PendingCharge?
    @State private var busy = false
    @State private var error: String?
    @State private var link = BraceletLink()
    /// Who wears each bracelet that came close, with what they usually buy here.
    @State private var regulars: [String: Evd_V1_BraceletOwner] = [:]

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
                } else if sizeClass == .regular {
                    HStack(spacing: 0) {
                        menu
                        VStack(alignment: .leading, spacing: 12) {
                            HStack {
                                Text("Basket").font(.title2.bold()).foregroundStyle(Theme.text)
                                Spacer()
                                if !lines.isEmpty {
                                    clear
                                }
                            }
                            usuals
                            if lines.isEmpty {
                                Text("Tap items to add them.").foregroundStyle(Theme.muted)
                                Spacer()
                            } else {
                                ScrollView { basketLines }
                            }
                            checkout
                        }
                        .padding(20)
                        .frame(width: 380)
                        .frame(maxHeight: .infinity, alignment: .top)
                        .background(Theme.card.ignoresSafeArea())
                    }
                    .toolbar(.hidden, for: .navigationBar)
                } else {
                    menu
                    VStack(alignment: .leading, spacing: 12) {
                        usuals
                        basketLines
                        checkout
                    }
                    .padding(16)
                    .background(Theme.card)
                }
            }
            .screenBackground()
            .navigationTitle(merchant.name)
            .toolbar {
                if sizeClass != .regular, !lines.isEmpty {
                    ToolbarItem(placement: .topBarTrailing) { clear }
                }
            }
            .onAppear { link.startScan() }
            .onDisappear { link.stopScan() }
            .onChange(of: paying == nil) { _, idle in
                if idle { link.startScan() } else { link.stopScan() }
            }
            .onChange(of: link.close.map(\.id)) { _, close in lookUp(close) }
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

    /// Regulars standing at the phone, with a tap to put their usual in the basket.
    @ViewBuilder
    private var usuals: some View {
        let close = link.close.map(\.id).compactMap { regulars[$0] }.filter { !usual($0).isEmpty }
        ForEach(close, id: \.bracelet) { owner in
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 2) {
                    Text("\(owner.displayName) usually gets").font(.footnote).foregroundStyle(Theme.muted)
                    Text(usual(owner).map(\.name).joined(separator: ", "))
                        .font(.headline)
                        .foregroundStyle(Theme.text)
                        .lineLimit(2)
                }
                Spacer()
                Button("Add") {
                    for item in usual(owner) {
                        basket[item.id, default: 0] += 1
                    }
                }
                .buttonStyle(.borderedProminent)
                .tint(Theme.highlight)
            }
            .padding(12)
            .background(Theme.raised, in: .rect(cornerRadius: 12))
        }
    }

    private func usual(_ owner: Evd_V1_BraceletOwner) -> [Evd_V1_Item] {
        owner.usual.compactMap { line in merchant.items.first { $0.id == line.itemID } }
    }

    private func lookUp(_ close: [String]) {
        let unknown = close.filter { regulars[$0] == nil }
        guard !unknown.isEmpty else { return }
        Task {
            guard let owners = try? await store.owners(braceletIDs: unknown) else { return }
            for owner in owners where owner.hasDisplayName {
                regulars[owner.bracelet] = owner
            }
        }
    }

    private var clear: some View {
        Button("Clear", role: .destructive) { basket = [:] }
            .frame(minHeight: 44)
    }

    private var menu: some View {
        ScrollView {
            if sizeClass == .regular {
                Text(merchant.name)
                    .font(.largeTitle.bold())
                    .foregroundStyle(Theme.text)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 40)
                    .padding(.top, 24)
            }
            LazyVGrid(
                columns: [GridItem(.adaptive(minimum: sizeClass == .regular ? 180 : 150), spacing: 12)],
                spacing: 12
            ) {
                ForEach(merchant.items, id: \.id) { item in
                    ItemTile(item: item, quantity: basket[item.id] ?? 0, tall: sizeClass == .regular) {
                        basket[item.id, default: 0] += 1
                    }
                }
            }
            .padding(.horizontal, sizeClass == .regular ? 40 : 16)
            .padding(.vertical, sizeClass == .regular ? 20 : 16)
        }
        .frame(maxWidth: .infinity)
    }

    private var basketLines: some View {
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
                .swipeToRemove { basket[line.item.id] = nil }
                .accessibilityAction(named: "Remove \(line.item.name)") { basket[line.item.id] = nil }
            }
        }
    }

    private var checkout: some View {
        VStack(alignment: .leading, spacing: 12) {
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

private struct SwipeToRemove: ViewModifier {
    let remove: () -> Void
    @State private var offset: CGFloat = 0

    private static let threshold: CGFloat = 80

    func body(content: Content) -> some View {
        content
            .offset(x: offset)
            .background(alignment: .trailing) {
                Image(systemName: "trash.fill")
                    .foregroundStyle(Theme.danger)
                    .opacity(min(1, -offset / Self.threshold))
            }
            .contentShape(.rect)
            .gesture(
                DragGesture(minimumDistance: 16)
                    .onChanged { drag in
                        guard abs(drag.translation.width) > abs(drag.translation.height) else { return }
                        offset = min(0, drag.translation.width)
                    }
                    .onEnded { drag in
                        if drag.translation.width < -Self.threshold {
                            remove()
                        }
                        withAnimation(.snappy) { offset = 0 }
                    }
            )
    }
}

private extension View {
    func swipeToRemove(_ remove: @escaping () -> Void) -> some View {
        modifier(SwipeToRemove(remove: remove))
    }
}

private struct PendingCharge: Identifiable {
    let charge: Evd_V1_Charge
    var id: UInt32 { charge.id }
}

private struct ItemTile: View {
    let item: Evd_V1_Item
    let quantity: UInt32
    let tall: Bool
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
            .frame(maxWidth: .infinity, minHeight: tall ? 128 : 96, alignment: .topLeading)
            .padding(14)
            .background(Theme.raised, in: .rect(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(item.name), \(money(item.priceCents))")
        .accessibilityValue(quantity > 0 ? "\(quantity) in basket" : "")
    }
}
