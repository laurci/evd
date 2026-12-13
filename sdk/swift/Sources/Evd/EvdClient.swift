import Foundation
import GRPCCore
import GRPCNIOTransportHTTP2

public enum EvdError: LocalizedError, Equatable, Sendable {
    case unauthenticated(String)
    case rejected(String)
    case unreachable

    public var errorDescription: String? {
        switch self {
        case .unauthenticated(let message), .rejected(let message): message
        case .unreachable: "Can't reach the festival server. Check your connection and try again."
        }
    }

    init(_ error: RPCError) {
        switch error.code {
        case .unauthenticated: self = .unauthenticated(error.message)
        case .unavailable, .deadlineExceeded: self = .unreachable
        default: self = .rejected(error.message)
        }
    }
}

public struct EvdEventFilter: Sendable {
    public var festival: UInt32
    public var bracelets: [String]
    public var groups: [UInt32]

    public init(festival: UInt32, bracelets: [String] = [], groups: [UInt32] = []) {
        self.festival = festival
        self.bracelets = bracelets
        self.groups = groups
    }
}

public final class EvdClient: Sendable {
    private let grpc: GRPCClient<HTTP2ClientTransport.Posix>
    private let metadata: Metadata
    private let runner: Task<Void, Error>

    /// `token` is an API key or the session token from `signIn`.
    public init(host: String, port: Int = 8080, secure: Bool = false, token: String? = nil) throws {
        let transport = try HTTP2ClientTransport.Posix(
            target: .dns(host: host, port: port),
            transportSecurity: secure ? .tls : .plaintext,
            config: .defaults {
                $0.connection.keepalive = .init(time: .seconds(20), timeout: .seconds(10), allowWithoutCalls: false)
            }
        )
        let grpc = GRPCClient(transport: transport)
        self.grpc = grpc
        self.metadata = token.map { ["authorization": "Bearer \($0)"] } ?? [:]
        self.runner = Task { try await grpc.runConnections() }
    }

    deinit {
        grpc.beginGracefulShutdown()
        runner.cancel()
    }

    /// `appleIdentityToken` is the JWT in `ASAuthorizationAppleIDCredential.identityToken`.
    /// Creates the account the first time.
    public func signIn(appleIdentityToken: String) async throws -> Evd_V1_Session {
        var request = Evd_V1_SignInRequest()
        request.appleIdentityToken = appleIdentityToken
        return try await account { try await $0.signIn(request, metadata: $1, options: $2) }
    }

    public func signOut() async throws {
        _ = try await account { try await $0.signOut(.init(), metadata: $1, options: $2) }
    }

    public func me() async throws -> Evd_V1_Attendee {
        try await account { try await $0.me(.init(), metadata: $1, options: $2) }
    }

    /// Shows the attendee as they are now, and again as soon as that changes, such as when an organizer unpairs their
    /// bracelet. Goes on until the connection breaks or the task is cancelled.
    public func watch(_ show: @Sendable @escaping (Evd_V1_Attendee) async -> Void) async throws {
        do {
            try await Evd_V1_Attendees.Client(wrapping: grpc).watch(.init(), metadata: metadata) { response in
                for try await attendee in response.messages {
                    await show(attendee)
                }
            }
        } catch let error as RPCError {
            throw EvdError(error)
        }
    }

    public func save(_ profile: Evd_V1_Profile) async throws -> Evd_V1_Attendee {
        try await account { try await $0.saveProfile(profile, metadata: $1, options: $2) }
    }

    /// Replaces the attendee's picture with a JPEG of up to 512 KiB, or removes it when nil.
    public func savePhoto(_ jpeg: Data?) async throws -> Evd_V1_Attendee {
        var request = Evd_V1_SavePhotoRequest()
        if let jpeg {
            request.photo = jpeg
        }
        return try await account { try await $0.savePhoto(request, metadata: $1, options: $2) }
    }

    /// The JPEG behind a `photoID`. An ID always stands for the same picture, so it can be kept.
    public func photo(id: String) async throws -> Data {
        var request = Evd_V1_PhotoRequest()
        request.id = id
        return try await account { try await $0.photo(request, metadata: $1, options: $2) }.photo
    }

    /// When the attendee's festival is, and who plays there, soonest first.
    public func schedule() async throws -> Evd_V1_AttendeeSchedule {
        try await account { try await $0.schedule(.init(), metadata: $1, options: $2) }
    }

    /// Where the attendee stopped, the oldest stop first, with what organizers photographed there. A day's stories come
    /// at 09:00 on the next day, on a clock that is this far ahead of UTC.
    public func stories(utcOffsetMinutes: Int32) async throws -> [Evd_V1_Story] {
        let request = Evd_V1_AttendeeStoriesRequest.with { $0.utcOffsetMinutes = utcOffsetMinutes }
        return try await account { try await $0.stories(request, metadata: $1, options: $2) }.stories
    }

