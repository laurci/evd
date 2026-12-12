import Evd
import Foundation
import Observation

enum BraceletKey {
    /// Set once this phone has paired a bracelet.
    static let id = "braceletID"
}

@MainActor
@Observable
final class SessionStore {
    enum Phase {
        case restoring
        case unreachable(String)
        case signedOut
        case signedIn(Evd_V1_Attendee)
    }

    private(set) var phase = Phase.restoring
    /// Apple only shares the name the first time someone signs in.
    private(set) var suggestedName = ""
    private static let keychain = KeychainItem(service: "mountainplease.session")
    private var token = SessionStore.keychain.load()

    func restore() async {
        guard token != nil else {
            phase = .signedOut
            return
        }
        phase = .restoring
        do {
            phase = .signedIn(try await client().me())
        } catch EvdError.unauthenticated {
            forget()
        } catch {
            phase = .unreachable(error.localizedDescription)
        }
    }

    /// Fetches the attendee again without leaving the signed-in screens; a failure keeps what we had.
    func refresh() async {
        guard case .signedIn = phase, let attendee = try? await signedIn({ try await $0.me() }) else { return }
        phase = .signedIn(attendee)
    }

    func signIn(appleIdentityToken: String, name: String?) async throws {
        let session = try await client().signIn(appleIdentityToken: appleIdentityToken)
        FriendsCache.clear()
        token = session.token
        Self.keychain.save(session.token)
        suggestedName = name ?? ""
        phase = .signedIn(session.attendee)
    }

    func save(_ profile: Evd_V1_Profile) async throws {
        do {
            phase = .signedIn(try await client().save(profile))
        } catch EvdError.unauthenticated {
            forget()
        }
    }

    /// Replaces the attendee's picture, or removes it when nil.
    func save(photo jpeg: Data?) async throws {
        phase = .signedIn(try await signedIn { try await $0.savePhoto(jpeg) })
    }

    func pair(braceletID: String) async throws {
        do {
            _ = try await client().pair(braceletID: braceletID)
            UserDefaults.standard.set(braceletID, forKey: BraceletKey.id)
        } catch EvdError.unauthenticated {
            forget()
        }
    }

    /// The JPEG behind a picture ID, from the phone when it was loaded before.
    func photo(_ id: String) async -> Data? {
        if let saved = FriendsCache.load(id) { return saved }
        guard let jpeg = try? await signedIn({ try await $0.photo(id: id) }) else { return nil }
        FriendsCache.save(jpeg, as: id)
        return jpeg
    }

    func schedule() async throws -> Evd_V1_AttendeeSchedule {
        try await signedIn { try await $0.schedule() }
    }

    func wallet() async throws -> Evd_V1_AttendeeWallet {
        try await signedIn { try await $0.wallet() }
    }

    func topUp(amountCents: UInt32) async throws -> Evd_V1_TopUpPayment {
        try await signedIn { try await $0.topUp(amountCents: amountCents) }
    }

    func markInterested(in performanceID: UInt32, remindMinutesBefore: UInt32?) async throws -> Evd_V1_ScheduledPerformance {
        try await signedIn {
            try await $0.markInterested(performanceID: performanceID, remindMinutesBefore: remindMinutesBefore)
        }
    }

    func unmarkInterested(in performanceID: UInt32) async throws -> Evd_V1_ScheduledPerformance {
        try await signedIn { try await $0.unmarkInterested(performanceID: performanceID) }
    }

    func signOut() {
        let client = try? client()
        forget()
        Task { try? await client?.signOut() }
    }

    /// Runs a request as the attendee, and signs out when the server doesn't know them anymore.
    func signedIn<Response: Sendable>(
        _ request: @MainActor (EvdClient) async throws -> Response
    ) async throws -> Response {
        do {
            return try await request(client())
        } catch let error as EvdError {
            if case .unauthenticated = error { forget() }
            throw error
        }
    }

    private func forget() {
        token = nil
        Self.keychain.save(nil)
        UserDefaults.standard.removeObject(forKey: BraceletKey.id)
        FriendsCache.clear()
        phase = .signedOut
    }

    private func client() throws -> EvdClient {
        try EvdClient.configured(token: token)
    }
}
