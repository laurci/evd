import CoreBluetooth

public enum EvdBle {
    public static var service: CBUUID { CBUUID(string: "65766400-0000-1000-8000-00805F9B34FB") }
    public static var identity: CBUUID { CBUUID(string: "65766401-0000-1000-8000-00805F9B34FB") }
    public static var payment: CBUUID { CBUUID(string: "65766402-0000-1000-8000-00805F9B34FB") }
}

public struct DiscoveredBracelet: Identifiable, Hashable, Sendable {
    public let id: UUID
    public let name: String?
    public let rssi: Int
}

@MainActor
public final class BraceletLink: NSObject, ObservableObject {
    @Published public private(set) var discovered: [UUID: DiscoveredBracelet] = [:]
    @Published public private(set) var isScanning = false

    private lazy var central = CBCentralManager(delegate: self, queue: .main)

    public override init() {
        super.init()
    }

    public func startScan() {
        isScanning = true
        if central.state == .poweredOn {
            central.scanForPeripherals(withServices: [EvdBle.service])
        }
    }

    public func stopScan() {
        isScanning = false
        central.stopScan()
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
        _ central: CBCentralManager,
        didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any],
        rssi RSSI: NSNumber
    ) {
        let bracelet = DiscoveredBracelet(id: peripheral.identifier, name: peripheral.name, rssi: RSSI.intValue)
        MainActor.assumeIsolated {
            discovered[bracelet.id] = bracelet
        }
    }
}
