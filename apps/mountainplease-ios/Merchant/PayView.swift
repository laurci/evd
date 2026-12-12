import Evd
import SwiftUI

/// The terminal side of a charge: waits for a bracelet held against the phone, then settles the charge with it.
struct PayView: View {
    let charge: Evd_V1_Charge
    /// Called with whether the charge was paid.
    let done: (Bool) -> Void

    private enum Stage {
        case waiting
        case settling
        case settled(Evd_V1_Charge)
        case failed(String)
    }

    @Environment(TerminalStore.self) private var store
    @State private var link = BraceletLink()
    @State private var stage = Stage.waiting

    var body: some View {
        VStack(spacing: 24) {
            Spacer()
            Text(money(charge.amountCents))
                .font(.system(size: 64, weight: .black))
                .monospacedDigit()
                .foregroundStyle(Theme.text)
            status
            Spacer()
            action
        }
        .padding(24)
        .screenBackground()
        .sensoryFeedback(.success, trigger: paid)
        .onAppear { link.startScan() }
        .onDisappear { link.stopScan() }
        .onChange(of: link.close.first?.id) { tryToPay() }
    }

    private var paid: Bool {
        if case .settled(let charge) = stage { charge.status == .approved } else { false }
    }

    @ViewBuilder
    private var status: some View {
        switch stage {
        case .waiting:
            Image(systemName: "wave.3.right.circle.fill")
                .font(.system(size: 96))
                .foregroundStyle(Theme.highlight)
                .symbolEffect(.pulse)
            Text("Hold your bracelet against the phone")
                .font(.title3)
                .foregroundStyle(Theme.muted)
        case .settling:
            ProgressView().controlSize(.large)
            Text("Paying…").foregroundStyle(Theme.muted)
        case .settled(let settled) where settled.status == .approved:
            Image(systemName: "checkmark.circle.fill")
                .font(.system(size: 96))
                .foregroundStyle(Theme.primary)
            Text("Paid").font(.title.bold()).foregroundStyle(Theme.text)
        case .settled:
            Image(systemName: "xmark.circle.fill")
                .font(.system(size: 96))
                .foregroundStyle(Theme.danger)
            Text("Declined").font(.title.bold()).foregroundStyle(Theme.text)
            Text("This bracelet isn't paired to anyone yet.").foregroundStyle(Theme.muted)
        case .failed(let message):
            ErrorLabel(message: message)
        }
    }

    @ViewBuilder
    private var action: some View {
        switch stage {
        case .waiting, .settling:
            Button("Cancel") { done(false) }
                .frame(minHeight: 44)
        case .settled:
            SubmitButton(title: paid ? "New sale" : "Back to basket", busy: false) { done(paid) }
        case .failed:
            SubmitButton(title: "Try again", busy: false) {
                stage = .waiting
                tryToPay()
            }
            Button("Cancel") { done(false) }
                .frame(minHeight: 44)
        }
    }

    private func tryToPay() {
        guard case .waiting = stage, let bracelet = link.close.first else { return }
        stage = .settling
        Task {
            do {
                let settled = try await store.settle(chargeID: charge.id, braceletID: bracelet.id)
                link.stopScan()
                stage = .settled(settled)
            } catch {
                stage = .failed(error.localizedDescription)
            }
        }
    }
}
