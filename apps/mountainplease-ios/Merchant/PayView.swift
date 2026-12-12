import Evd
import SwiftUI

/// The terminal side of a charge: lists bracelets near the phone with their owner's name. The merchant picks who
/// pays, checks the name with them and confirms, which settles the charge with that bracelet.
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
    @State private var payer: String?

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
        .frame(maxWidth: 560)
        .padding(24)
        .frame(maxWidth: .infinity)
        .screenBackground()
        .sensoryFeedback(.success, trigger: paid)
        .onAppear { link.startScan() }
        .onDisappear { link.stopScan() }
        .onChange(of: link.close.map(\.id)) { _, close in notice(close) }
        .onChange(of: Set(link.heard.keys)) { _, heard in
            nearby.removeAll { !heard.contains($0) }
            if let payer, !nearby.contains(payer) {
                self.payer = nil
            }
        }
    }

    /// The bracelet that pays: the only one in range, or the one the merchant tapped when there are several.
    private var chosen: String? {
        nearby.count == 1 ? nearby.first : payer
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
        case .choosing where nearby.count == 1:
            Text("Check their name")
                .foregroundStyle(Theme.muted)
            ForEach(nearby, id: \.self) { bracelet in
                label(bracelet)
                    .padding(16)
                    .background(Theme.card, in: .rect(cornerRadius: 14))
            }
        case .choosing:
            Text("Tap who's paying and check their name")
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
        case .settled(let settled):
            Image(systemName: "xmark.circle.fill")
                .font(.system(size: 96))
                .foregroundStyle(Theme.danger)
            Text(settled.status == .balanceTooLow ? "Balance too low" : "Declined")
                .font(.title.bold())
                .foregroundStyle(Theme.text)
            if settled.status == .balanceTooLow {
                Text("They can top up in their app and pay again.").foregroundStyle(Theme.muted)
            }
        case .failed(let message):
            ErrorLabel(message: message)
        }
    }

    private func name(_ bracelet: String) -> String? {
        if case .paired(let name) = owners[bracelet] { name } else { nil }
    }

    private func row(_ bracelet: String) -> some View {
        let chosen = payer == bracelet
        return Button {
            payer = bracelet
        } label: {
            label(bracelet)
                .padding(16)
                .background(Theme.card, in: .rect(cornerRadius: 14))
                .overlay {
                    RoundedRectangle(cornerRadius: 14)
                        .strokeBorder(chosen ? Theme.highlight : .clear, lineWidth: 2)
                }
        }
        .buttonStyle(.plain)
        .disabled(name(bracelet) == nil)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    private func label(_ bracelet: String) -> some View {
        HStack(spacing: 12) {
            Group {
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
            }
            Spacer()
            if nearby.count > 1, payer == bracelet {
                Image(systemName: "checkmark.circle.fill")
                    .font(.title2)
                    .foregroundStyle(Theme.highlight)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(.rect)
    }

    @ViewBuilder
    private var action: some View {
        switch stage {
        case .choosing:
            if let chosen, let name = name(chosen) {
                SubmitButton(title: "\(name) pays \(money(charge.amountCents))", busy: false) { settle(with: chosen) }
            }
            Button("Cancel") { done(false) }
                .frame(minHeight: 44)
        case .settling:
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
        let arrived = close.filter { !nearby.contains($0) }
        nearby.append(contentsOf: arrived)
        let unknown = arrived.filter { owners[$0] == nil }
        guard !unknown.isEmpty else { return }
        for bracelet in unknown {
            owners[bracelet] = .lookingUp
        }
        Task {
            do {
                for owner in try await store.owners(braceletIDs: unknown) {
                    owners[owner.bracelet] = owner.hasDisplayName ? .paired(owner.displayName) : .unpaired
                }
            } catch {
                for bracelet in unknown {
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
