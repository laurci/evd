import AuthenticationServices
import SwiftUI

struct AuthView: View {
    @Environment(SessionStore.self) private var session
    @State private var problem: String?
    @State private var busy = false
    @State private var showsServer = false

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Spacer()
            Wordmark()
            Text("Sign in to link your bracelet and find your crew.")
                .foregroundStyle(Theme.muted)
            Spacer()

            if let problem {
                ErrorLabel(message: problem)
            }
            if busy {
                ProgressView()
                    .frame(maxWidth: .infinity, minHeight: 52)
            } else {
                SignInWithAppleButton(.continue) { request in
                    request.requestedScopes = [.fullName]
                } onCompletion: { result in
                    finish(result)
                }
                .signInWithAppleButtonStyle(.white)
                .frame(height: 52)
                .clipShape(.rect(cornerRadius: 14))
            }
            Button("Server settings") { showsServer = true }
                .font(.footnote)
                .frame(maxWidth: .infinity, minHeight: 44)
        }
        .padding(24)
        .screenBackground()
        .sheet(isPresented: $showsServer) { ServerSheet() }
    }

    private func finish(_ result: Result<ASAuthorization, any Error>) {
        problem = nil
        switch result {
        case .success(let authorization):
            guard
                let credential = authorization.credential as? ASAuthorizationAppleIDCredential,
                let token = credential.identityToken.flatMap({ String(data: $0, encoding: .utf8) })
            else {
                problem = "Apple didn't confirm who you are. Try again."
                return
            }
            signIn(token: token, name: credential.fullName?.givenName)
        case .failure(let error):
            if (error as? ASAuthorizationError)?.code != .canceled {
                problem = "Apple sign-in didn't work. Check that this phone is signed in to an Apple Account."
            }
        }
    }

    private func signIn(token: String, name: String?) {
        busy = true
        Task {
            defer { busy = false }
            do {
                try await session.signIn(appleIdentityToken: token, name: name)
            } catch {
                problem = error.localizedDescription
            }
        }
    }
}
