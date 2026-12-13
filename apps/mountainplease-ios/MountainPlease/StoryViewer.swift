import SwiftUI

/// Plays stories like Instagram: tap on either side to move, hold to pause, swipe sideways for another day, swipe down
/// to close.
struct StoryViewer: View {
    let reels: [StoryReel]
    let brand: StoryBrand
    let onSeen: @MainActor (StoryPage.ID) -> Void
    /// What was seen before this was opened.
    private let seen: Set<StoryPage.ID>

    private struct Spot: Equatable {
        var reel: Int
        var page: Int
    }

    private struct Playing: Equatable {
        let spot: Spot
        /// Unset while it loads, and while someone holds it.
        let length: TimeInterval?
    }

    private struct Shared: Identifiable {
        let url: URL
        var id: URL { url }
    }

    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var scenePhase
    @State private var spot: Spot
    @State private var clock = StoryClock()
    @State private var length: TimeInterval?
    @GestureState private var isHeld = false
    @State private var heldSince = Date.now
    @State private var isPreparing = false
    @State private var shared: Shared?
    @State private var problem: String?

    init(
        reels: [StoryReel],
        opened: StoryReel.ID,
        seen: Set<StoryPage.ID>,
        brand: StoryBrand,
        onSeen: @escaping @MainActor (StoryPage.ID) -> Void
    ) {
        self.reels = reels
        self.seen = seen
        self.brand = brand
        self.onSeen = onSeen
        let reel = reels.firstIndex { $0.id == opened } ?? 0
        _spot = State(initialValue: Spot(reel: reel, page: reels[reel].firstPage(unseen: seen)))
    }

    private var reel: StoryReel { reels[spot.reel] }
    private var page: StoryPage { reel.pages[spot.page] }

    private var isPaused: Bool {
        isHeld || isPreparing || shared != nil || problem != nil || scenePhase != .active
    }

