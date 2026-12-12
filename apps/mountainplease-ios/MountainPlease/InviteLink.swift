import Foundation

/// What a friend gets to join a group. The web page behind it opens the app with `<bundle ID>://join/<code>`.
enum InviteLink {
    static func url(code: String) -> URL? {
        var link = URLComponents()
        link.scheme = Server.isSecure ? "https" : "http"
        link.host = Server.host
        link.port = Server.port == (Server.isSecure ? 443 : 80) ? nil : Server.port
        link.path = "/join/\(Bundle.main.bundleIdentifier ?? "")/\(code)"
        return link.url
    }

    static func code(in url: URL) -> String? {
        url.host() == "join" ? url.lastPathComponent : nil
    }
}
