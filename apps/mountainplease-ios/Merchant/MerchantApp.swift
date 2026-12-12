import Evd
import SwiftUI

@main
struct MerchantApp: App {
    @State private var store = TerminalStore()

    var body: some Scene {
        WindowGroup {
            MerchantRoot()
                .environment(store)
                .preferredColorScheme(.dark)
                .tint(Theme.primary)
        }
    }
}

struct MerchantRoot: View {
    @Environment(TerminalStore.self) private var store
    @State private var showsServer = false

    var body: some View {
        Group {
            switch store.phase {
            case .restoring:
                ProgressView().screenBackground()
            case .unreachable(let message):
                VStack(spacing: 16) {
                    ContentUnavailableView("No connection", systemImage: "wifi.slash", description: Text(message))
                    SubmitButton(title: "Try again", busy: false) {
                        Task { await store.restore() }
                    }
                    Button("Server settings") { showsServer = true }
                        .frame(minHeight: 44)
                }
                .padding(24)
                .screenBackground()
                .sheet(isPresented: $showsServer) { ServerSheet() }
            case .unlinked:
                LinkView()
            case .linked(let merchant):
                TabView {
                    Tab("Sell", systemImage: "cart.fill") { SellView(merchant: merchant) }
                    Tab("History", systemImage: "clock.arrow.circlepath") { HistoryView() }
                    Tab("Menu", systemImage: "list.bullet.rectangle") { MenuView(merchant: merchant) }
                    Tab("Settings", systemImage: "gearshape.fill") { TerminalSettingsView(merchant: merchant) }
                }
            }
        }
        .task { await store.restore() }
    }
}

struct LinkView: View {
    @Environment(TerminalStore.self) private var store
    @FocusState private var focused: Bool
    @State private var code = ""
    @State private var busy = false
    @State private var error: String?
    @State private var showsServer = false
    @State private var showsSignal = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Merchant terminal")
                .font(.largeTitle.bold())
                .foregroundStyle(Theme.text)
            Text("Enter the link code shown next to your stand on the Payments page of the festival dashboard.")
                .foregroundStyle(Theme.muted)
            TextField("Link code", text: $code)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .font(.title2.monospaced())
                .focused($focused)
                .fieldStyle(focused: focused)
                .onSubmit { Task { await link() } }
            if let error {
                ErrorLabel(message: error)
            }
            SubmitButton(title: "Link this device", busy: busy) {
                Task { await link() }
            }
            .disabled(code.trimmingCharacters(in: .whitespaces).isEmpty || busy)
            Button("Server settings") { showsServer = true }
                .frame(minHeight: 44)
            Button("Bracelet signal") { showsSignal = true }
                .frame(minHeight: 44)
            Spacer()
        }
        .padding(24)
        .screenBackground()
        .sheet(isPresented: $showsServer) { ServerSheet() }
        .sheet(isPresented: $showsSignal) { NavigationStack { SignalView() } }
    }

    private func link() async {
        busy = true
        error = nil
        do {
            try await store.link(code: code)
        } catch {
            self.error = error.localizedDescription
        }
        busy = false
    }
}

struct TerminalSettingsView: View {
    let merchant: Evd_V1_Merchant

    @Environment(TerminalStore.self) private var store

    var body: some View {
        NavigationStack {
            Form {
                Section("Server") {
                    ServerFields()
                }
                .listRowBackground(Theme.card)
                Section {
                    NavigationLink("Bracelet signal") { SignalView() }
                }
                .listRowBackground(Theme.card)
                Section {
                    Button("Unlink this device", role: .destructive) { store.unlink() }
                } footer: {
                    Text("Linked to \(merchant.name). Unlinking needs the link code to sell again.")
                }
                .listRowBackground(Theme.card)
            }
            .scrollContentBackground(.hidden)
            .background(Theme.background)
            .navigationTitle("Settings")
        }
    }
}