    var body: some View {
        VStack(spacing: 12) {
            GeometryReader { space in
                let scale = min(space.size.width / StoryCanvas.size.width, space.size.height / StoryCanvas.size.height)
                StoryPageView(page: page, brand: brand, isPaused: isPaused) { length = $0 }
                    .id(page.id)
                    .clipShape(.rect(cornerRadius: 14))
                    .overlay { touchArea }
                    .overlay(alignment: .top) { header }
                    .scaleEffect(scale)
                    .frame(width: space.size.width, height: space.size.height)
            }
            shareButton
        }
        .padding(.bottom, 8)
        .background(Color.black.ignoresSafeArea())
        .statusBarHidden()
        .onChange(of: isHeld) { if isHeld { heldSince = .now } }
        .task(id: Playing(spot: spot, length: isPaused ? nil : length)) {
            guard !isPaused, let length, await clock.finish(in: length) else { return }
            forward()
        }
        .onChange(of: page.id, initial: true) { onSeen(page.id) }
        .sheet(item: $shared) { shared in
            ShareSheet(url: shared.url)
        }
        .alert("You can't share this one yet", isPresented: $problem.isSet(), presenting: problem) { _ in
            Button("OK") {}
        } message: { problem in
            Text(problem)
        }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 10) {
            StoryProgress(clock: clock, page: spot.page, pages: reel.pages.count)
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(page.title).font(.system(size: 14, weight: .bold)).lineLimit(1)
                    if !page.subtitle.isEmpty {
                        Text(page.subtitle).font(.system(size: 12)).opacity(0.8)
                    }
                }
                Spacer()
                Button {
                    dismiss()
                } label: {
                    Image(systemName: "xmark")
                        .font(.system(size: 17, weight: .semibold))
                        .frame(width: 44, height: 44, alignment: .topTrailing)
                        .contentShape(.rect)
                }
                .accessibilityLabel("Close")
            }
        }
        .foregroundStyle(.white)
        .shadow(color: .black.opacity(0.4), radius: 4)
        .padding(12)
    }

    private var touchArea: some View {
        Color.clear
            .contentShape(.rect)
            .gesture(
                DragGesture(minimumDistance: 0)
                    .updating($isHeld) { _, isHeld, _ in isHeld = true }
                    .onEnded(letGo)
            )
            .accessibilityElement()
            .accessibilityLabel("\(page.title), \(spot.page + 1) of \(reel.pages.count)")
            .accessibilityAdjustableAction { direction in
                switch direction {
                case .increment: forward()
                case .decrement: back()
                @unknown default: break
                }
            }
    }

    private func letGo(_ drag: DragGesture.Value) {
        let (x, y) = (drag.translation.width, drag.translation.height)
        if y > 90, y > abs(x) {
            dismiss()
        } else if abs(x) > 80 {
            move(toReel: max(spot.reel + (x < 0 ? 1 : -1), 0))
        } else if abs(x) < 10, abs(y) < 10, Date.now.timeIntervalSince(heldSince) < 0.3 {
            if drag.location.x < StoryCanvas.size.width / 3 { back() } else { forward() }
        }
    }

    private var shareButton: some View {
        Button(action: share) {
            if isPreparing {
                ProgressView().tint(Theme.muted)
            } else {
                Label(Instagram.isAvailable ? "Share on Instagram" : "Share", systemImage: "paperplane.fill")
            }
        }
        .buttonStyle(PrimaryButtonStyle())
        .disabled(isPreparing || length == nil)
        .padding(.horizontal, 16)
    }

    private func forward() {
        if spot.page + 1 < reel.pages.count {
            show(Spot(reel: spot.reel, page: spot.page + 1))
        } else {
            move(toReel: spot.reel + 1)
        }
    }

    private func back() {
        if spot.page > 0 {
            show(Spot(reel: spot.reel, page: spot.page - 1))
        } else {
            move(toReel: max(spot.reel - 1, 0))
        }
    }

    /// Closes after the last one.
    private func move(toReel reel: Int) {
        if reels.indices.contains(reel) {
            show(Spot(reel: reel, page: reels[reel].firstPage(unseen: seen)))
        } else if reel >= reels.count {
            dismiss()
        }
    }

    private func show(_ next: Spot) {
        clock.restart()
        guard next != spot else { return }
        length = nil
        spot = next
    }

    private func share() {
        isPreparing = true
        Task {
            defer { isPreparing = false }
            do {
                let file = try await StoryFile.make(of: page, brand: brand)
                if Instagram.isAvailable {
                    try await Instagram.open(with: file)
                } else {
                    shared = Shared(url: file.url)
                }
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}

/// How far the page is, from 0 to 1.
@MainActor
@Observable
private final class StoryClock {
    private(set) var progress = 0.0

    func restart() {
        progress = 0
    }

    /// Goes on from where it was. False when it is stopped before the end.
    func finish(in length: TimeInterval) async -> Bool {
        var last = ContinuousClock.now
        while progress < 1 {
            guard (try? await Task.sleep(for: .milliseconds(16))) != nil else { return false }
            let now = ContinuousClock.now
            progress = min(1, progress + (now - last) / Duration.seconds(length))
            last = now
        }
        return true
    }
}

private struct StoryProgress: View {
    let clock: StoryClock
    let page: Int
    let pages: Int

    var body: some View {
        HStack(spacing: min(4, StoryCanvas.size.width / CGFloat(pages) * 0.3)) {
            ForEach(0..<pages, id: \.self) { index in
                GeometryReader { space in
                    Capsule()
                        .fill(.white.opacity(0.35))
                        .overlay(alignment: .leading) {
                            Capsule()
                                .fill(.white)
                                .frame(width: space.size.width * (index < page ? 1 : index == page ? clock.progress : 0))
                        }
                }
            }
        }
        .frame(height: 3)
        .accessibilityHidden(true)
    }
}
