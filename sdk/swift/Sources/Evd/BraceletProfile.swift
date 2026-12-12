import Foundation

/// What the wearer's phone writes to their bracelet, encoded as in `evd-protocol`'s `sync` module.
public struct BraceletProfile: Sendable, Equatable {
    public static let avatarSide = 56
    public static let avatarBytes = avatarSide * avatarSide * 2
    public static let maxCrew = 6
    public static let maxName = 24
    public static let maxCurrency = 3
    private static let version: UInt8 = 2

    public struct Colour: Sendable, Equatable {
        public let red: UInt8
        public let green: UInt8
        public let blue: UInt8

        public init(red: UInt8, green: UInt8, blue: UInt8) {
            self.red = red
            self.green = green
            self.blue = blue
        }

        public init(_ rgb: UInt32) {
            self.init(red: UInt8((rgb >> 16) & 0xFF), green: UInt8((rgb >> 8) & 0xFF), blue: UInt8(rgb & 0xFF))
        }

        /// From `#rrggbb`.
        public init?(hex: String) {
            guard hex.count == 7, hex.hasPrefix("#"), let rgb = UInt32(hex.dropFirst(), radix: 16) else { return nil }
            self.init(rgb)
        }
    }

    public struct Person: Sendable, Equatable {
        public let attendeeID: UInt32
        public let name: String
        /// 56×56 RGB565 pixels, row by row, most significant byte first.
        public let avatar: Data?

        public init(attendeeID: UInt32, name: String, avatar: Data?) {
            self.attendeeID = attendeeID
            self.name = name
            self.avatar = avatar
        }
    }

    public struct Money: Sendable, Equatable {
        public let cents: Int32
        /// A currency code such as `RON`, at most three bytes; empty when there is none.
        public let currency: String

        public init(cents: Int32, currency: String) {
            self.cents = cents
            self.currency = currency
        }
    }

    public let festival: String
    public let primary: Colour
    public let highlight: Colour
    public let balance: Money?
    public let wearer: Person
    public let crew: [Person]

    /// Keeps the first six of `crew`.
    public init(festival: String, primary: Colour, highlight: Colour, balance: Money?, wearer: Person, crew: [Person]) {
        self.festival = festival
        self.primary = primary
        self.highlight = highlight
        self.balance = balance
        self.wearer = wearer
        self.crew = Array(crew.prefix(Self.maxCrew))
    }

    public func encoded() -> Data {
        var out = Data([Self.version])
        Self.append(text: festival, to: &out)
        out.append(contentsOf: [primary.red, primary.green, primary.blue, highlight.red, highlight.green, highlight.blue])
        if let balance {
            out.append(1)
            withUnsafeBytes(of: balance.cents.littleEndian) { out.append(contentsOf: $0) }
            Self.append(text: balance.currency, to: &out, most: Self.maxCurrency)
        } else {
            out.append(0)
        }
        Self.append(person: wearer, to: &out)
        out.append(UInt8(crew.count))
        for person in crew {
            Self.append(person: person, to: &out)
        }
        return out
    }

    private static func append(text: String, to out: inout Data, most: Int = maxName) {
        var bytes = 0
        let kept = text.prefix { character in
            bytes += character.utf8.count
            return bytes <= most
        }
        let utf8 = Array(kept.utf8)
        out.append(UInt8(utf8.count))
        out.append(contentsOf: utf8)
    }

    private static func append(person: Person, to out: inout Data) {
        withUnsafeBytes(of: person.attendeeID.littleEndian) { out.append(contentsOf: $0) }
        append(text: person.name, to: &out)
        if let avatar = person.avatar, avatar.count == avatarBytes {
            out.append(1)
            out.append(avatar)
        } else {
            out.append(0)
        }
    }
}
