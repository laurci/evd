import Evd
import SwiftUI

/// Asks for the attendee's details one question at a time. Runs right after
/// sign-up, and again from Settings to edit the answers.
struct ProfileFlow: View {
    private enum Step: Int, CaseIterable {
        case name
        case picture
        case birthYear
        case gender
        case country

        var title: String {
            switch self {
            case .name: "What should we call you?"
            case .picture: "Do you want to add a picture?"
            case .birthYear: "What year were you born?"
            case .gender: "What's your gender?"
            case .country: "Which country are you coming from?"
            }
        }

        var hint: String {
            switch self {
            case .name: "This is the name your crew will see."
            case .picture: "Your friends see it in your groups, and the festival's organizers see it too. Without one, they see this."
            case .birthYear, .gender, .country:
                "Organizers use this for crowd stats. Skip it if you'd rather not say."
            }
        }
    }

    private static let thisYear = Calendar(identifier: .gregorian).component(.year, from: .now)

    private let savedPicture: Picture
    let cancelTitle: String
    let onCancel: @MainActor () -> Void
    let onSaved: @MainActor () -> Void

    @Environment(SessionStore.self) private var session
    @State private var step = Step.name
    @State private var name: String
    @State private var picture: Picture
    @State private var birthYear: Int?
    @State private var gender: Evd_V1_Gender
    @State private var country: String
    @State private var countryQuery = ""
    @State private var problem: String?
    @State private var busy = false
    @FocusState private var fieldFocused: Bool

