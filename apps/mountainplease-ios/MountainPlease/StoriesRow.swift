import SwiftUI

/// The attendee's stories, the oldest first, and "Soon" while more are coming. Nothing when there is neither.
struct StoriesRow: View {
    let reels: [StoryReel]
    let seen: Set<String>
    let showsSoon: Bool
    let onOpen: @MainActor (StoryReel.ID) -> Void

    private static let size: CGFloat = 64

    var body: some View {
        if showsSoon || !reels.isEmpty {
            ScrollViewReader { scroll in
                ScrollView(.horizontal) {
                    HStack(alignment: .top, spacing: 14) {
                        ForEach(reels) { reel in
                            Button {
                                onOpen(reel.id)
                            } label: {
                                circle(of: reel, isNew: !seen.contains(reel.id))
                            }
                            .buttonStyle(.plain)
                            .id(reel.id)
                        }
                        if showsSoon { soon }
                    }
                    .padding(.horizontal, 24)
                }
                .scrollIndicators(.hidden)
                .onChange(of: reels.map(\.id), initial: true) {
                    if let first = reels.first(where: { !seen.contains($0.id) }) { scroll.scrollTo(first.id, anchor: .leading) }
                }
            }
        }
    }

    private func circle(of reel: StoryReel, isNew: Bool) -> some View {
        VStack(spacing: 6) {
            StoryCover(page: reel.pages.first)
                .frame(width: Self.size - 8, height: Self.size - 8)
                .clipShape(.circle)
                .frame(width: Self.size, height: Self.size)
                .overlay {
                    Circle().strokeBorder(
                        LinearGradient(
                            colors: isNew ? [Theme.highlight, Theme.danger, Theme.primary] : [Theme.raised, Theme.raised],
                            startPoint: .bottomLeading,
                            endPoint: .topTrailing
                        ),
                        lineWidth: 2.5
                    )
                }
            name(reel.title, isNew ? Theme.text : Theme.muted)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(reel.title), \(reel.subtitle)\(isNew ? ", new" : "")")
    }

    private var soon: some View {
        VStack(spacing: 6) {
            Image(systemName: "play.fill")
                .foregroundStyle(Theme.control)
                .frame(width: Self.size - 8, height: Self.size - 8)
                .background(Theme.card, in: .circle)
                .frame(width: Self.size, height: Self.size)
                .overlay { Circle().strokeBorder(Theme.control, style: StrokeStyle(lineWidth: 2, dash: [4, 4])) }
            name("Soon", Theme.muted)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("More stories come in the morning")
    }

    private func name(_ text: String, _ color: Color) -> some View {
        Text(text)
            .font(.caption2)
            .foregroundStyle(color)
            .lineLimit(1)
            .frame(width: Self.size + 8)
    }
}

private struct StoryCover: View {
    let page: StoryPage?

    @State private var image: UIImage?

    var body: some View {
        ZStack {
            Theme.card
            if let image {
                Image(uiImage: image).resizable().scaledToFill()
            }
        }
        .task(id: page) { image = await load() }
    }

    private func load() async -> UIImage? {
        guard case .media(let media, _, _) = page?.content else { return nil }
        return await StoryFiles.cover(of: media)
    }
}

/// Opens the wrapped.
struct WrappedCard: View {
    let reel: StoryReel
    let action: @MainActor () -> Void

    var body: some View {
        Button(action: action) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(reel.title)
                        .font(.headline)
                        .fontWidth(.expanded)
                        .multilineTextAlignment(.leading)
                    Text("Your festival in numbers").font(.subheadline).opacity(0.85)
                }
                Spacer()
                Image(systemName: "play.circle.fill").font(.largeTitle)
            }
            .foregroundStyle(.white)
            .padding(16)
            .background(
                LinearGradient(
                    colors: [Color(hex: 0xD9441F), Color(hex: 0xC4155F), Color(hex: 0x6A14E0)],
                    startPoint: .topLeading,
                    endPoint: .bottomTrailing
                ),
                in: .rect(cornerRadius: 18)
            )
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 24)
    }
}

/// Asks before the phone does, because it can ask only once.
struct PhotoAccessCard: View {
    let action: @MainActor () async -> Void

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "photo.stack").font(.title2).foregroundStyle(Theme.highlight)
            VStack(alignment: .leading, spacing: 2) {
                Text("Add your own photos").font(.subheadline.bold()).foregroundStyle(Theme.text)
                Text("What you took at each stop joins your stories. It stays on your phone.")
                    .font(.caption)
                    .foregroundStyle(Theme.muted)
            }
            Spacer(minLength: 0)
            Button("Add") {
                Task { await action() }
            }
            .buttonStyle(.bordered)
        }
        .padding(14)
        .background(Theme.card, in: .rect(cornerRadius: 14))
        .padding(.horizontal, 24)
    }
}
