import SwiftUI

struct PairView: View {
    var body: some View {
        Placeholder(title: "Pair your bracelet", icon: "applewatch.radiowaves.left.and.right",
                    detail: "Scan for your bracelet to link it to your account.")
    }
}

struct CrewView: View {
    var body: some View {
        Placeholder(title: "Your crew", icon: "person.3.fill",
                    detail: "Find your friends on the mountain and see where they're at.")
    }
}

struct MerchantView: View {
    var body: some View {
        Placeholder(title: "Merchant", icon: "creditcard.fill",
                    detail: "Charge a bracelet for drinks, food and merch.")
    }
}

struct Placeholder: View {
    let title: String
    let icon: String
    let detail: String

    var body: some View {
        NavigationStack {
            ContentUnavailableView(title, systemImage: icon, description: Text(detail))
                .navigationTitle(title)
        }
    }
}
