import AuthenticationServices
import Evd
import SwiftUI

/// Picks an amount, then opens Stripe's page to pay it. Card details only ever go to Stripe.
struct TopUpView: View {
    let terms: Evd_V1_TopUpTerms
    /// Stripe's page is closed, so there may be new money in the wallet.
    let returned: @MainActor () async -> Void

    private static let suggestions: [UInt32] = [20, 50, 100, 200]

    @Environment(SessionStore.self) private var session
    @Environment(\.webAuthenticationSession) private var browser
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
                    Text("You pay on Stripe's page. We never see your card.")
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
        busy = true
        defer { busy = false }
        problem = nil
        do {
            let page = try await session.topUp(amountCents: cents)
            // Throws when they close the page, which says nothing about whether they paid first.
            _ = try? await browser.authenticate(
                using: page, callback: .customScheme("evd"), preferredBrowserSession: .ephemeral, additionalHeaderFields: [:]
            )
            await returned()
        } catch {
            problem = error.localizedDescription
        }
    }
}
