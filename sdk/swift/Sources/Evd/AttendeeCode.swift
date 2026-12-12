/// The QR code attendees show to be added to a group: `EVD-ME:` followed by their code from `EvdClient.myCode`.
public enum AttendeeCode {
    private static let prefix = "EVD-ME:"

    public static func payload(for code: String) -> String {
        prefix + code
    }

    /// The code in a scanned QR code, or nil when it isn't an attendee's.
    public static func code(in payload: String) -> String? {
        payload.hasPrefix(prefix) ? String(payload.dropFirst(prefix.count)) : nil
    }
}
