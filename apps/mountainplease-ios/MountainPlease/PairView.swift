import Evd
import SwiftUI

struct PairView: View {
    @Environment(SessionStore.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var link = BraceletLink()
    @State private var pairing: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Hold your bracelet against the back of your phone.")
                .foregroundStyle(Theme.muted)
            if link.close.isEmpty {
                HStack(spacing: 12) {
                    ProgressView().tint(Theme.muted)
                    Text("Looking for your bracelet…").foregroundStyle(Theme.muted)
                }
            }
            ForEach(link.close) { bracelet in
                Button {
                    Task { await pair(bracelet.id) }
                } label: {
                    HStack {
                        Label(bracelet.id, systemImage: "applewatch.radiowaves.left.and.right")
                            .monospaced()
                        Spacer()
                        if pairing == bracelet.id {
                            ProgressView().tint(Theme.ink)
                        }
                    }
                }
                .buttonStyle(PrimaryButtonStyle())
                .disabled(pairing != nil)
            }
            if let error {
                ErrorLabel(message: error)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(24)
        .screenBackground()
        .navigationTitle("Pair your bracelet")
        .onAppear { link.startScan() }
        .onDisappear { link.stopScan() }
    }

    private func pair(_ id: String) async {
        pairing = id
        error = nil
        do {
            try await session.pair(braceletID: id)
            dismiss()
        } catch {
            self.error = error.localizedDescription
        }
        pairing = nil
    }
}
