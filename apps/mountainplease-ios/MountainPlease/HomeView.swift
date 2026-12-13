import Evd
import SwiftUI

private struct OpenedStory: Identifiable {
    let id: StoryReel.ID
    let reels: [StoryReel]
}

struct HomeView: View {
    let attendee: Evd_V1_Attendee
    let onFullSchedule: @MainActor () -> Void
    let onProfile: @MainActor () -> Void

    @Environment(SessionStore.self) private var session
    @Environment(LineupStore.self) private var store
    @Environment(StoryStore.self) private var stories
    @Environment(\.scenePhase) private var scenePhase
    @AppStorage(BraceletKey.id) private var braceletID: String?
    @State private var window = DayWindow(opened: .now)
    @State private var wasAway = false
    @State private var showsFavourites = false
    @State private var picked: Evd_V1_ScheduledPerformance?
    @State private var balance: String?
    @State private var opened: OpenedStory?

    var body: some View {
        NavigationStack {
            TimelineView(.everyMinute) { context in
                VStack(alignment: .leading, spacing: 16) {
                    storyRow(now: context.date)
                    if braceletID == nil {
                        NavigationLink {
                            PairView()
                        } label: {
                            Label("Pair your festival bracelet", systemImage: "applewatch.radiowaves.left.and.right")
                                .font(.subheadline)
                        }
                        .padding(.horizontal, 24)
                    }
                    day(now: context.date)
                }
                .padding(.top, 8)
                .sheet(item: $picked) { performance in
                    PerformanceRow(performance: store.lineup?.performance(performance.id) ?? performance, now: context.date)
                        .padding(24)
                        .screenBackground()
                        .presentationDetents([.height(160)])
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .screenBackground()
            .navigationTitle("Home")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar(removing: .title)
            .toolbar {
                if #available(iOS 26, *) {
                    profile.sharedBackgroundVisibility(.hidden)
                } else {
                    profile
                }
                ToolbarItem(placement: .topBarTrailing) {
                    NavigationLink {
                        WalletView()
                    } label: {
                        // A Label loses its text in the toolbar.
                        HStack(spacing: 4) {
                            Image(systemName: "wallet.bifold.fill").font(.caption2)
                            Text(balance ?? "–").font(.subheadline.bold()).monospacedDigit()
                        }
                        .fixedSize()
                    }
                    .accessibilityLabel("Balance, \(balance ?? "loading")")
                }
            }
            .fullScreenCover(item: $opened) { opened in
                StoryViewer(
                    reels: opened.reels,
                    opened: opened.id,
                    seen: stories.seen,
                    brand: StoryBrand(attendee.festival),
                    onSeen: stories.markSeen
                )
            }
            .task { await refresh() }
            .onChange(of: scenePhase) {
                switch scenePhase {
                case .background:
                    wasAway = true
                case .active where wasAway:
                    wasAway = false
                    window = DayWindow(opened: .now)
                    Task { await refresh() }
                default:
                    break
                }
            }
        }
    }

    private var profile: some ToolbarContent {
        ToolbarItem(placement: .topBarLeading) {
            Button(action: onProfile) {
                Avatar(name: attendee.profile.displayName, picture: attendee.picture, size: 36)
            }
            .accessibilityLabel("Your profile")
        }
    }

    @ViewBuilder
    private func storyRow(now: Date) -> some View {
        let showsSoon = store.lineup?.awaitsStories(at: now) ?? false
        StoriesRow(reels: stories.reels, seen: stories.seen, showsSoon: showsSoon) { id in
            opened = OpenedStory(id: id, reels: stories.reels)
        }
        if stories.canAskForPhotos, showsSoon || !stories.reels.isEmpty {
            PhotoAccessCard(action: stories.askForPhotos)
        }
        if let wrapped = stories.wrapped {
            WrappedCard(reel: wrapped) { opened = OpenedStory(id: wrapped.id, reels: [wrapped]) }
        }
    }

    @ViewBuilder
    private func day(now: Date) -> some View {
        switch store.load {
        case .loading:
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        case .failed(let message):
            LineupFailed(message: message)
        case .loaded(let lineup):
            let opening = lineup.opening.flatMap { $0 > now ? $0 : nil }
            let window = opening.map { DayWindow(opening: $0, of: lineup) } ?? self.window
            HStack {
                Text(opening?.formatted(.dateTime.weekday(.abbreviated).day().month(.wide)) ?? "Today")
                    .font(.title3.bold())
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .foregroundStyle(Theme.text)
                Spacer()
                Toggle(isOn: $showsFavourites) {
                    Label("Favourites", systemImage: showsFavourites ? "heart.fill" : "heart")
                        .font(.subheadline)
                }
                .toggleStyle(.button)
                .fixedSize()
            }
            .padding(.horizontal, 24)
            .onChange(of: opening) { self.window = DayWindow(opened: .now) }
            let shown = showsFavourites ? lineup.performances.filter(\.isFavourite) : lineup.performances
            if opening == nil && CalendarSlot.arrange(shown, in: window).isEmpty {
                nothing
            } else {
                DayCalendar(
                    performances: shown,
                    opening: opening,
                    window: window,
                    now: now,
                    onPick: { picked = $0 },
                    onFullSchedule: onFullSchedule
                )
                .id(window)
            }
        }
    }

    private var nothing: some View {
        ContentUnavailableView {
            Label(
                showsFavourites ? "No favourites in the next 12 hours" : "No shows in the next 12 hours",
                systemImage: showsFavourites ? "heart" : "calendar"
            )
        } description: {
            Text(
                showsFavourites
                    ? "Tap the heart next to an artist to see them here."
                    : "This shows the 12 hours before and after now."
            )
        } actions: {
            Button("See the full schedule", action: onFullSchedule)
        }
        .frame(maxHeight: .infinity)
    }

    private func refresh() async {
        async let storiesLoaded: Void = stories.reload()
        await store.reload()
        if let wallet = try? await session.wallet() {
            balance = wallet.amount(wallet.balanceCents)
        }
        await storiesLoaded
    }
}
