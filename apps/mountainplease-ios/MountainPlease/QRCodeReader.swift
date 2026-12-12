import SwiftUI
import VisionKit

struct WrongCode: LocalizedError {
    let errorDescription: String?
}

/// A camera that hands over the QR codes it sees, one at a time, and says how it went.
struct QRCodeReader: View {
    private enum Status {
        case waiting
        case busy
        case done(String)
        case failed(String)
    }

    let prompt: String
    /// Returns what to say once it worked, and throws to have another one scanned.
    let use: @MainActor (String) async throws -> String

    @State private var status = Status.waiting

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text(prompt).foregroundStyle(Theme.muted)
            if DataScannerViewController.isSupported {
                QRScanner(found: found)
                    .aspectRatio(1, contentMode: .fit)
                    .clipShape(.rect(cornerRadius: 14))
            } else {
                ErrorLabel(message: "This phone can't scan QR codes.")
            }
            switch status {
            case .waiting:
                EmptyView()
            case .busy:
                HStack(spacing: 12) {
                    ProgressView().tint(Theme.muted)
                    Text("One moment…").foregroundStyle(Theme.muted)
                }
            case .done(let message):
                Label(message, systemImage: "checkmark.circle.fill").foregroundStyle(Theme.highlight)
            case .failed(let message):
                ErrorLabel(message: message)
            }
        }
    }

    private func found(_ payload: String) {
        if case .busy = status { return }
        status = .busy
        Task {
            do {
                status = .done(try await use(payload))
            } catch {
                status = .failed(error.localizedDescription)
            }
        }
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
