import Evd
import UIKit

/// What the wearer's bracelet shows, with pictures by ID.
struct BraceletWearer: Equatable {
    struct Person: Equatable {
        let attendeeID: UInt32
        let name: String
        let picture: String?
    }

    let festival: Evd_V1_FestivalLook
    let balance: BraceletProfile.Money?
    let me: Person
    /// Everyone else in the attendee's groups, group by group in the order they joined.
    let crew: [Person]
    /// The shows the attendee hearted, soonest first.
    let favourites: [BraceletProfile.Show]

    init(
        attendee: Evd_V1_Attendee,
        groups: [Evd_V1_AttendeeGroup],
        balance: BraceletProfile.Money?,
        lineup: Lineup?
    ) {
        let members = groups.flatMap(\.members)
        var seen = Set<UInt32>()
        festival = attendee.festival
        self.balance = balance
        favourites = (lineup?.performances ?? [])
            .filter(\.isFavourite)
            .sorted { $0.start < $1.start }
            .map { BraceletProfile.Show(artist: $0.artist, stage: $0.stage, starts: $0.start, ends: $0.end) }
        me = Person(
            attendeeID: members.first(where: \.isYou)?.attendeeID ?? 0,
            name: attendee.profile.displayName,
            picture: attendee.picture
        )
        crew = members
            .filter { !$0.isYou && seen.insert($0.attendeeID).inserted }
            .prefix(BraceletProfile.maxCrew)
            .map { Person(attendeeID: $0.attendeeID, name: $0.displayName, picture: $0.picture) }
    }
}

/// Writes the wearer to their bracelet, one sync at a time. Asked again during a sync, it syncs again after.
@MainActor
final class BraceletProfileSync {
    private struct Job: Equatable {
        let wearer: BraceletWearer
        let braceletID: String
    }

    private let session: SessionStore
    private let bracelet = BraceletSync()
    private var running: Job?
    private var next: Job?

    init(session: SessionStore) {
        self.session = session
    }

    func sync(_ wearer: BraceletWearer, to braceletID: String) {
        let job = Job(wearer: wearer, braceletID: braceletID)
        next = job == running ? nil : job
        guard running == nil, next != nil else { return }
        Task {
            while let job = next {
                next = nil
                running = job
                do {
                    try await bracelet.sync(await profile(of: job.wearer), to: job.braceletID)
                    log("synced \(job.braceletID)")
                } catch {
                    log("sync to \(job.braceletID) failed: \(error)")
                }
            }
            running = nil
        }
    }

    private func profile(of wearer: BraceletWearer) async -> BraceletProfile {
        var crew: [BraceletProfile.Person] = []
        for person in wearer.crew {
            crew.append(await profile(of: person))
        }
        return BraceletProfile(
            festival: wearer.festival.name.isEmpty ? "Mountain Please" : wearer.festival.name,
            primary: BraceletProfile.Colour(hex: wearer.festival.primaryColor) ?? BraceletProfile.Colour(Theme.primaryHex),
            highlight: BraceletProfile.Colour(hex: wearer.festival.highlightColor)
                ?? BraceletProfile.Colour(Theme.highlightHex),
            balance: wearer.balance,
            wearer: await profile(of: wearer.me),
            crew: crew,
            favourites: wearer.favourites
        )
    }

    private func profile(of person: BraceletWearer.Person) async -> BraceletProfile.Person {
        var avatar: Data?
        if let picture = person.picture, let jpeg = await session.photo(picture) {
            avatar = await Self.avatar(from: jpeg)
        }
        return BraceletProfile.Person(attendeeID: person.attendeeID, name: person.name, avatar: avatar)
    }

    /// Centre-cropped to a square and scaled down to the bracelet's RGB565.
    @concurrent
    private nonisolated static func avatar(from jpeg: Data) async -> Data? {
        let side = BraceletProfile.avatarSide
        guard let image = UIImage(data: jpeg), image.size.width > 0, image.size.height > 0,
              let context = CGContext(
                  data: nil,
                  width: side,
                  height: side,
                  bitsPerComponent: 8,
                  bytesPerRow: side * 4,
                  space: CGColorSpaceCreateDeviceRGB(),
                  bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue
              )
        else { return nil }
        let scale = CGFloat(side) / min(image.size.width, image.size.height)
        let width = image.size.width * scale
        let height = image.size.height * scale
        context.interpolationQuality = .high
        context.translateBy(x: 0, y: CGFloat(side))
        context.scaleBy(x: 1, y: -1)
        UIGraphicsPushContext(context)
        image.draw(in: CGRect(x: (CGFloat(side) - width) / 2, y: (CGFloat(side) - height) / 2, width: width, height: height))
        UIGraphicsPopContext()
        guard let pixels = context.data?.assumingMemoryBound(to: UInt8.self) else { return nil }
        var out = Data(capacity: BraceletProfile.avatarBytes)
        for pixel in 0..<(side * side) {
            let red = UInt16(pixels[pixel * 4]) >> 3
            let green = UInt16(pixels[pixel * 4 + 1]) >> 2
            let blue = UInt16(pixels[pixel * 4 + 2]) >> 3
            let rgb565 = red << 11 | green << 5 | blue
            out.append(UInt8(rgb565 >> 8))
            out.append(UInt8(rgb565 & 0xFF))
        }
        return out
    }

    private func log(_ message: String) {
        #if DEBUG
        print("evd-bracelet-sync \(message)")
        #endif
    }
}
