import CoreBluetooth
import Foundation
import Observation

/// A bracelet heard over Bluetooth. `id` is its evd bracelet ID, such as `E6:D0:6E:82:9B:18`.
public struct NearbyBracelet: Identifiable, Hashable, Sendable {
    public let id: String
    /// Smoothed signal strength in dBm.
    public let rssi: Int
    public let heardAt: Date
}

/// Finds bracelets by listening to their adverts. Bracelets never accept connections: each advert carries
/// manufacturer data with the Bluetooth SIG test company ID 0xFFFF, followed by the 6-byte bracelet ID.
@MainActor
@Observable
public final class BraceletLink: NSObject {
    /// Within reach of the phone. Measured on an iPhone 15 Pro: touching reads about -22 to -30 dBm,
    /// a bracelet lying nearby -40 to -50.
    public static let closeRSSI = -40
    private static let forgetAfter: TimeInterval = 3
    private nonisolated static let prefix: [UInt8] = [0xFF, 0xFF, 0xE6, 0xD0]

    public private(set) var heard: [String: NearbyBracelet] = [:]
    public private(set) var isScanning = false
    @ObservationIgnored private lazy var central = CBCentralManager(delegate: self, queue: .main)

    /// Bracelets close enough to pair, strongest first.
    public var close: [NearbyBracelet] {
        heard.values.filter { $0.rssi >= Self.closeRSSI }.sorted { $0.rssi > $1.rssi }
    }

    public override init() {
        super.init()
    }

    public func startScan() {
        isScanning = true
        if central.state == .poweredOn {
            central.scanForPeripherals(withServices: nil, options: [CBCentralManagerScanOptionAllowDuplicatesKey: true])
        }
    }

    public func stopScan() {
        isScanning = false
        central.stopScan()
        heard = [:]
    }

    private func hear(_ id: String, rssi: Int, at now: Date) {
        heard = heard.filter { now.timeIntervalSince($0.value.heardAt) < Self.forgetAfter }
        let smoothed = heard[id].map { ($0.rssi + rssi) / 2 } ?? rssi
        heard[id] = NearbyBracelet(id: id, rssi: smoothed, heardAt: now)
        #if DEBUG
        print("evd-rssi \(id) raw=\(rssi) smoothed=\(smoothed) close=\(smoothed >= Self.closeRSSI)")
        #endif
    }

    nonisolated static func braceletID(in advertisement: [String: Any]) -> String? {
        guard let data = advertisement[CBAdvertisementDataManufacturerDataKey] as? Data, data.count >= 8 else {
            return nil
        }
        let bytes = [UInt8](data.prefix(8))
        guard Array(bytes.prefix(4)) == prefix else { return nil }
        return bytes.dropFirst(2).map { String(format: "%02X", $0) }.joined(separator: ":")
    }
}

extension BraceletLink: CBCentralManagerDelegate {
    nonisolated public func centralManagerDidUpdateState(_: CBCentralManager) {
        MainActor.assumeIsolated {
            if isScanning {
                startScan()
            }
        }
    }

    nonisolated public func centralManager(
        _: CBCentralManager,
        didDiscover _: CBPeripheral,
        advertisementData: [String: Any],
        rssi RSSI: NSNumber
    ) {
        // CoreBluetooth reports 127 when it could not measure the signal.
        guard let id = Self.braceletID(in: advertisementData), RSSI.intValue != 127 else { return }
        let rssi = RSSI.intValue
        MainActor.assumeIsolated {
            hear(id, rssi: rssi, at: .now)
        }
    }
}
