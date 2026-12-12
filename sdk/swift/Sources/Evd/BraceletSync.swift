import CoreBluetooth
import Foundation
import Observation

public enum BraceletSyncError: Error, Sendable {
    case busy
    case bluetoothOff
    case timedOut
    case missingService
    case couldNotConnect(String)
    case disconnected
    case writeFailed(String)
}

/// Writes a profile to a bracelet: finds it by its adverts, connects, sends a `Begin`, the profile in `Data`
/// writes, and a `Commit`, all with response, then disconnects.
@MainActor
@Observable
public final class BraceletSync: NSObject {
    private static let service = CBUUID(string: "65766400-0000-1000-8000-00805F9B34FB")
    private static let characteristic = CBUUID(string: "65766403-0000-1000-8000-00805F9B34FB")
    private static let largestWrite = 180
    private static let timeout: Duration = .seconds(30)

    private struct Job {
        let id: UUID
        let braceletID: String
        let profile: Data
        let done: CheckedContinuation<Void, any Error>
        var peripheral: CBPeripheral?
        var writes: [Data] = []
    }

    public private(set) var isSyncing = false
    @ObservationIgnored private var job: Job?
    @ObservationIgnored private lazy var central = CBCentralManager(delegate: self, queue: .main)

    public override init() {
        super.init()
    }

    /// `braceletID` as in `BraceletLink`, such as `E6:D0:6E:82:9B:18`.
    public func sync(_ profile: BraceletProfile, to braceletID: String) async throws {
        guard job == nil else { throw BraceletSyncError.busy }
        let id = UUID()
        isSyncing = true
        defer { isSyncing = false }
        try await withCheckedThrowingContinuation { continuation in
            job = Job(id: id, braceletID: braceletID, profile: profile.encoded(), done: continuation)
            Task { [weak self] in
                try? await Task.sleep(for: Self.timeout)
                guard let self, self.job?.id == id else { return }
                self.finish(.failure(BraceletSyncError.timedOut))
            }
            start()
        }
    }

    private func start() {
        switch central.state {
        case .poweredOn:
            central.scanForPeripherals(withServices: nil)
        case .poweredOff, .unauthorized, .unsupported:
            finish(.failure(BraceletSyncError.bluetoothOff))
        default:
            break
        }
    }

    private func finish(_ result: Result<Void, any Error>) {
        guard let job else { return }
        self.job = nil
        central.stopScan()
        if let peripheral = job.peripheral {
            central.cancelPeripheralConnection(peripheral)
        }
        job.done.resume(with: result)
    }

    private func writes(for profile: Data, chunk: Int) -> [Data] {
        var length = UInt32(profile.count).littleEndian
        let begin = Data([1]) + Data(bytes: &length, count: 4)
        let data = stride(from: 0, to: profile.count, by: chunk).map { start in
            Data([2]) + profile[start..<min(start + chunk, profile.count)]
        }
        return [begin] + data + [Data([3])]
    }

    private func writeNext(to peripheral: CBPeripheral, _ characteristic: CBCharacteristic) {
        guard var job, !job.writes.isEmpty else {
            finish(.success(()))
            return
        }
        let write = job.writes.removeFirst()
        self.job = job
        peripheral.writeValue(write, for: characteristic, type: .withResponse)
    }
}

extension BraceletSync: @MainActor CBCentralManagerDelegate {
    public func centralManagerDidUpdateState(_: CBCentralManager) {
        if job?.peripheral == nil {
            start()
        }
    }

    public func centralManager(
        _ central: CBCentralManager,
        didDiscover peripheral: CBPeripheral,
        advertisementData: [String: Any],
        rssi _: NSNumber
    ) {
        guard var job, job.peripheral == nil, BraceletLink.braceletID(in: advertisementData) == job.braceletID else {
            return
        }
        central.stopScan()
        job.peripheral = peripheral
        self.job = job
        peripheral.delegate = self
        central.connect(peripheral)
    }

    public func centralManager(_: CBCentralManager, didConnect peripheral: CBPeripheral) {
        peripheral.discoverServices([Self.service])
    }

    public func centralManager(_: CBCentralManager, didFailToConnect peripheral: CBPeripheral, error: (any Error)?) {
        guard job?.peripheral === peripheral else { return }
        finish(.failure(BraceletSyncError.couldNotConnect(error?.localizedDescription ?? "unknown")))
    }

    public func centralManager(
        _: CBCentralManager,
        didDisconnectPeripheral peripheral: CBPeripheral,
        error _: (any Error)?
    ) {
        guard job?.peripheral === peripheral else { return }
        finish(.failure(BraceletSyncError.disconnected))
    }
}

extension BraceletSync: @MainActor CBPeripheralDelegate {
    public func peripheral(_ peripheral: CBPeripheral, didDiscoverServices _: (any Error)?) {
        guard let service = peripheral.services?.first(where: { $0.uuid == Self.service }) else {
            finish(.failure(BraceletSyncError.missingService))
            return
        }
        peripheral.discoverCharacteristics([Self.characteristic], for: service)
    }

    public func peripheral(
        _ peripheral: CBPeripheral,
        didDiscoverCharacteristicsFor service: CBService,
        error _: (any Error)?
    ) {
        guard var job,
              let characteristic = service.characteristics?.first(where: { $0.uuid == Self.characteristic })
        else {
            finish(.failure(BraceletSyncError.missingService))
            return
        }
        let chunk = min(peripheral.maximumWriteValueLength(for: .withResponse), Self.largestWrite) - 1
        job.writes = writes(for: job.profile, chunk: chunk)
        self.job = job
        writeNext(to: peripheral, characteristic)
    }

    public func peripheral(
        _ peripheral: CBPeripheral,
        didWriteValueFor characteristic: CBCharacteristic,
        error: (any Error)?
    ) {
        if let error {
            finish(.failure(BraceletSyncError.writeFailed(error.localizedDescription)))
        } else {
            writeNext(to: peripheral, characteristic)
        }
    }
}
