import CoreTransferable
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

private enum IntakeError: LocalizedError {
    case invalidDirectory, unsupported
    var errorDescription: String? {
        switch self {
        case .invalidDirectory: "The private intake folder isn’t available."
        case .unsupported: "Photos didn’t give us a supported photo or movie file."
        }
    }
}

private struct SelectedFile: Transferable {
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .image) { file in try stage(file.file) }
        FileRepresentation(importedContentType: .movie) { file in try stage(file.file) }
    }

    private static func stage(_ received: URL) throws -> Self {
        let fm = FileManager.default
        let inbox = fm.homeDirectoryForCurrentUser.appending(path: "Pictures/FireVault Pilot/Apple Photos Picker", directoryHint: .isDirectory)
        let folder = try inbox.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        guard folder.isDirectory == true, folder.isSymbolicLink == false,
              inbox.resolvingSymlinksInPath().path == inbox.path else { throw IntakeError.invalidDirectory }
        let input = try received.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey])
        let types = ["heic", "heif", "jpg", "jpeg", "png", "mov", "mp4", "m4v"]
        guard types.contains(received.pathExtension.lowercased()), input.isRegularFile == true,
              let size = input.fileSize, size > 0, size <= 2_000_000_000 else { throw IntakeError.unsupported }
        let token = UUID().uuidString.lowercased()
        let readName = String(received.deletingPathExtension().lastPathComponent.unicodeScalars
            .filter { CharacterSet.alphanumerics.contains($0) || $0 == "-" || $0 == "_" }
            .prefix(40))
        let name = "\(readName.isEmpty ? "selection" : readName)-\(token).\(received.pathExtension.lowercased())"
        let hidden = inbox.appending(path: ".picker-\(token)")
        let final = inbox.appending(path: name)
        do {
            try fm.copyItem(at: received, to: hidden)
            try fm.setAttributes([.posixPermissions: 0o600], ofItemAtPath: hidden.path)
            guard try hidden.resourceValues(forKeys: [.fileSizeKey]).fileSize == size else { throw IntakeError.unsupported }
            try fm.moveItem(at: hidden, to: final)
            return Self(url: final)
        } catch {
            try? fm.removeItem(at: hidden)
            throw error
        }
    }
}

@main
struct FireVaultPhotosPilot: App {
    @State private var selected: PhotosPickerItem?
    @State private var busy = false
    @State private var message = "Pick one regular photo or short video. Your library won’t be changed."

    var body: some Scene {
        WindowGroup("FireVault Photos Pilot") {
            VStack(alignment: .leading, spacing: 14) {
                Text("Import from Apple Photos").font(.title2.bold())
                Text(message).font(.callout).fixedSize(horizontal: false, vertical: true)
                PhotosPicker("Choose photo or video", selection: $selected,
                             matching: .any(of: [.all(of: [.images, .not(.livePhotos)]), .videos]),
                             preferredItemEncoding: .current)
                    .disabled(busy)
            }
            .padding(24)
            .frame(minWidth: 460, minHeight: 155)
            .onChange(of: selected) { _, item in
                guard let item else { return }
                busy = true
                message = "Preparing the selected file…"
                Task {
                    defer { busy = false; selected = nil }
                    do {
                        guard let file = try await item.loadTransferable(type: SelectedFile.self) else {
                            throw IntakeError.unsupported
                        }
                        message = "Staged \(file.url.lastPathComponent) for verification. The Photos original is unchanged."
                    } catch {
                        message = "Nothing imported: \(error.localizedDescription)"
                    }
                }
            }
        }
        .defaultSize(width: 490, height: 175)
    }
}
