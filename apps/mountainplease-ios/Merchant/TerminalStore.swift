import Evd
import Foundation
import Observation

@MainActor
@Observable
final class TerminalStore {
    enum Phase {
        case restoring
        case unreachable(String)
        case unlinked
        case linked(Evd_V1_Merchant)
    }

    private(set) var phase = Phase.restoring
    private static let keychain = KeychainItem(service: "mountainplease.terminal")
    private var token = TerminalStore.keychain.load()

    func restore() async {
        guard token != nil else {
            phase = .unlinked
            return
        }
        phase = .restoring
        do {
            phase = .linked(try await client().terminalMerchant())
        } catch EvdError.unauthenticated {
            unlink()
        } catch {
            phase = .unreachable(error.localizedDescription)
        }
    }

    func link(code: String) async throws {
        let session = try await client().linkTerminal(code: code)
        token = session.token
        Self.keychain.save(session.token)
        phase = .linked(session.merchant)
    }

    func save(_ merchant: Evd_V1_Merchant) async throws {
        do {
            phase = .linked(try await client().save(merchant))
        } catch {
            unlinkIfRevoked(error)
            throw error
        }
    }

    func charge(_ basket: Evd_V1_Basket) async throws -> Evd_V1_Charge {
        do {
            return try await client().charge(basket)
        } catch {
            unlinkIfRevoked(error)
            throw error
        }
    }

    func history() async throws -> Evd_V1_TerminalHistoryResponse {
        do {
            return try await client().history()
        } catch {
            unlinkIfRevoked(error)
            throw error
        }
    }

    func owners(braceletIDs: [String]) async throws -> [Evd_V1_BraceletOwner] {
        do {
            return try await client().owners(braceletIDs: braceletIDs)
        } catch {
            unlinkIfRevoked(error)
            throw error
        }
    }

    func announce(_ text: String) async throws -> UInt32 {
        do {
            return try await client().announce(text)
        } catch {
            unlinkIfRevoked(error)
            throw error
        }
    }

    func settle(chargeID: UInt32, braceletID: String) async throws -> Evd_V1_Charge {
        do {
            return try await client().settle(chargeID: chargeID, braceletID: braceletID)
        } catch {
            unlinkIfRevoked(error)
            throw error
        }
    }

    func unlink() {
        token = nil
        Self.keychain.save(nil)
        phase = .unlinked
    }

    private func unlinkIfRevoked(_ error: Error) {
        if case EvdError.unauthenticated = error {
            unlink()
        }
    }

    private func client() throws -> EvdClient {
        try EvdClient.configured(token: token)
    }
}
