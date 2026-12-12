import PhotosUI
import SwiftUI

enum Picture: Equatable {
    case none
    /// The one that is already on the server, by its ID.
    case saved(String)
    case chosen(jpeg: Data)

    init(saved id: String?) {
        self = id.map(Picture.saved) ?? .none
    }

    var chosenJPEG: Data? {
        if case .chosen(let jpeg) = self { jpeg } else { nil }
    }
}

/// Shows a picture, to be replaced with one from the phone's photos or with the gradient.
struct PicturePicker: View {
    let name: String
    @Binding var picture: Picture

    @State private var item: PhotosPickerItem?
    @State private var problem: String?

    var body: some View {
        VStack(spacing: 12) {
            PhotosPicker(selection: $item, matching: .images) {
                VStack(spacing: 12) {
                    face
                    Text(picture == .none ? "Choose a picture" : "Choose another picture")
                }
            }
            if picture != .none {
                Button("Remove the picture") {
                    picture = .none
                    item = nil
                }
                .frame(minHeight: 44)
            }
            if let problem {
                ErrorLabel(message: problem)
            }
        }
        .frame(maxWidth: .infinity)
        .task(id: item) { await take(item) }
    }

    @ViewBuilder
    private var face: some View {
        switch picture {
        case .none: AvatarFace(name: name, image: nil, size: 128)
        case .saved(let id): Avatar(name: name, picture: id, size: 128)
        case .chosen(let jpeg): AvatarFace(name: name, image: UIImage(data: jpeg), size: 128)
        }
    }

    private func take(_ item: PhotosPickerItem?) async {
        guard let item else { return }
        problem = nil
        let data = try? await item.loadTransferable(type: Data.self)
        if let jpeg = data.flatMap({ UIImage(data: $0) })?.squareJPEG() {
            picture = .chosen(jpeg: jpeg)
        } else if !Task.isCancelled {
            problem = "This picture couldn't be opened. Try another one."
        }
    }
}

private extension UIImage {
    /// The middle of it, small enough to load quickly at a crowded festival. Drops where it was taken.
    func squareJPEG(side: CGFloat = 512) -> Data? {
        let scale = side / min(size.width, size.height)
        let drawn = CGSize(width: size.width * scale, height: size.height * scale)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let canvas = UIGraphicsImageRenderer(size: CGSize(width: side, height: side), format: format)
        return canvas.jpegData(withCompressionQuality: 0.8) { _ in
            draw(in: CGRect(
                x: (side - drawn.width) / 2,
                y: (side - drawn.height) / 2,
                width: drawn.width,
                height: drawn.height
            ))
        }
    }
}
