import GRPCCore
import GRPCNIOTransportHTTP2

public struct EvdEventFilter: Sendable {
    public var bracelets: [String]
    public var groups: [UInt32]

    public init(bracelets: [String] = [], groups: [UInt32] = []) {
        self.bracelets = bracelets
        self.groups = groups
    }
}

public final class EvdClient: Sendable {
    private let grpc: GRPCClient<HTTP2ClientTransport.Posix>
    private let metadata: Metadata
    private let runner: Task<Void, Error>

    public init(host: String, port: Int = 8080, apiKey: String) throws {
        let transport = try HTTP2ClientTransport.Posix(
            target: .dns(host: host, port: port),
            transportSecurity: .plaintext
        )
        let grpc = GRPCClient(transport: transport)
        self.grpc = grpc
        self.metadata = ["authorization": "Bearer \(apiKey)"]
        self.runner = Task { try await grpc.runConnections() }
    }

    deinit {
        grpc.beginGracefulShutdown()
        runner.cancel()
    }

    public func pair(id: String, displayName: String, demographics: Evd_V1_Demographics = .init()) async throws -> Evd_V1_Bracelet {
        var request = Evd_V1_PairRequest()
        request.id = id
        request.displayName = displayName
        request.demographics = demographics
        return try await Evd_V1_Bracelets.Client(wrapping: grpc).pair(request, metadata: metadata)
    }

    public func places() async throws -> [Evd_V1_Place] {
        try await Evd_V1_Places.Client(wrapping: grpc).list(.init(), metadata: metadata).places
    }

    public func send(_ payload: Evd_V1_Payload, to target: Evd_V1_Target) async throws -> Evd_V1_SendResponse {
        var request = Evd_V1_SendRequest()
        request.target = target
        request.payload = payload
        return try await Evd_V1_Messaging.Client(wrapping: grpc).send(request, metadata: metadata)
    }

    public func events(filter: EvdEventFilter = .init()) -> AsyncThrowingStream<Evd_V1_Event, Error> {
        var request = Evd_V1_SubscribeRequest()
        request.bracelets = filter.bracelets
        request.groups = filter.groups
        let messaging = Evd_V1_Messaging.Client(wrapping: grpc)
        let metadata = metadata
        return AsyncThrowingStream { continuation in
            let task = Task {
                do {
                    try await messaging.subscribe(request, metadata: metadata) { response in
                        for try await event in response.messages {
                            continuation.yield(event)
                        }
                    }
                    continuation.finish()
                } catch {
                    continuation.finish(throwing: error)
                }
            }
            continuation.onTermination = { _ in task.cancel() }
        }
    }
}
