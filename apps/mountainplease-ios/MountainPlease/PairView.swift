import Evd
import SwiftUI

struct PairView: View {
    @Environment(SessionStore.self) private var session
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        QRCodeReader(prompt: "Point the camera at the QR code on your bracelet's screen.") { payload in
            guard let id = BraceletCode.braceletID(in: payload) else {
                throw WrongCode(errorDescription: "That isn't a bracelet's code.")
            }
            try await session.pair(braceletID: id)
            dismiss()
            return "Paired"
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(24)
        .screenBackground()
        .navigationTitle("Pair your bracelet")
    }
}
