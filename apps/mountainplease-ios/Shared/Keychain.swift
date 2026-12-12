import Foundation
import Security

/// One secret string in the keychain, readable after the first unlock and never synced off this device.
struct KeychainItem {
    let service: String

    private var query: [CFString: Any] {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: service]
    }

    func load() -> String? {
        var result: CFTypeRef?
        let lookup = query.merging([kSecReturnData: true]) { $1 }
        guard SecItemCopyMatching(lookup as CFDictionary, &result) == errSecSuccess, let data = result as? Data else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }

    func save(_ value: String?) {
        SecItemDelete(query as CFDictionary)
        guard let value else { return }
        let entry = query.merging([
            kSecValueData: Data(value.utf8),
            kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
        ]) { $1 }
        SecItemAdd(entry as CFDictionary, nil)
    }
}
