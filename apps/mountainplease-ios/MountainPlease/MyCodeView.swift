import CoreImage.CIFilterBuiltins
import Evd
import SwiftUI

/// The QR code that gets its owner into a friend's group. Closes as soon as it did.
struct MyCodeView: View {
    @Environment(SessionStore.self) private var session
    @Environment(GroupStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var code: UIImage?
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            VStack(spacing: 24) {
                ZStack {
                    RoundedRectangle(cornerRadius: 14).fill(.white)
                    if let code {
                        Image(uiImage: code)
                            .interpolation(.none)
                            .resizable()
                            .scaledToFit()
                            .padding(16)
                            .accessibilityLabel("Your QR code")
                    } else {
                        ProgressView().tint(Theme.ink)
                    }
                }
                .aspectRatio(1, contentMode: .fit)
                .frame(maxWidth: 320)
                if let problem {
                    ErrorLabel(message: problem)
                }
                Text("A friend who is an admin can scan this in their Groups tab to add you.")
                    .foregroundStyle(Theme.text)
                Text("Everyone in the group sees your name, your picture and where you were last.")
                    .font(.subheadline)
                    .foregroundStyle(Theme.muted)
            }
            .multilineTextAlignment(.center)
            .padding(24)
            .frame(maxHeight: .infinity, alignment: .top)
            .screenBackground()
            .navigationTitle("My QR code")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Close") { dismiss() } }
            }
            .task { await keepFresh() }
            .task { await closeOnceAdded() }
        }
    }

    /// Codes work for 10 minutes.
    private func keepFresh() async {
        while !Task.isCancelled {
            do {
                let payload = AttendeeCode.payload(for: try await session.signedIn { try await $0.myCode() })
                code = Self.draw(payload)
                problem = nil
                try? await Task.sleep(for: .seconds(8 * 60))
            } catch {
                if code == nil { problem = error.localizedDescription }
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }

    private func closeOnceAdded() async {
        let before = Set(store.groups.map(\.id))
        while !Task.isCancelled {
            try? await Task.sleep(for: .seconds(3))
            await store.reload()
            if let added = store.groups.first(where: { !before.contains($0.id) }) {
                store.selectedID = added.id
                dismiss()
                return
            }
        }
    }

    private static func draw(_ payload: String) -> UIImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(payload.utf8)
        guard let drawn = filter.outputImage,
              let image = CIContext().createCGImage(drawn, from: drawn.extent)
        else { return nil }
        return UIImage(cgImage: image)
    }
}
