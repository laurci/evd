import Evd
import StripePaymentSheet
import SwiftUI

/// Picks an amount, then opens Stripe's sheet to pay it. Card details only ever go to Stripe.
struct TopUpView: View {
    let terms: Evd_V1_TopUpTerms
    /// Stripe's sheet is closed, so there may be new money in the wallet.
    let returned: @MainActor () async -> Void

    private static let suggestions: [UInt32] = [20, 50, 100, 200]

    @Environment(SessionStore.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var entered = "50"
    @State private var busy = false
    @State private var problem: String?
    @FocusState private var focused: Bool

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    HStack(spacing: 12) {
                        ForEach(Self.suggestions, id: \.self) { suggestion in
                            choice(suggestion)
                        }
                    }
                    VStack(alignment: .leading, spacing: 8) {
                        Text("Amount in \(terms.currency)").font(.subheadline).foregroundStyle(Theme.muted)
                        TextField("Amount", text: $entered)
                            .keyboardType(.numberPad)
                            .focused($focused)
                            .fieldStyle(focused: focused)
                        Text("From \(terms.minCents / 100) to \(terms.maxCents / 100)")
                            .font(.caption)
                            .foregroundStyle(Theme.muted)
                    }
                    if let problem {
                        ErrorLabel(message: problem)
                    }
                    SubmitButton(title: cents.map { "Pay \(money($0, in: terms.currency))" } ?? "Pay", busy: busy) {
                        Task { await pay() }
                    }
                    .disabled(cents == nil || busy)
                    Text("Your card goes straight to Stripe. We never see it.")
                        .font(.subheadline)
                        .foregroundStyle(Theme.muted)
                }
                .padding(24)
            }
            .scrollDismissesKeyboard(.interactively)
            .screenBackground()
            .navigationTitle("Top up")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { dismiss() }
                }
            }
        }
        .interactiveDismissDisabled(busy)
    }

    private var cents: UInt32? {
        guard let whole = UInt32(entered), whole <= terms.maxCents / 100, whole * 100 >= terms.minCents else { return nil }
        return whole * 100
    }

    private func choice(_ suggestion: UInt32) -> some View {
        let chosen = entered == String(suggestion)
        return Button {
            entered = String(suggestion)
            focused = false
        } label: {
            Text("\(suggestion)")
                .font(.headline)
                .foregroundStyle(Theme.text)
                .frame(maxWidth: .infinity, minHeight: 52)
                .background(Theme.card, in: .rect(cornerRadius: 14))
                .overlay {
                    RoundedRectangle(cornerRadius: 14)
                        .strokeBorder(chosen ? Theme.primary : Theme.control, lineWidth: chosen ? 2 : 1)
                }
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    private func pay() async {
        guard let cents else { return }
        focused = false
        busy = true
        defer { busy = false }
        problem = nil
        do {
            let result = await PaymentSheet(for: try await session.topUp(amountCents: cents)).present()
            await returned()
            if case .failed(let error) = result {
                problem = error.localizedDescription
            }
        } catch {
            problem = error.localizedDescription
        }
    }
}

private extension PaymentSheet {
    convenience init(for payment: Evd_V1_TopUpPayment) {
        STPAPIClient.shared.publishableKey = payment.publishableKey
        var configuration = Configuration()
        configuration.merchantDisplayName = "Mountain Please"
        if let merchantID = Bundle.main.object(forInfoDictionaryKey: "ApplePayMerchantID") as? String {
            // The country of the Stripe account.
            configuration.applePay = .init(merchantId: merchantID, merchantCountryCode: "RO")
        }
        configuration.returnURL = Bundle.main.bundleIdentifier.map { "\($0)://stripe" }
        configuration.style = .alwaysDark
        configuration.appearance.colors.primary = UIColor(Theme.primary)
        configuration.appearance.colors.background = UIColor(Theme.background)
        configuration.appearance.colors.componentBackground = UIColor(Theme.card)
        configuration.appearance.primaryButton.textColor = UIColor(Theme.ink)
        self.init(paymentIntentClientSecret: payment.clientSecret, configuration: configuration)
    }

    /// On top of whatever is on the screen.
    func present() async -> PaymentSheetResult {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard var top = scenes.compactMap(\.keyWindow).first?.rootViewController else { return .canceled }
        while let next = top.presentedViewController {
            top = next
        }
        return await withCheckedContinuation { continuation in
            present(from: top) { continuation.resume(returning: $0) }
        }
    }
}
