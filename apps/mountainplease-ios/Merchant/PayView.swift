import Evd
import SwiftUI

/// The terminal side of a charge: lists bracelets near the phone with their owner's name. The merchant checks the
/// name with the person in front of them and confirms, which settles the charge with that bracelet.
struct PayView: View {
    let charge: Evd_V1_Charge
    /// Called with whether the charge was paid.
    let done: (Bool) -> Void

    private enum Stage {
        case choosing
        case settling
        case settled(Evd_V1_Charge)
        case failed(String)
    }

    private enum Owner {
        case lookingUp
        case paired(String)
        case unpaired
        case failed(String)
    }

    @Environment(TerminalStore.self) private var store
    @State private var link = BraceletLink()
    @State private var stage = Stage.choosing
    /// Bracelets that came close, in the order they did, until the phone stops hearing them.
    @State private var nearby: [String] = []
    @State private var owners: [String: Owner] = [:]

    var body: some View {
        VStack(spacing: 24) {
            Text(money(charge.amountCents))
                .font(.system(size: 64, weight: .black))
                .monospacedDigit()
                .foregroundStyle(Theme.text)
                .padding(.top, 32)
            status
            Spacer()
            action
        }
        .padding(24)
        .screenBackground()
        .sensoryFeedback(.success, trigger: paid)
        .onAppear { link.startScan() }
        .onDisappear { link.stopScan() }
        .onChange(of: link.close.map(\.id)) { _, close in notice(close) }
        .onChange(of: Set(link.heard.keys)) { _, heard in nearby.removeAll { !heard.contains($0) } }
    }

    private var paid: Bool {
        if case .settled(let charge) = stage { charge.status == .approved } else { false }
    }

    @ViewBuilder
    private var status: some View {
        switch stage {
        case .choosing where nearby.isEmpty:
            Image(systemName: "wave.3.right.circle.fill")
                .font(.system(size: 96))
                .foregroundStyle(Theme.highlight)
                .symbolEffect(.pulse)
            Text("Hold your bracelet near the phone")
                .font(.title3)
                .foregroundStyle(Theme.muted)
        case .choosing:
            Text("Ask their name, then confirm")
                .foregroundStyle(Theme.muted)
            ScrollView {
                VStack(spacing: 12) {
                    ForEach(nearby, id: \.self) { bracelet in
                        row(bracelet)
                    }
                }
            }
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
        case .failed(let message):
            ErrorLabel(message: message)
        }
    }

    private func row(_ bracelet: String) -> some View {
        HStack(spacing: 12) {
            VStack(alignment: .leading, spacing: 4) {
                switch owners[bracelet] ?? .lookingUp {
                case .lookingUp:
                    ProgressView().tint(Theme.muted)
                case .paired(let name):
                    Text(name).font(.title2.bold()).foregroundStyle(Theme.text)
                case .unpaired:
                    Text("Not paired").font(.title2.bold()).foregroundStyle(Theme.muted)
                case .failed(let message):
                    ErrorLabel(message: message)
                }
                Text(bracelet).font(.caption.monospaced()).foregroundStyle(Theme.muted)
            }
            Spacer()
            if case .paired = owners[bracelet] {
                Button("Confirm") { settle(with: bracelet) }
                    .buttonStyle(PrimaryButtonStyle())
                    .frame(maxWidth: 140)
            }
        }
        .padding(16)
        .background(Theme.card, in: .rect(cornerRadius: 14))
    }

    @ViewBuilder
    private var action: some View {
        switch stage {
        case .choosing, .settling:
            Button("Cancel") { done(false) }
                .frame(minHeight: 44)
        case .settled:
            SubmitButton(title: paid ? "New sale" : "Back to basket", busy: false) { done(paid) }
        case .failed:
            SubmitButton(title: "Try again", busy: false) { stage = .choosing }
            Button("Cancel") { done(false) }
                .frame(minHeight: 44)
        }
    }

    private func notice(_ close: [String]) {
        for bracelet in close where !nearby.contains(bracelet) {
            nearby.append(bracelet)
            guard owners[bracelet] == nil else { continue }
            owners[bracelet] = .lookingUp
            Task {
                do {
                    owners[bracelet] = try await store.owner(braceletID: bracelet).map(Owner.paired) ?? .unpaired
                } catch {
                    owners[bracelet] = .failed(error.localizedDescription)
                }
            }
        }
    }

    private func settle(with bracelet: String) {
        stage = .settling
        Task {
            do {
                let settled = try await store.settle(chargeID: charge.id, braceletID: bracelet)
                link.stopScan()
                stage = .settled(settled)
            } catch {
                stage = .failed(error.localizedDescription)
            }
        }
    }
}
