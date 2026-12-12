import Foundation

/// Groups and pictures, kept on the phone to show them right away, and without a connection. Emptied on signing out.
enum FriendsCache {
    private static let folder = URL.cachesDirectory.appending(path: "friends")

    static func load(_ name: String) -> Data? {
        try? Data(contentsOf: folder.appending(path: name))
    }

    static func save(_ data: Data, as name: String) {
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try? data.write(to: folder.appending(path: name), options: .atomic)
    }

    static func clear() {
        try? FileManager.default.removeItem(at: folder)
    }
}
