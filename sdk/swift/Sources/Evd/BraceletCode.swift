import Foundation

/// The QR code an unpaired bracelet shows on its screen: `EVD:` followed by its bracelet ID.
public enum BraceletCode {
    /// The bracelet ID in a scanned QR code, such as `E6:D0:6E:80:30:EC`, or nil when it isn't a bracelet's code.
    public static func braceletID(in payload: String) -> String? {
        guard payload.hasPrefix("EVD:") else { return nil }
        let id = payload.dropFirst(4).uppercased()
        let bytes = id.split(separator: ":")
        let isHex = bytes.allSatisfy { $0.count == 2 && UInt8($0, radix: 16) != nil }
        guard bytes.count == 6, isHex, bytes.prefix(2) == ["E6", "D0"] else { return nil }
        return id
    }
}
