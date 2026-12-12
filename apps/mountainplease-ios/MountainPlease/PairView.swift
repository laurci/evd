import Evd
import SwiftUI
import VisionKit

struct PairView: View {
    @Environment(SessionStore.self) private var session
    @Environment(\.dismiss) private var dismiss
    @State private var pairing: String?
    @State private var error: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Point the camera at the QR code on your bracelet's screen.")
                .foregroundStyle(Theme.muted)
            if DataScannerViewController.isSupported {
                QRScanner { payload in found(payload) }
                    .aspectRatio(1, contentMode: .fit)
                    .clipShape(.rect(cornerRadius: 14))
            } else {
                ErrorLabel(message: "This phone can't scan QR codes.")
            }
            if let pairing {
                HStack(spacing: 12) {
                    ProgressView().tint(Theme.muted)
                    Text("Pairing \(pairing)…").foregroundStyle(Theme.muted)
                }
            }
            if let error {
                ErrorLabel(message: error)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .padding(24)
        .screenBackground()
        .navigationTitle("Pair your bracelet")
    }

    private func found(_ payload: String) {
        guard pairing == nil else { return }
        guard let id = BraceletCode.braceletID(in: payload) else {
            error = "That isn't a bracelet's code."
            return
        }
        Task { await pair(id) }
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

private struct QRScanner: UIViewControllerRepresentable {
    let found: @MainActor (String) -> Void

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(
            recognizedDataTypes: [.barcode(symbologies: [.qr])],
            qualityLevel: .balanced,
            isHighlightingEnabled: true
        )
        scanner.delegate = context.coordinator
        return scanner
    }

    func updateUIViewController(_ scanner: DataScannerViewController, context _: Context) {
        if !scanner.isScanning {
            try? scanner.startScanning()
        }
    }

    static func dismantleUIViewController(_ scanner: DataScannerViewController, coordinator _: Coordinator) {
        scanner.stopScanning()
    }

    func makeCoordinator() -> Coordinator {
        Coordinator(found: found)
    }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        let found: @MainActor (String) -> Void

        init(found: @escaping @MainActor (String) -> Void) {
            self.found = found
        }

        func dataScanner(_: DataScannerViewController, didAdd added: [RecognizedItem], allItems _: [RecognizedItem]) {
            for case .barcode(let barcode) in added {
                if let payload = barcode.payloadStringValue {
                    found(payload)
                }
            }
        }
    }
}
