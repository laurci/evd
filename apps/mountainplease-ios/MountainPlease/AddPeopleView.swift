import ContactsUI
import Evd
import MessageUI
import SwiftUI

/// For a group's admins: scan a friend's QR code, or send an invite to someone who isn't here.
struct AddPeopleView: View {
    private struct Recipient: Identifiable {
        let id: String
    }

    let group: Evd_V1_AttendeeGroup

    @Environment(SessionStore.self) private var session
    @Environment(GroupStore.self) private var store
    @Environment(\.dismiss) private var dismiss
    @State private var link: URL?
    @State private var problem: String?
    @State private var picksContact = false
    @State private var recipient: Recipient?

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    QRCodeReader(prompt: "Scan a friend's QR code. They find it in their Groups tab.", use: add)
                    VStack(alignment: .leading, spacing: 12) {
                        Text("Not here with you?")
                            .font(.headline)
                            .foregroundStyle(Theme.text)
                            .accessibilityAddTraits(.isHeader)
                        if let link {
                            invites(link)
                        } else if let problem {
                            ErrorLabel(message: problem)
                            Button("Try again") { Task { await loadLink() } }.frame(minHeight: 44)
                        } else {
                            ProgressView().frame(maxWidth: .infinity, minHeight: 52)
                        }
                    }
                }
                .padding(24)
            }
            .screenBackground()
            .navigationTitle("Add to \(group.name)")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
            .task { await loadLink() }
        }
    }

    @ViewBuilder
    private func invites(_ link: URL) -> some View {
        let text = "Join \u{201C}\(group.name)\u{201D} on Mountain Please, so we can find each other: \(link.absoluteString)"
        if MFMessageComposeViewController.canSendText() {
            Button("Invite from your contacts") { picksContact = true }
                .buttonStyle(PrimaryButtonStyle())
                .background(ContactPicker(isPresented: $picksContact) { recipient = Recipient(id: $0) })
                .sheet(item: $recipient) { recipient in
                    MessageComposer(recipient: recipient.id, text: text) { self.recipient = nil }
                        .ignoresSafeArea()
                }
        }
        ShareLink("Send a link another way", item: text)
            .frame(maxWidth: .infinity, minHeight: 44)
        Text("Whoever opens the link can join. It works for 7 days, or until you remove someone from the group.")
            .font(.subheadline)
            .foregroundStyle(Theme.muted)
    }

    private func add(_ payload: String) async throws -> String {
        guard let code = AttendeeCode.code(in: payload) else {
            throw WrongCode(errorDescription: "That isn't a friend's code. Ask them to open it in their Groups tab.")
        }
        guard let name = try await store.add(code: code, to: group) else { return "They're in the group already" }
        return "\(name) is in the group"
    }

    private func loadLink() async {
        problem = nil
        do {
            link = InviteLink.url(code: try await session.signedIn { try await $0.invite(toGroup: group.id) })
        } catch {
            problem = error.localizedDescription
        }
    }
}

/// The phone's own list of contacts, which only tells the app which number was picked. It is presented from an empty
/// view controller, because it closes by itself and would take a SwiftUI sheet around it along.
private struct ContactPicker: UIViewControllerRepresentable {
    @Binding var isPresented: Bool
    let onPick: @MainActor (String) -> Void

    func makeUIViewController(context _: Context) -> UIViewController {
        UIViewController()
    }

    func updateUIViewController(_ host: UIViewController, context: Context) {
        context.coordinator.parent = self
        guard isPresented, host.presentedViewController == nil else { return }
        let picker = CNContactPickerViewController()
        picker.delegate = context.coordinator
        picker.displayedPropertyKeys = [CNContactPhoneNumbersKey]
        picker.predicateForEnablingContact = NSPredicate(format: "phoneNumbers.@count > 0")
        picker.predicateForSelectionOfContact = NSPredicate(format: "phoneNumbers.@count == 1")
        host.present(picker, animated: true)
    }

    func makeCoordinator() -> Coordinator {
        Coordinator(parent: self)
    }

    @MainActor
    final class Coordinator: NSObject, @preconcurrency CNContactPickerDelegate {
        var parent: ContactPicker

        init(parent: ContactPicker) {
            self.parent = parent
        }

        func contactPicker(_ picker: CNContactPickerViewController, didSelect contact: CNContact) {
            finish(picker, number: contact.phoneNumbers.first?.value)
        }

        func contactPicker(_ picker: CNContactPickerViewController, didSelect property: CNContactProperty) {
            finish(picker, number: property.value as? CNPhoneNumber)
        }

        func contactPickerDidCancel(_: CNContactPickerViewController) {
            parent.isPresented = false
        }

        private func finish(_ picker: CNContactPickerViewController, number: CNPhoneNumber?) {
            parent.isPresented = false
            guard let number = number?.stringValue else { return }
            picker.dismiss(animated: true) { [parent] in parent.onPick(number) }
        }
    }
}

private struct MessageComposer: UIViewControllerRepresentable {
    let recipient: String
    let text: String
    let onFinish: @MainActor () -> Void

    func makeUIViewController(context: Context) -> MFMessageComposeViewController {
        let composer = MFMessageComposeViewController()
        composer.recipients = [recipient]
        composer.body = text
        composer.messageComposeDelegate = context.coordinator
        return composer
    }

    func updateUIViewController(_: MFMessageComposeViewController, context _: Context) {}

    func makeCoordinator() -> Coordinator {
        Coordinator(onFinish: onFinish)
    }

    @MainActor
    final class Coordinator: NSObject, @preconcurrency MFMessageComposeViewControllerDelegate {
        let onFinish: @MainActor () -> Void

        init(onFinish: @escaping @MainActor () -> Void) {
            self.onFinish = onFinish
        }

        func messageComposeViewController(
            _: MFMessageComposeViewController, didFinishWith _: MessageComposeResult
        ) {
            onFinish()
        }
    }
}