    /// What the attendee did at the festival. Nil until it is over, and for someone who was never there.
    public func wrapped(utcOffsetMinutes: Int32) async throws -> Evd_V1_Wrapped? {
        let request = Evd_V1_WrappedRequest.with { $0.utcOffsetMinutes = utcOffsetMinutes }
        let response = try await account { try await $0.wrapped(request, metadata: $1, options: $2) }
        return response.hasWrapped ? response.wrapped : nil
    }

    /// The attendee's balance, and what they added to it and paid, newest first.
    public func wallet() async throws -> Evd_V1_AttendeeWallet {
        try await account { try await $0.wallet(.init(), metadata: $1, options: $2) }
    }

    /// Starts adding that much to the balance, for Stripe's `PaymentSheet` to take the payment. The wallet has the money
    /// once they have paid.
    public func topUp(amountCents: UInt32) async throws -> Evd_V1_TopUpPayment {
        try await account { try await $0.topUp(.with { $0.amountCents = amountCents }, metadata: $1, options: $2) }
    }

    /// Their bracelet reminds them that many minutes before it starts, from 1 to 1440. 30 when nil.
    /// Call it again to change how long before.
    public func markInterested(
        performanceID: UInt32, remindMinutesBefore: UInt32? = nil
    ) async throws -> Evd_V1_ScheduledPerformance {
        var request = Evd_V1_MarkInterestedRequest()
        request.performanceID = performanceID
        if let remindMinutesBefore {
            request.remindMinutesBefore = remindMinutesBefore
        }
        return try await account { try await $0.markInterested(request, metadata: $1, options: $2) }
    }

    public func unmarkInterested(performanceID: UInt32) async throws -> Evd_V1_ScheduledPerformance {
        var request = Evd_V1_UnmarkInterestedRequest()
        request.performanceID = performanceID
        return try await account { try await $0.unmarkInterested(request, metadata: $1, options: $2) }
    }

    /// Links the bracelet to the signed-in attendee, who needs a profile first. Pairing your own bracelet again is fine;
    /// someone else's is rejected.
    public func pair(braceletID: String) async throws -> Evd_V1_Bracelet {
        var request = Evd_V1_PairRequest()
        request.id = braceletID
        return try await call { try await Evd_V1_Bracelets.Client(wrapping: grpc).pair(request, metadata: $0, options: $1) }
    }

    /// The groups the attendee is in, with where everyone was last.
    public func groups() async throws -> [Evd_V1_AttendeeGroup] {
        try await groups { try await $0.list(.init(), metadata: $1, options: $2) }.groups
    }

    /// The attendee becomes its admin. `photo` is a JPEG of up to 512 KiB.
    public func createGroup(name: String, photo: Data? = nil) async throws -> Evd_V1_AttendeeGroup {
        var request = Evd_V1_CreateAttendeeGroupRequest()
        request.name = name
        if let photo {
            request.photo = photo
        }
        return try await groups { try await $0.create(request, metadata: $1, options: $2) }
    }

    /// What the attendee's QR code says, see `AttendeeCode`. It works for 10 minutes, or until the next one.
    public func myCode() async throws -> String {
        try await groups { try await $0.myCode(.init(), metadata: $1, options: $2) }.code
    }

    /// Adds whoever shows this code. Like everything below except `joinGroup` and `leaveGroup`, only for admins.
    public func add(code: String, toGroup groupID: UInt32) async throws -> Evd_V1_AttendeeGroup {
        var request = Evd_V1_AddByCodeRequest()
        request.groupID = groupID
        request.code = code
        return try await groups { try await $0.addByCode(request, metadata: $1, options: $2) }
    }

    /// A code that lets anyone join for 7 days, for a link to `/join/<bundle ID>/<code>` on the API's address.
    public func invite(toGroup groupID: UInt32) async throws -> String {
        var request = Evd_V1_InviteToGroupRequest()
        request.groupID = groupID
        return try await groups { try await $0.invite(request, metadata: $1, options: $2) }.code
    }

    public func joinGroup(code: String) async throws -> Evd_V1_AttendeeGroup {
        var request = Evd_V1_JoinGroupRequest()
        request.code = code
        return try await groups { try await $0.join(request, metadata: $1, options: $2) }
    }

    /// Rejected when it would leave the group without an admin.
    public func setRole(
        _ role: Evd_V1_GroupRole, of attendeeID: UInt32, inGroup groupID: UInt32
    ) async throws -> Evd_V1_AttendeeGroup {
        var request = Evd_V1_SetGroupRoleRequest()
        request.groupID = groupID
        request.attendeeID = attendeeID
        request.role = role
        return try await groups { try await $0.setRole(request, metadata: $1, options: $2) }
    }

    public func remove(_ attendeeID: UInt32, fromGroup groupID: UInt32) async throws -> Evd_V1_AttendeeGroup {
        var request = Evd_V1_RemoveGroupMemberRequest()
        request.groupID = groupID
        request.attendeeID = attendeeID
        return try await groups { try await $0.removeMember(request, metadata: $1, options: $2) }
    }

    public func leaveGroup(_ groupID: UInt32) async throws {
        var request = Evd_V1_LeaveGroupRequest()
        request.groupID = groupID
        _ = try await groups { try await $0.leave(request, metadata: $1, options: $2) }
    }

