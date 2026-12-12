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
                    NavigationLink {
                        PairView()
                    } label: {
                        Label("Pair your festival bracelet", systemImage: "applewatch.radiowaves.left.and.right")
                            .font(.subheadline)
                    }
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
            .padding(24)
            .screenBackground()
            .navigationTitle("Home")
        }
    }
}
