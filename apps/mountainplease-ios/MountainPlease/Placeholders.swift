import SwiftUI

struct CrewView: View {
    var body: some View {
        NavigationStack {
            Placeholder(title: "Your crew", icon: "person.3.fill",
                        detail: "Find your friends on the mountain and see where they're at.")
        }
    }
}

struct Placeholder: View {
    let title: String
    let icon: String
    let detail: String

    var body: some View {
        ContentUnavailableView(title, systemImage: icon, description: Text(detail))
            .navigationTitle(title)
    }
}
