import Evd
import SwiftUI

enum ServerKey {
    static let host = "apiHost"
    static let port = "apiPort"
    static let secure = "apiSecure"
    static let apiKey = "apiKey"
}

extension EvdClient {
    /// A client for the server picked in the server settings.
    static func configured(token: String?) throws -> EvdClient {
        let defaults = UserDefaults.standard
        return try EvdClient(
            host: defaults.string(forKey: ServerKey.host) ?? "localhost",
            port: defaults.object(forKey: ServerKey.port) as? Int ?? 8080,
            secure: defaults.bool(forKey: ServerKey.secure),
            token: token
        )
    }
}

struct ServerFields: View {
    @AppStorage(ServerKey.host) private var host = "localhost"
    @AppStorage(ServerKey.port) private var port = 8080
    @AppStorage(ServerKey.secure) private var secure = false

    var body: some View {
        TextField("Host", text: $host)
            .textInputAutocapitalization(.never)
            .autocorrectionDisabled()
        TextField("Port", value: $port, format: .number.grouping(.never))
            .keyboardType(.numberPad)
        Toggle("Use TLS", isOn: $secure)
    }
}

/// The server fields on their own, for when there is no session to show Settings for.
struct ServerSheet: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    ServerFields()
                } footer: {
                    Text("Without TLS everything this app sends is unencrypted. Only turn it off on a network you trust.")
                }
                .listRowBackground(Theme.card)
            }
            .scrollContentBackground(.hidden)
            .background(Theme.background)
            .navigationTitle("Server")
            .toolbar {
                Button("Done") { dismiss() }
            }
        }
        .presentationDetents([.medium])
    }
}
