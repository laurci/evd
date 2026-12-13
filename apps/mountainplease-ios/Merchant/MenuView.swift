import Evd
import SwiftUI

struct MenuView: View {
    let merchant: Evd_V1_Merchant

    @Environment(TerminalStore.self) private var store
    @State private var draft: Evd_V1_Merchant
    @State private var busy = false
    @State private var error: String?
    @State private var announcement = ""
    @State private var announcing = false
    @State private var announced: String?
    @State private var announceError: String?

    init(merchant: Evd_V1_Merchant) {
        self.merchant = merchant
        _draft = State(initialValue: merchant)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section("Stand") {
                    TextField("Name", text: $draft.name)
                }
                .listRowBackground(Theme.card)
                Section {
                    ForEach(draft.items.indices, id: \.self) { index in
                        VStack(alignment: .leading, spacing: 6) {
                            HStack {
                                TextField("Item", text: $draft.items[index].name)
                                TextField("Price", value: price(index), format: .number.precision(.fractionLength(2)))
                                    .keyboardType(.decimalPad)
                                    .multilineTextAlignment(.trailing)
                                    .monospacedDigit()
                                    .frame(maxWidth: 100)
                            }
                            HStack(spacing: 4) {
                                Image(systemName: "person.2.fill").foregroundStyle(Theme.muted)
                                Text("got").foregroundStyle(Theme.muted)
                                TextField("a cold one (tells their friends)", text: crewNote(index))
                            }
                            .font(.footnote)
                        }
                    }
                    .onDelete { draft.items.remove(atOffsets: $0) }
                    Button("Add item", systemImage: "plus") {
                        draft.items.append(Evd_V1_Item())
                    }
                } header: {
                    Text("Items")
                } footer: {
                    Text("Swipe an item left to stop selling it. When an item tells friends, buying it lets the buyer's crew elsewhere know, like \"Ana got a cold one. Want to join?\"")
                }
                .listRowBackground(Theme.card)
                Section {
                    if let error {
                        ErrorLabel(message: error)
                    }
                    SubmitButton(title: "Save", busy: busy) {
                        Task { await save() }
                    }
                    .disabled(draft == merchant || busy)
                }
                .listRowBackground(Color.clear)
                Section {
                    TextField("Two beers for 10 until 9 pm", text: $announcement, axis: .vertical)
                        .lineLimit(2...4)
                    if let announced {
                        Label(announced, systemImage: "checkmark.circle.fill").foregroundStyle(Theme.primary)
                    }
                    if let announceError {
                        ErrorLabel(message: announceError)
                    }
                    SubmitButton(title: "Announce to everyone", busy: announcing) {
                        Task { await announce() }
                    }
                    .disabled(announcement.trimmingCharacters(in: .whitespaces).isEmpty || announcing)
                } header: {
                    Text("Announce a deal")
                } footer: {
                    Text("It shows on every bracelet at the festival, with your stand's name. Once a day, up to 96 characters.")
                }
                .listRowBackground(Theme.card)
            }
            .scrollContentBackground(.hidden)
            .background(Theme.background)
            .navigationTitle("Menu")
            .onChange(of: merchant) { _, saved in draft = saved }
        }
    }

    private func price(_ index: Int) -> Binding<Double> {
        Binding {
            Double(draft.items[index].priceCents) / 100
        } set: {
            draft.items[index].priceCents = UInt32(max(0, ($0 * 100).rounded()))
        }
    }

    private func crewNote(_ index: Int) -> Binding<String> {
        Binding {
            draft.items[index].crewNote
        } set: { note in
            if note.isEmpty {
                draft.items[index].clearCrewNote()
            } else {
                draft.items[index].crewNote = note
            }
        }
    }

    private func announce() async {
        announcing = true
        announced = nil
        announceError = nil
        do {
            let reached = try await store.announce(announcement.trimmingCharacters(in: .whitespacesAndNewlines))
            announced = "On its way to \(reached) bracelet\(reached == 1 ? "" : "s")"
            announcement = ""
        } catch {
            announceError = error.localizedDescription
        }
        announcing = false
    }

    private func save() async {
        busy = true
        error = nil
        do {
            try await store.save(draft)
        } catch {
            self.error = error.localizedDescription
        }
        busy = false
    }
}
