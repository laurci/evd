import Evd
import StripePaymentSheet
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
    /// The code from a link to a group, kept until whoever opened it is signed in.
    @State private var invite: String?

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
                ProfileFlow(
                    profile: .named(session.suggestedName),
                    picture: attendee.picture,
                    cancelTitle: "Sign out",
                    onCancel: session.signOut
                )
            case .signedIn(let attendee):
                FestivalTabs(attendee: attendee, invite: $invite, session: session)
            }
        }
        .splash { await session.restore() }
        .onOpenURL { url in
            if !StripeAPI.handleURLCallback(with: url) {
                invite = InviteLink.code(in: url) ?? invite
            }
        }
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
        case home, schedule, groups, settings
    }

    let attendee: Evd_V1_Attendee
    @Binding var invite: String?

    @Environment(\.scenePhase) private var scenePhase
    @AppStorage(BraceletKey.id) private var braceletID: String?
    @State private var page = Page.home
    @State private var lineup: LineupStore
    @State private var groups: GroupStore
    @State private var stories: StoryStore
    @State private var bracelet: BraceletProfileSync
    @State private var problem: String?
    private let session: SessionStore

    init(attendee: Evd_V1_Attendee, invite: Binding<String?>, session: SessionStore) {
        self.attendee = attendee
        self.session = session
        _invite = invite
        _lineup = State(initialValue: LineupStore(session: session))
        _groups = State(initialValue: GroupStore(session: session))
        _stories = State(initialValue: StoryStore(session: session))
        _bracelet = State(initialValue: BraceletProfileSync(session: session))
    }

    var body: some View {
        TabView(selection: $page) {
            Tab("Home", systemImage: "house.fill", value: Page.home) {
                HomeView(attendee: attendee, onFullSchedule: { page = .schedule }, onProfile: { page = .settings })
            }
            Tab("Schedule", systemImage: "calendar", value: Page.schedule) { ScheduleView() }
            Tab("Groups", systemImage: "person.3.fill", value: Page.groups) { GroupsView() }
            Tab("Settings", systemImage: "gearshape.fill", value: Page.settings) { SettingsView(attendee: attendee) }
        }
        .environment(lineup)
        .environment(groups)
        .environment(stories)
        .onChange(of: wearer(attendee)) {
            syncBracelet()
        }
        .onChange(of: braceletID, initial: true) { refreshAndSyncBracelet() }
        .onChange(of: scenePhase) {
            if scenePhase == .active { refreshAndSyncBracelet() }
        }
        .task(id: scenePhase == .background) {
            if scenePhase != .background { await session.follow() }
        }
        .alert("Join your friends' group?", isPresented: $invite.isSet(), presenting: invite) { code in
            Button("Join") { join(code) }
            Button("Not now", role: .cancel) {}
        } message: { _ in
            Text("Everyone in it sees your name, your picture and where you were last.")
        }
        .alert("You couldn't join the group", isPresented: $problem.isSet(), presenting: problem) { _ in
            Button("OK") {}
        } message: { problem in
            Text(problem)
        }
    }

    private func syncBracelet() {
        guard let braceletID else { return }
        bracelet.sync(wearer(attendee), to: braceletID)
    }

    /// The bracelet shows the crew and pictures as they are now, not as this phone last saw them.
    private func refreshAndSyncBracelet() {
        Task {
            async let attendee: Void = session.refresh()
            async let crew: Void = groups.reload()
            async let wallet = try? session.wallet()
            async let shows: Void = lineup.reload()
            _ = await (attendee, crew, wallet, shows)
            guard let braceletID, case .signedIn(let fresh) = session.phase else { return }
            bracelet.sync(wearer(fresh), to: braceletID)
        }
    }

    private func wearer(_ attendee: Evd_V1_Attendee) -> BraceletWearer {
        BraceletWearer(attendee: attendee, groups: groups.groups, balance: session.balance, lineup: lineup.lineup)
    }

    private func join(_ code: String) {
        Task {
            do {
                try await groups.join(code: code)
                page = .groups
            } catch {
                problem = error.localizedDescription
            }
        }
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