    init(
        profile: Evd_V1_Profile,
        picture: String?,
        cancelTitle: String,
        onCancel: @escaping @MainActor () -> Void,
        onSaved: @escaping @MainActor () -> Void = {}
    ) {
        self.cancelTitle = cancelTitle
        self.onCancel = onCancel
        self.onSaved = onSaved
        let demographics = profile.demographics
        savedPicture = Picture(saved: picture)
        _name = State(initialValue: profile.displayName)
        _picture = State(initialValue: savedPicture)
        _birthYear = State(initialValue: demographics.hasBirthYear ? Int(demographics.birthYear) : nil)
        _gender = State(initialValue: demographics.gender)
        _country = State(initialValue: demographics.country)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            header
            VStack(alignment: .leading, spacing: 8) {
                Text(step.title)
                    .font(.title.bold())
                    .foregroundStyle(Theme.text)
                    .accessibilityAddTraits(.isHeader)
                Text(step.hint)
                    .foregroundStyle(Theme.muted)
            }
            question
                .frame(maxHeight: .infinity, alignment: .top)
            if let problem {
                ErrorLabel(message: problem)
            }
            SubmitButton(title: step == .country ? "Save profile" : "Continue", busy: busy, action: advance)
                .disabled(busy || !isAnswered)
            if step != .name && step != .picture {
                Button("Skip this question", action: skip)
                    .frame(maxWidth: .infinity, minHeight: 44)
                    .disabled(busy)
            }
        }
        .padding(24)
        .screenBackground()
        .onChange(of: step, initial: true) { fieldFocused = step == .name }
    }

    private var header: some View {
        VStack(alignment: .leading, spacing: 12) {
            Button(step == .name ? cancelTitle : "Back", action: back)
                .frame(minHeight: 44)
                .disabled(busy)
            HStack(spacing: 6) {
                ForEach(Step.allCases, id: \.self) { other in
                    Capsule()
                        .fill(other.rawValue <= step.rawValue ? Theme.highlight : Theme.raised)
                        .frame(height: 4)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("Question \(step.rawValue + 1) of \(Step.allCases.count)")
        }
    }

    @ViewBuilder
    private var question: some View {
        switch step {
        case .name:
            TextField("Name", text: $name)
                .textContentType(.givenName)
                .submitLabel(.continue)
                .focused($fieldFocused)
                .onSubmit { if isAnswered { advance() } }
                .fieldStyle(focused: fieldFocused)
        case .picture:
            PicturePicker(name: name, picture: $picture)
        case .birthYear:
            Picker("Birth year", selection: $birthYear) {
                Text("Choose a year").tag(Int?.none)
                ForEach((1900...Self.thisYear).reversed(), id: \.self) { year in
                    Text(String(year)).tag(Int?.some(year))
                }
            }
            .pickerStyle(.wheel)
            .labelsHidden()
            .frame(maxWidth: .infinity)
        case .gender:
            VStack(spacing: 10) {
                ChoiceRow(title: "Woman", selected: gender == .female) { gender = .female }
                ChoiceRow(title: "Man", selected: gender == .male) { gender = .male }
                ChoiceRow(title: "Non-binary or another gender", selected: gender == .other) { gender = .other }
            }
        case .country:
            VStack(spacing: 10) {
                TextField("Search countries", text: $countryQuery)
                    .autocorrectionDisabled()
                    .focused($fieldFocused)
                    .fieldStyle(focused: fieldFocused)
                ScrollView {
                    LazyVStack(spacing: 10) {
                        ForEach(Country.matching(countryQuery)) { option in
                            ChoiceRow(flag: option.flag, title: option.name, selected: country == option.id) {
                                country = option.id
                                fieldFocused = false
                            }
                        }
                    }
                }
                .scrollDismissesKeyboard(.immediately)
            }
        }
    }

    private var trimmedName: String {
        name.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private var isAnswered: Bool {
        switch step {
        case .name: (1...40).contains(trimmedName.count)
        case .picture: true
        case .birthYear: birthYear != nil
        case .gender: gender != .unspecified
        case .country: !country.isEmpty
        }
    }

    private func back() {
        problem = nil
        if let previous = Step(rawValue: step.rawValue - 1) {
            step = previous
        } else {
            onCancel()
        }
    }

    private func skip() {
        switch step {
        case .name, .picture: return
        case .birthYear: birthYear = nil
        case .gender: gender = .unspecified
        case .country: country = ""
        }
        advance()
    }

    private func advance() {
        if let next = Step(rawValue: step.rawValue + 1) {
            step = next
        } else {
            save()
        }
    }

    private func save() {
        var profile = Evd_V1_Profile()
        profile.displayName = trimmedName
        profile.demographics.gender = gender
        profile.demographics.country = country
        if let birthYear {
            profile.demographics.birthYear = UInt32(birthYear)
        }
        problem = nil
        busy = true
        Task {
            defer { busy = false }
            do {
                if picture != savedPicture {
                    try await session.save(photo: picture.chosenJPEG)
                }
                try await session.save(profile)
                onSaved()
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}

private struct ChoiceRow: View {
    var flag: String?
    let title: String
    let selected: Bool
    let action: @MainActor () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                if let flag {
                    Text(flag).font(.title2).accessibilityHidden(true)
                }
                Text(title)
                Spacer()
                if selected {
                    Image(systemName: "checkmark").fontWeight(.bold)
                }
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: 52)
            .foregroundStyle(selected ? Theme.ink : Theme.text)
            .background(selected ? Theme.primary : Theme.card, in: .rect(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

private struct Country: Identifiable {
    let id: String
    let name: String

    /// A flag emoji is the two letters of the region code as regional indicators.
    var flag: String {
        String(String.UnicodeScalarView(id.unicodeScalars.compactMap { UnicodeScalar(0x1F1E6 - 0x41 + $0.value) }))
    }

    /// The phone's own region first, then alphabetical.
    private static let all: [Country] = {
        let home = Locale.current.region?.identifier
        return Locale.Region.isoRegions
            .filter { $0.identifier.count == 2 && $0.subRegions.isEmpty }
            .compactMap { region in
                Locale.current.localizedString(forRegionCode: region.identifier)
                    .map { Country(id: region.identifier, name: $0) }
            }
            .sorted { a, b in
                if (a.id == home) != (b.id == home) { return a.id == home }
                return a.name.localizedStandardCompare(b.name) == .orderedAscending
            }
    }()

    static func matching(_ query: String) -> [Country] {
        let query = query.trimmingCharacters(in: .whitespaces)
        return query.isEmpty ? all : all.filter { $0.name.localizedStandardContains(query) }
    }
}
