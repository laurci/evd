import Evd
import Observation

/// The festival's schedule, shared by the home screen and the full schedule.
@MainActor
@Observable
final class LineupStore {
    enum Load {
        case loading
        case loaded(Lineup)
        case failed(String)
    }

    private(set) var load = Load.loading
    private let session: SessionStore

    init(session: SessionStore) {
        self.session = session
    }

    var lineup: Lineup? {
        if case .loaded(let lineup) = load { lineup } else { nil }
    }

    func reload() async {
        do {
            load = .loaded(Lineup(try await session.schedule()))
        } catch {
            if lineup == nil { load = .failed(error.localizedDescription) }
        }
    }

    /// 30 minutes before when `minutes` is nil.
    func remind(of id: UInt32, minutes: UInt32?) async throws {
        replace(try await session.markInterested(in: id, remindMinutesBefore: minutes))
    }

    func forget(_ id: UInt32) async throws {
        replace(try await session.unmarkInterested(in: id))
    }

    private func replace(_ performance: Evd_V1_ScheduledPerformance) {
        guard var lineup else { return }
        lineup.replace(performance)
        load = .loaded(lineup)
    }
}
