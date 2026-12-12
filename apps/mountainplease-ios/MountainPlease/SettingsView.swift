import Evd
import SwiftUI

struct SettingsView: View {
    let attendee: Evd_V1_Attendee

    @Environment(SessionStore.self) private var session
    @AppStorage(ServerKey.apiKey) private var apiKey = ""
    @State private var editsProfile = false

    var body: some View {
        NavigationStack {
            Form {
                Section("You") {
                    LabeledContent("Name", value: attendee.profile.displayName)
                    Button("Edit profile") { editsProfile = true }
                    Button("Sign out", role: .destructive, action: session.signOut)
                        .foregroundStyle(Theme.danger)
                }
                .listRowBackground(Theme.card)
                Section("evd API") {
                    ServerFields()
                    SecureField("API key", text: $apiKey)
                }
                .listRowBackground(Theme.card)
                Section {
                    LabeledContent("Festival", value: "Mountain Please")
                    LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "-")
                }
                .listRowBackground(Theme.card)
            }
            .scrollContentBackground(.hidden)
            .background(Theme.background)
            .navigationTitle("Settings")
            .sheet(isPresented: $editsProfile) {
                ProfileFlow(
                    profile: attendee.profile,
                    cancelTitle: "Cancel",
                    onCancel: { editsProfile = false },
                    onSaved: { editsProfile = false }
                )
            }
        }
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
                    Text("Without TLS your sign-in and profile are sent unencrypted. Only turn it off on a network you trust.")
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
