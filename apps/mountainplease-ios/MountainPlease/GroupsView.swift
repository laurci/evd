import Evd
import SwiftUI

/// Where everyone in a group was last, with a menu in the header to switch to another group.
struct GroupsView: View {
    private enum Sheet: Identifiable {
        case create
        case myCode
        case addPeople(Evd_V1_AttendeeGroup)

        var id: String {
            switch self {
            case .create: "create"
            case .myCode: "myCode"
            case .addPeople: "addPeople"
            }
        }
    }

    @Environment(GroupStore.self) private var store
    @State private var sheet: Sheet?
    @State private var picked: Evd_V1_GroupMember?
    @State private var leaves = false
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .screenBackground()
                .navigationTitle("Groups")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { header }
                .sheet(item: $sheet) { sheet in
                    switch sheet {
                    case .create: NewGroupView()
                    case .myCode: MyCodeView()
                    case .addPeople(let group): AddPeopleView(group: group)
                    }
                }
                .alert("That didn't work", isPresented: $problem.isSet(), presenting: problem) { _ in
                    Button("OK") {}
                } message: { problem in
                    Text(problem)
                }
                .task {
                    while !Task.isCancelled {
                        await store.reload()
                        try? await Task.sleep(for: .seconds(15))
                    }
                }
        }
    }

    @ViewBuilder
    private var content: some View {
        switch store.load {
        case .loading:
            ProgressView()
        case .failed(let message):
            ContentUnavailableView {
                Label("Couldn't load your groups", systemImage: "wifi.slash")
            } description: {
                Text(message)
            } actions: {
                Button("Try again") { Task { await store.reload() } }
            }
        case .loaded:
            if let group = store.selected {
                TimelineView(.everyMinute) { context in
                    members(of: group, now: context.date)
                }
            } else {
                nothing
            }
        }
    }

    private var nothing: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 24) {
                VStack(alignment: .leading, spacing: 8) {
                    Text("Create your first group")
                        .font(.title2.bold())
                        .foregroundStyle(Theme.text)
                        .accessibilityAddTraits(.isHeader)
                    Text("Add your friends to it, and see where everyone was last.")
                        .foregroundStyle(Theme.muted)
                }
                GroupForm()
                VStack(spacing: 8) {
                    Text("Do your friends have a group already?")
                        .font(.subheadline)
                        .foregroundStyle(Theme.muted)
                    Button("Show my QR code", systemImage: "qrcode") { sheet = .myCode }
                        .frame(minHeight: 44)
                }
                .frame(maxWidth: .infinity)
            }
            .padding(24)
        }
        .scrollDismissesKeyboard(.interactively)
    }

    private func members(of group: Evd_V1_AttendeeGroup, now: Date) -> some View {
        List {
            Section {
                ForEach(group.members, id: \.attendeeID) { member in
                    if group.isRunByYou {
                        Button { picked = member } label: { GroupMemberRow(member: member, now: now) }
                            .buttonStyle(.plain)
                    } else {
                        GroupMemberRow(member: member, now: now)
                    }
                }
            } footer: {
                if group.members.count == 1 {
                    Text("It's only you in here. Tap the button in the corner to add your friends.")
                }
            }
            .listRowBackground(Theme.card)
            leaderboard(of: group)
            Section {
                Button("Leave this group", role: .destructive) { leaves = true }
                    .foregroundStyle(Theme.danger)
                    .confirmationDialog("Leave \(group.name)?", isPresented: $leaves, titleVisibility: .visible) {
                        Button("Leave", role: .destructive) { change { try await store.leave(group) } }
                    } message: {
                        Text(
                            group.members.count == 1
                                ? "You're the last one in it, so the group will be deleted."
                                : "You won't see each other's places anymore."
                        )
                    }
            }
            .listRowBackground(Theme.card)
        }
        .scrollContentBackground(.hidden)
        .refreshable { await store.reload() }
        .confirmationDialog(
            picked?.displayName ?? "", isPresented: $picked.isSet(), titleVisibility: .visible, presenting: picked
        ) { member in
            if member.role == .admin {
                Button(member.isYou ? "Stop being an admin" : "Remove as admin") {
                    change { try await store.setRole(.member, of: member, in: group) }
                }
            } else {
                Button("Make admin") { change { try await store.setRole(.admin, of: member, in: group) } }
            }
            if !member.isYou {
                Button("Remove from the group", role: .destructive) {
                    change { try await store.remove(member, from: group) }
                }
            }
        }
    }

    private func leaderboard(of group: Evd_V1_AttendeeGroup) -> some View {
        let players = group.members
            .filter(\.hasBlackjack)
            .sorted { ($0.blackjack.won, $1.blackjack.played) > ($1.blackjack.won, $0.blackjack.played) }
        return Section {
            ForEach(Array(players.enumerated()), id: \.element.attendeeID) { rank, member in
                HStack(spacing: 12) {
                    Text("\(rank + 1)")
                        .font(.headline.monospacedDigit())
                        .foregroundStyle(rank == 0 ? Theme.highlight : Theme.muted)
                        .frame(width: 24)
                    Avatar(name: member.displayName, picture: member.picture, size: 32)
                    Text(member.isYou ? "You" : member.displayName)
                        .foregroundStyle(Theme.text)
                    Spacer()
                    VStack(alignment: .trailing, spacing: 2) {
                        Text("\(member.blackjack.won) won")
                            .font(.headline.monospacedDigit())
                            .foregroundStyle(Theme.text)
                        Text("of \(member.blackjack.played)")
                            .font(.caption.monospacedDigit())
                            .foregroundStyle(Theme.muted)
                    }
                }
            }
        } header: {
            Text("21 on the bracelet")
        } footer: {
            Text(players.isEmpty
                ? "Open 21 on your bracelet and win a hand to get on the board."
                : "Hands won at 21 on the bracelet. Play more to climb.")
        }
        .listRowBackground(Theme.card)
    }

    @ToolbarContentBuilder
    private var header: some ToolbarContent {
        if let group = store.selected {
            ToolbarItem(placement: .principal) {
                Menu {
                    Picker("Group", selection: Binding(get: { group.id }, set: { store.selectedID = $0 })) {
                        ForEach(store.groups, id: \.id) { Text($0.name).tag($0.id) }
                    }
                    .pickerStyle(.inline)
                    Divider()
                    Button("Create new group", systemImage: "plus") { sheet = .create }
                } label: {
                    HStack(spacing: 8) {
                        Avatar(name: group.name, picture: group.picture, size: 28)
                        Text(group.name)
                            .font(.headline)
                            .lineLimit(1)
                            .foregroundStyle(Theme.text)
                        Image(systemName: "chevron.up.chevron.down")
                            .font(.caption)
                            .foregroundStyle(Theme.muted)
                    }
                }
                .accessibilityLabel("Group, \(group.name)")
            }
            ToolbarItem(placement: .topBarLeading) {
                Button("Show my QR code", systemImage: "qrcode") { sheet = .myCode }
            }
            if group.isRunByYou {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Add people", systemImage: "person.badge.plus") { sheet = .addPeople(group) }
                }
            }
        }
    }

    private func change(_ request: @escaping @MainActor () async throws -> Void) {
        Task {
            do {
                try await request()
            } catch {
                problem = error.localizedDescription
                await store.reload()
            }
        }
    }
}

