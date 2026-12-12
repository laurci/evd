import Evd
import Foundation
import Observation
import Security

enum ServerKey {
    static let host = "apiHost"
    static let port = "apiPort"
    static let secure = "apiSecure"
    static let apiKey = "apiKey"
}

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
    private var token = SessionToken.load()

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

    func signIn(appleIdentityToken: String, name: String?) async throws {
        let session = try await client().signIn(appleIdentityToken: appleIdentityToken)
        token = session.token
        SessionToken.save(session.token)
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

    func pair(braceletID: String) async throws {
        do {
            _ = try await client().pair(braceletID: braceletID)
            UserDefaults.standard.set(braceletID, forKey: BraceletKey.id)
        } catch EvdError.unauthenticated {
            forget()
        }
    }

    func signOut() {
        let client = try? client()
        forget()
        Task { try? await client?.signOut() }
    }

    private func forget() {
        token = nil
        SessionToken.save(nil)
        UserDefaults.standard.removeObject(forKey: BraceletKey.id)
        phase = .signedOut
    }

    private func client() throws -> EvdClient {
        let defaults = UserDefaults.standard
        return try EvdClient(
            host: defaults.string(forKey: ServerKey.host) ?? "localhost",
            port: defaults.object(forKey: ServerKey.port) as? Int ?? 8080,
            secure: defaults.bool(forKey: ServerKey.secure),
            token: token
        )
    }
}

private enum SessionToken {
    private static var item: [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: "mountainplease.session"]
    }

    static func load() -> String? {
        var result: CFTypeRef?
        let query = item.merging([kSecReturnData: true]) { $1 }
        guard SecItemCopyMatching(query as CFDictionary, &result) == errSecSuccess, let data = result as? Data else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    static func save(_ token: String?) {
        SecItemDelete(item as CFDictionary)
        guard let token else { return }
        let entry = item.merging([
            kSecValueData: Data(token.utf8),
            kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]) { $1 }
        SecItemAdd(entry as CFDictionary, nil)
    }
}
