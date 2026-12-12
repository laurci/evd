import Evd
import SwiftUI

@main
struct MountainPleaseApp: App {
    @State private var session = SessionStore()

    var body: some Scene {
        WindowGroup {
            RootView()
                .environment(session)
                .preferredColorScheme(.dark)
                .tint(Theme.primary)
        }
    }
}

struct RootView: View {
    @Environment(SessionStore.self) private var session

    var body: some View {
        Group {
            switch session.phase {
            case .restoring:
                ProgressView().screenBackground()
            case .unreachable(let message):
                UnreachableView(message: message)
            case .signedOut:
                AuthView()
            case .signedIn(let attendee) where !attendee.hasProfile:
                ProfileFlow(profile: .named(session.suggestedName), cancelTitle: "Sign out", onCancel: session.signOut)
            case .signedIn(let attendee):
                FestivalTabs(attendee: attendee)
            }
        }
        .task { await session.restore() }
    }
}

private extension Evd_V1_Profile {
    static func named(_ name: String) -> Self {
        var profile = Self()
        profile.displayName = name
        return profile
    }
}

struct FestivalTabs: View {
    let attendee: Evd_V1_Attendee

    var body: some View {
        TabView {
            Tab("Pair", systemImage: "applewatch.radiowaves.left.and.right") { PairView() }
            Tab("Crew", systemImage: "person.3.fill") { CrewView() }
            Tab("Merchant", systemImage: "creditcard.fill") { MerchantView() }
            Tab("Settings", systemImage: "gearshape.fill") { SettingsView(attendee: attendee) }
        }
    }
}

struct UnreachableView: View {
    let message: String

    @Environment(SessionStore.self) private var session
    @State private var showsServer = false

    var body: some View {
        VStack(spacing: 16) {
            ContentUnavailableView("No connection", systemImage: "wifi.slash", description: Text(message))
            SubmitButton(title: "Try again", busy: false) {
                Task { await session.restore() }
            }
            Button("Server settings") { showsServer = true }
                .frame(minHeight: 44)
        }
        .padding(24)
        .screenBackground()
        .sheet(isPresented: $showsServer) { ServerSheet() }
    }
}
