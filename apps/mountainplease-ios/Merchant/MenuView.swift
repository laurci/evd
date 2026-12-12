import Evd
import SwiftUI

struct MenuView: View {
    let merchant: Evd_V1_Merchant

    @Environment(TerminalStore.self) private var store
    @State private var draft: Evd_V1_Merchant
    @State private var busy = false
    @State private var error: String?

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
                        HStack {
                            TextField("Item", text: $draft.items[index].name)
                            TextField("Price", value: price(index), format: .number.precision(.fractionLength(2)))
                                .keyboardType(.decimalPad)
                                .multilineTextAlignment(.trailing)
                                .monospacedDigit()
                                .frame(maxWidth: 100)
                        }
                    }
                    .onDelete { draft.items.remove(atOffsets: $0) }
                    Button("Add item", systemImage: "plus") {
                        draft.items.append(Evd_V1_Item())
                    }
                } header: {
                    Text("Items")
                } footer: {
                    Text("Swipe an item left to stop selling it.")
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
