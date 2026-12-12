import Evd
import Foundation

/// The API this build was configured with (`MP_API_*` in Config/Local.xcconfig).
enum Server {
    static var host: String { setting("EvdAPIHost") ?? "localhost" }
    static var port: Int { setting("EvdAPIPort").flatMap { Int($0) } ?? 8080 }
    static var isSecure: Bool { setting("EvdAPISecure") == "YES" }

    private static func setting(_ key: String) -> String? {
        Bundle.main.object(forInfoDictionaryKey: key) as? String
    }
}

extension EvdClient {
    static func configured(token: String?) throws -> EvdClient {
        try EvdClient(host: Server.host, port: Server.port, secure: Server.isSecure, token: token)
    }
}
