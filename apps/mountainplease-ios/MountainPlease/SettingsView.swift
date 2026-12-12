import Evd
import SwiftUI

struct SettingsView: View {
    let attendee: Evd_V1_Attendee

    @Environment(SessionStore.self) private var session
    @AppStorage(ServerKey.apiKey) private var apiKey = ""
    @AppStorage(BraceletKey.id) private var braceletID: String?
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
                Section("Bracelet") {
                    if braceletID != nil {
                        Label("Paired", systemImage: "checkmark.circle.fill")
                            .foregroundStyle(Theme.highlight)
                    }
                    NavigationLink(braceletID == nil ? "Pair your bracelet" : "Pair another bracelet") { PairView() }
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
