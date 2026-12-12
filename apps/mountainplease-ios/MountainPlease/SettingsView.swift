import SwiftUI

enum SettingsKey {
    static let apiHost = "apiHost"
    static let apiPort = "apiPort"
    static let apiKey = "apiKey"
}

struct SettingsView: View {
    @AppStorage(SettingsKey.apiHost) private var apiHost = "localhost"
    @AppStorage(SettingsKey.apiPort) private var apiPort = 8080
    @AppStorage(SettingsKey.apiKey) private var apiKey = ""

    var body: some View {
        NavigationStack {
            Form {
                Section("evd API") {
                    TextField("Host", text: $apiHost)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                    TextField("Port", value: $apiPort, format: .number.grouping(.never))
                        .keyboardType(.numberPad)
                    SecureField("API key", text: $apiKey)
                }
                Section {
                    LabeledContent("Festival", value: "Mountain Please")
                    LabeledContent("Version", value: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String ?? "-")
                }
            }
            .navigationTitle("Settings")
        }
    }
}
