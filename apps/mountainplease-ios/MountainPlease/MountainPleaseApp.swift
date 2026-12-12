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
                FestivalTabs(attendee: attendee, session: session)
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
    private enum Page {
        case home, schedule, crew, settings
    }

    let attendee: Evd_V1_Attendee

    @State private var page = Page.home
    @State private var lineup: LineupStore

    init(attendee: Evd_V1_Attendee, session: SessionStore) {
        self.attendee = attendee
        _lineup = State(initialValue: LineupStore(session: session))
    }

    var body: some View {
        TabView(selection: $page) {
            Tab("Home", systemImage: "house.fill", value: Page.home) {
                HomeView(attendee: attendee, onFullSchedule: { page = .schedule })
            }
            Tab("Schedule", systemImage: "calendar", value: Page.schedule) { ScheduleView() }
            Tab("Crew", systemImage: "person.3.fill", value: Page.crew) { CrewView() }
            Tab("Settings", systemImage: "gearshape.fill", value: Page.settings) { SettingsView(attendee: attendee) }
        }
        .environment(lineup)
    }
}

struct UnreachableView: View {
    let message: String

    @Environment(SessionStore.self) private var session

    var body: some View {
        VStack(spacing: 16) {
            ContentUnavailableView("No connection", systemImage: "wifi.slash", description: Text(message))
            SubmitButton(title: "Try again", busy: false) {
                Task { await session.restore() }
            }
        }
        .padding(24)
        .screenBackground()
    }
}
