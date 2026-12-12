import Evd
import Foundation

extension EvdClient {
    /// A client for the API this build was configured with (`MP_API_*` in Config/Local.xcconfig).
    static func configured(token: String?) throws -> EvdClient {
        let info = Bundle.main.infoDictionary ?? [:]
        return try EvdClient(
            host: info["EvdAPIHost"] as? String ?? "localhost",
            port: (info["EvdAPIPort"] as? String).flatMap(Int.init) ?? 8080,
            secure: info["EvdAPISecure"] as? String == "YES",
            token: token
        )
    }
}
