import Evd
import SwiftUI

struct HomeView: View {
    let attendee: Evd_V1_Attendee

    @AppStorage(BraceletKey.id) private var braceletID: String?

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 16) {
                Text("Hi, \(attendee.profile.displayName)")
                    .font(.title.bold())
                    .foregroundStyle(Theme.text)
                if braceletID == nil {
                    Text("Pair your bracelet to link it to your account.")
                        .foregroundStyle(Theme.muted)
                    NavigationLink {
                        PairView()
                    } label: {
                        Label("Pair your bracelet", systemImage: "applewatch.radiowaves.left.and.right")
                    }
                    .buttonStyle(PrimaryButtonStyle())
                } else {
                    Label("Your bracelet is paired", systemImage: "checkmark.circle.fill")
                        .foregroundStyle(Theme.highlight)
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .padding(24)
            .screenBackground()
            .navigationTitle("Home")
        }
    }
}
