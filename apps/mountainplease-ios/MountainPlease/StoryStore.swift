import Evd
import Foundation
import Observation

/// The attendee's stories: what organizers photographed where they were, mixed with what they photographed there.
@MainActor
@Observable
final class StoryStore {
    /// The oldest first.
    private(set) var reels: [StoryReel] = []
    /// Once the festival is over.
    private(set) var wrapped: StoryReel?
    private(set) var seen: Set<String>
    private(set) var canAskForPhotos = CameraRoll.canAskForAccess
    private static let seenKey = "seenStories"
    private let session: SessionStore
    private var stops: [Evd_V1_Story] = []

    init(session: SessionStore) {
        self.session = session
        seen = Set(UserDefaults.standard.stringArray(forKey: Self.seenKey) ?? [])
    }

    /// A failure keeps what we had.
    func reload() async {
        if let stops = try? await session.stories() { self.stops = stops }
        if let finished = try? await session.wrapped() { wrapped = StoryReel(finished) }
        await arrange()
    }

    func askForPhotos() async {
        await CameraRoll.askForAccess()
        await arrange()
    }

    func markSeen(_ id: StoryReel.ID) {
        guard seen.insert(id).inserted else { return }
        UserDefaults.standard.set(Array(seen), forKey: Self.seenKey)
    }

    private func arrange() async {
        canAskForPhotos = CameraRoll.canAskForAccess
        reels = await Self.reels(of: stops)
    }

    /// Away from the main thread, because it searches the whole camera roll.
    private nonisolated static func reels(of stops: [Evd_V1_Story]) async -> [StoryReel] {
        stops.compactMap(StoryReel.init)
    }
}
