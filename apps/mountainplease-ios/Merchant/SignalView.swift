import Evd
import SwiftUI

/// Live signal strength of every bracelet in range, for tuning how close a bracelet must be to pay.
struct SignalView: View {
    @State private var link = BraceletLink()

    var body: some View {
        List {
            Section {
                if link.heard.isEmpty {
                    Text("Listening for bracelets…").foregroundStyle(Theme.muted)
                }
                ForEach(link.heard.values.sorted { $0.rssi > $1.rssi }) { bracelet in
                    HStack {
                        Text("Bracelet")
                        Spacer()
                        Text("\(bracelet.rssi) dBm")
                            .monospacedDigit()
                            .foregroundStyle(bracelet.rssi >= BraceletLink.closeRSSI ? Theme.highlight : Theme.muted)
                    }
                }
            } footer: {
                Text("Bracelets at \(BraceletLink.closeRSSI) dBm or stronger, shown in orange, are listed on the pay screen.")
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .background(Theme.background)
        .navigationTitle("Bracelet signal")
        .onAppear { link.startScan() }
        .onDisappear { link.stopScan() }
    }
}
