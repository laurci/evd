import Evd
import Foundation
import Observation

/// The attendee's groups, and the one they're looking at.
@MainActor
@Observable
final class GroupStore {
    enum Load {
        case loading
        case loaded([Evd_V1_AttendeeGroup])
        case failed(String)
    }

    private static let file = "groups"
    private static let selectedKey = "groupID"

    private(set) var load = Load.loading
    var selectedID: UInt32? {
        didSet { UserDefaults.standard.set(selectedID.map { Int($0) }, forKey: Self.selectedKey) }
    }
    private let session: SessionStore

    init(session: SessionStore) {
        self.session = session
        selectedID = (UserDefaults.standard.object(forKey: Self.selectedKey) as? Int).flatMap { UInt32(exactly: $0) }
        if let saved = FriendsCache.load(Self.file),
           let list = try? Evd_V1_ListAttendeeGroupsResponse(serializedBytes: saved) {
            load = .loaded(list.groups)
        }
    }

    var groups: [Evd_V1_AttendeeGroup] {
        if case .loaded(let groups) = load { groups } else { [] }
    }

    var selected: Evd_V1_AttendeeGroup? {
        groups.first { $0.id == selectedID } ?? groups.first
    }

    func reload() async {
        do {
            show(try await session.signedIn { try await $0.groups() })
        } catch {
            if case .loaded = load { return }
            if !Task.isCancelled { load = .failed(error.localizedDescription) }
        }
    }

    func create(name: String, photo: Data?) async throws {
        open(try await session.signedIn { try await $0.createGroup(name: name, photo: photo) })
    }

    func join(code: String) async throws {
        open(try await session.signedIn { try await $0.joinGroup(code: code) })
    }

    /// Returns the name of whoever was added, or nil when they were in it already.
    func add(code: String, to group: Evd_V1_AttendeeGroup) async throws -> String? {
        let changed = try await session.signedIn { try await $0.add(code: code, toGroup: group.id) }
        let before = Set((groups.first { $0.id == group.id } ?? group).members.map(\.attendeeID))
        replace(changed)
        return changed.members.first { !before.contains($0.attendeeID) }?.displayName
    }

    func setRole(_ role: Evd_V1_GroupRole, of member: Evd_V1_GroupMember, in group: Evd_V1_AttendeeGroup) async throws {
        replace(try await session.signedIn { try await $0.setRole(role, of: member.attendeeID, inGroup: group.id) })
    }

    func remove(_ member: Evd_V1_GroupMember, from group: Evd_V1_AttendeeGroup) async throws {
        replace(try await session.signedIn { try await $0.remove(member.attendeeID, fromGroup: group.id) })
    }

    func leave(_ group: Evd_V1_AttendeeGroup) async throws {
        try await session.signedIn { try await $0.leaveGroup(group.id) }
        show(groups.filter { $0.id != group.id })
    }

    private func open(_ group: Evd_V1_AttendeeGroup) {
        replace(group)
        selectedID = group.id
    }

    private func replace(_ group: Evd_V1_AttendeeGroup) {
        if let index = groups.firstIndex(where: { $0.id == group.id }) {
            var changed = groups
            changed[index] = group
            show(changed)
        } else {
            show(groups + [group])
        }
    }

    private func show(_ groups: [Evd_V1_AttendeeGroup]) {
        load = .loaded(groups)
        var list = Evd_V1_ListAttendeeGroupsResponse()
        list.groups = groups
        if let data = try? list.serializedData() {
            FriendsCache.save(data, as: Self.file)
        }
    }
}

extension Evd_V1_AttendeeGroup {
    var picture: String? { hasPhotoID ? photoID : nil }
    var isRunByYou: Bool { members.contains { $0.isYou && $0.role == .admin } }
}

extension Evd_V1_GroupMember {
    var picture: String? { hasPhotoID ? photoID : nil }
}

extension Evd_V1_Attendee {
    var picture: String? { hasPhotoID ? photoID : nil }
}
