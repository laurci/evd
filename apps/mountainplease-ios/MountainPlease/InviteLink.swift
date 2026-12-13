import Foundation

/// What a friend gets to join a group. The web page behind it opens the app with `<bundle ID>://join/<code>`.
enum InviteLink {
    static func url(code: String) -> URL? {
        Server.url("/join/\(Bundle.main.bundleIdentifier ?? "")/\(code)")
    }

    static func code(in url: URL) -> String? {
        url.host() == "join" ? url.lastPathComponent : nil
    }
}