private struct GroupMemberRow: View {
    let member: Evd_V1_GroupMember
    let now: Date

    /// Bracelets are heard every few seconds. After two minutes without one, they may be anywhere.
    private var isThereNow: Bool { now.timeIntervalSince(member.lastSeen.at.date) < 120 }

    var body: some View {
        HStack(spacing: 12) {
            Avatar(name: member.displayName, picture: member.picture, size: 44)
            VStack(alignment: .leading, spacing: 2) {
                Text(member.isYou ? "\(member.displayName) (you)" : member.displayName)
                    .foregroundStyle(Theme.text)
                    .lineLimit(1)
                if member.role == .admin {
                    Text("Admin")
                        .font(.caption)
                        .foregroundStyle(Theme.muted)
                }
            }
            Spacer()
            if member.hasLastSeen {
                VStack(alignment: .trailing, spacing: 2) {
                    Text(member.lastSeen.place)
                        .foregroundStyle(Theme.text)
                        .multilineTextAlignment(.trailing)
                    Text(isThereNow ? "Now" : member.lastSeen.at.date.formatted(.relative(presentation: .named)))
                        .font(.caption)
                        .foregroundStyle(isThereNow ? Theme.highlight : Theme.muted)
                }
            } else {
                Text("Not seen yet")
                    .font(.subheadline)
                    .foregroundStyle(Theme.muted)
            }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// A name and a picture for a new group.
struct GroupForm: View {
    var onCreated: @MainActor () -> Void = {}

    @Environment(GroupStore.self) private var store
    @State private var name = ""
    @State private var picture = Picture.none
    @State private var problem: String?
    @State private var busy = false
    @FocusState private var fieldFocused: Bool

    private var trimmedName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var isNamed: Bool { (1...40).contains(trimmedName.count) }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            PicturePicker(name: name, picture: $picture)
            TextField("Group name", text: $name)
                .submitLabel(.done)
                .focused($fieldFocused)
                .fieldStyle(focused: fieldFocused)
            if let problem {
                ErrorLabel(message: problem)
            }
            SubmitButton(title: "Create group", busy: busy, action: create)
                .disabled(busy || !isNamed)
        }
    }

    private func create() {
        problem = nil
        busy = true
        Task {
            defer { busy = false }
            do {
                try await store.create(name: trimmedName, photo: picture.chosenJPEG)
                onCreated()
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}

private struct NewGroupView: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ScrollView {
                GroupForm(onCreated: { dismiss() }).padding(24)
            }
            .scrollDismissesKeyboard(.interactively)
            .screenBackground()
            .navigationTitle("New group")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            }
        }
    }
}

extension Binding {
    /// For alerts and dialogs that are there as long as there is something to show.
    @MainActor
    func isSet<Wrapped: Sendable>() -> Binding<Bool> where Value == Wrapped? {
        Binding<Bool>(get: { wrappedValue != nil }, set: { if !$0 { wrappedValue = nil } })
    }
}