    /// Trades a merchant's link code, shown in the dashboard, for a terminal token to pass as `token` from then on.
    public func linkTerminal(code: String) async throws -> Evd_V1_TerminalSession {
        var request = Evd_V1_LinkTerminalRequest()
        request.linkCode = code
        return try await terminal { try await $0.linkTerminal(request, metadata: $1, options: $2) }
    }

    public func terminalMerchant() async throws -> Evd_V1_Merchant {
        try await terminal { try await $0.me(.init(), metadata: $1, options: $2) }
    }

    /// Saves the name and replaces the items. Send new items with ID 0.
    public func save(_ merchant: Evd_V1_Merchant) async throws -> Evd_V1_Merchant {
        try await terminal { try await $0.saveMerchant(merchant, metadata: $1, options: $2) }
    }

    public func charge(_ basket: Evd_V1_Basket) async throws -> Evd_V1_Charge {
        var request = Evd_V1_CreateChargeRequest()
        request.basket = basket
        return try await terminal { try await $0.createCharge(request, metadata: $1, options: $2) }
    }

    /// This merchant's settled charges, newest first, with the names of paired payers by bracelet ID.
    public func history() async throws -> Evd_V1_TerminalHistoryResponse {
        try await terminal { try await $0.history(.init(), metadata: $1, options: $2) }
    }

    /// Who wears each bracelet, in the order asked, up to 20 at once. `hasDisplayName` is false for unpaired ones.
    public func owners(braceletIDs: [String]) async throws -> [Evd_V1_BraceletOwner] {
        var request = Evd_V1_LookUpBraceletsRequest()
        request.bracelets = braceletIDs
        return try await terminal { try await $0.lookUpBracelets(request, metadata: $1, options: $2) }.owners
    }

    /// A note from the merchant on every paired bracelet at its festival, once a day. Returns how many it reaches.
    public func announce(_ text: String) async throws -> UInt32 {
        var request = Evd_V1_AnnounceRequest()
        request.text = text
        return try await terminal { try await $0.announce(request, metadata: $1, options: $2) }.bracelets
    }

    /// Approved when the bracelet is paired, declined when it isn't.
    public func settle(chargeID: UInt32, braceletID: String) async throws -> Evd_V1_Charge {
        var request = Evd_V1_SettleChargeRequest()
        request.chargeID = chargeID
        request.bracelet = braceletID
        return try await terminal { try await $0.settleCharge(request, metadata: $1, options: $2) }
    }

    private func terminal<Reply: Sendable>(
        _ call: (Evd_V1_Terminal.Client<HTTP2ClientTransport.Posix>, Metadata, CallOptions) async throws -> Reply
    ) async throws -> Reply {
        try await self.call { try await call(Evd_V1_Terminal.Client(wrapping: grpc), $0, $1) }
    }

    private func groups<Reply: Sendable>(
        _ call: (Evd_V1_AttendeeGroups.Client<HTTP2ClientTransport.Posix>, Metadata, CallOptions) async throws -> Reply
    ) async throws -> Reply {
        try await self.call { try await call(Evd_V1_AttendeeGroups.Client(wrapping: grpc), $0, $1) }
    }

    private func account<Reply: Sendable>(
        _ call: (Evd_V1_Attendees.Client<HTTP2ClientTransport.Posix>, Metadata, CallOptions) async throws -> Reply
    ) async throws -> Reply {
        try await self.call { try await call(Evd_V1_Attendees.Client(wrapping: grpc), $0, $1) }
    }

    private func call<Reply: Sendable>(
        _ body: (Metadata, CallOptions) async throws -> Reply
    ) async throws -> Reply {
        var options = CallOptions.defaults
        options.timeout = .seconds(10)
        do {
            return try await body(metadata, options)
        } catch let error as RPCError {
            throw EvdError(error)
        }
    }

    public func places() async throws -> [Evd_V1_Place] {
        try await Evd_V1_Places.Client(wrapping: grpc).list(.init(), metadata: metadata).places
    }

    /// A note on the bracelets of the people chosen. Returns how many bracelets it is on its way to.
    public func send(_ notify: Evd_V1_Notify, to recipients: Evd_V1_Recipients, festival: UInt32) async throws -> UInt32 {
        var request = Evd_V1_SendRequest()
        request.festivalID = festival
        request.notify = notify
        request.to = recipients
        return try await Evd_V1_Messaging.Client(wrapping: grpc).send(request, metadata: metadata).bracelets
    }

    public func events(filter: EvdEventFilter) -> AsyncThrowingStream<Evd_V1_Event, Error> {
        let request = Evd_V1_SubscribeRequest.with {
            $0.festivalID = filter.festival
            $0.bracelets = filter.bracelets
            $0.groups = filter.groups
        }
        let grpc = grpc
        let metadata = metadata
        return AsyncThrowingStream { continuation in
            let task = Task { [request] in
                do {
                    let messaging = Evd_V1_Messaging.Client(wrapping: grpc)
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
