import SwiftUI

@main
struct MountainPleaseApp: App {
    var body: some Scene {
        WindowGroup {
            RootView()
                .preferredColorScheme(.dark)
                .tint(.pink)
        }
    }
}

struct RootView: View {
    var body: some View {
        TabView {
            Tab("Pair", systemImage: "applewatch.radiowaves.left.and.right") { PairView() }
            Tab("Crew", systemImage: "person.3.fill") { CrewView() }
            Tab("Merchant", systemImage: "creditcard.fill") { MerchantView() }
            Tab("Settings", systemImage: "gearshape.fill") { SettingsView() }
        }
    }
}
