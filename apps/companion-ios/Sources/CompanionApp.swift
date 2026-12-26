import AVFoundation
import AVKit
import SwiftUI
import UniformTypeIdentifiers
import VisionKit

@main
struct ClipCaptionCompanion: App {
    var body: some Scene { WindowGroup { CompanionView() } }
}

@MainActor
struct CompanionView: View {
    @State private var inviteText = ""
    @State private var scanner = false
    @State private var peer: Invitation?
    @State private var client: NearbyClient?
    @State private var draft: Timeline?
    @State private var directory: URL?
    @State private var transfer: Task<Void, Never>?
    @State private var status = ""
    @State private var clipIndex = 0
    @State private var trimStart = ""
    @State private var trimEnd = ""
    @State private var player: AVPlayer?
    @State private var boundary: Any?
    @State private var sent = false
    @State private var returnDocument: EditableReturn?
    @State private var exportingReturn = false

    var body: some View {
        NavigationStack {
            Form {
                if let draft {
                    timelineSection(draft)
                } else {
                    Section("Nearby desktop") {
                        Button("Scan pairing QR", action: openScanner)
                        TextField("Paste pairing invitation", text: $inviteText)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        Button("Review invitation") { readInvite(inviteText) }
                            .disabled(inviteText.isEmpty || transfer != nil)
                        if let peer {
                            Button("Receive from \(peer.host)") { receive(peer) }
                                .disabled(transfer != nil)
                        }
                    }
                }
                if !status.isEmpty { Section { Text(status) } }
                if transfer != nil { Button("Cancel transfer", role: .cancel, action: cancelTransfer) }
            }
            .navigationTitle("Companion")
            .fileExporter(isPresented: $exportingReturn, document: returnDocument,
                          contentType: .json, defaultFilename: "timeline-edited") { result in
                switch result {
                case .success: status = "Saved. Open the return file in the desktop Companion panel."
                case .failure(let error): status = error.localizedDescription
                }
                returnDocument = nil
            }
            .sheet(isPresented: $scanner) {
                QRScanner { value in
                    scanner = false
                    switch value {
                    case .success(let text): readInvite(text)
                    case .failure(let error): status = error.localizedDescription
                    }
                }.ignoresSafeArea()
            }
        }
    }

    private func timelineSection(_ timeline: Timeline) -> some View {
        let clip = timeline.clips[clipIndex]
        return Group {
            Section("Timeline") {
                Picker("Clip", selection: $clipIndex) {
                    ForEach(timeline.clips.indices, id: \.self) { index in
                        Text(timeline.clips[index].label).tag(index)
                    }
                }.onChange(of: clipIndex) { loadClip() }
                if let player { VideoPlayer(player: player).frame(height: 220) }
                Button("Play cut", action: playCut).disabled(player == nil)
                HStack {
                    Button("Move earlier") { move(-1) }.disabled(clipIndex == 0)
                    Spacer()
                    Button("Move later") { move(1) }.disabled(clipIndex == timeline.clips.count - 1)
                }
                TextField("In (source seconds)", text: $trimStart).keyboardType(.decimalPad)
                TextField("Out (source seconds)", text: $trimEnd).keyboardType(.decimalPad)
                Button("Apply trim", action: applyTrim)
            }.disabled(transfer != nil || sent)
            Section("Captions in this clip") {
                ForEach(timeline.words.indices.filter { index in
                    let word = timeline.words[index]
                    return word.start_ms < clip.end_ms && word.end_ms > clip.start_ms
                }, id: \.self) { index in
                    TextField("Caption word", text: Binding(
                        get: { draft?.words[index].text ?? "" },
                        set: { value in draft?.words[index].text = value }
                    ))
                }
            }.disabled(transfer != nil || sent)
            Section {
                Button("Return edited timeline", action: send).disabled(transfer != nil || sent)
                Button("Save editable return file", action: exportReturn).disabled(transfer != nil)
                Button("Close timeline", role: .destructive, action: reset).disabled(transfer != nil)
            }
        }
    }

    private func openScanner() {
        Task {
            guard DataScannerViewController.isSupported,
                  await AVCaptureDevice.requestAccess(for: .video),
                  DataScannerViewController.isAvailable else {
                status = "Camera scanning is unavailable. Paste the desktop invitation instead."
                return
            }
            scanner = true
        }
    }

    private func readInvite(_ text: String) {
        do {
            peer = try Invitation(text)
            inviteText = ""
            status = "Confirm that the desktop IP matches the QR you intended to scan."
        } catch {
            peer = nil
            status = error.localizedDescription
        }
    }

    private func receive(_ invitation: Invitation) {
        guard transfer == nil else { return }
        let receiver = NearbyClient(invitation)
        client = receiver
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString, isDirectory: true)
        status = "Receiving and verifying previews…"
        transfer = Task {
            defer { transfer = nil }
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
                let timeline = try await receiver.receive(into: folder)
                try Task.checkCancellation()
                directory = folder
                clipIndex = 0
                draft = timeline
                loadClip()
                status = "Timeline received."
            } catch {
                try? FileManager.default.removeItem(at: folder)
                receiver.close()
                client = nil
                status = Task.isCancelled ? "Transfer cancelled." : error.localizedDescription
            }
        }
    }

    private func cancelTransfer() {
        transfer?.cancel()
        client?.close()
        status = "Stopping transfer…"
    }

    private func exportReturn() {
        guard let draft else { return }
        do {
            returnDocument = EditableReturn(data: try draft.encodedReturn())
            exportingReturn = true
        } catch { status = error.localizedDescription }
    }

    private func send() {
        guard transfer == nil, let draft, let client else { return }
        status = "Returning edits…"
        transfer = Task {
            defer { transfer = nil }
            do {
                try await client.send(draft)
                sent = true
                client.close()
                status = "The desktop accepted the edited timeline."
            } catch {
                status = Task.isCancelled ? "Return cancelled. Check the desktop before retrying." : error.localizedDescription
            }
        }
    }

    private func clearPlayer() {
        if let boundary { player?.removeTimeObserver(boundary) }
        boundary = nil
        player?.pause()
        player = nil
    }

    private func loadClip() {
        clearPlayer()
        guard let draft, let directory else { return }
        let clip = draft.clips[clipIndex]
        trimStart = String(Double(clip.start_ms) / 1000)
        trimEnd = String(Double(clip.end_ms) / 1000)
        guard let index = draft.proxyIndex(for: clip) else { return }
        player = AVPlayer(url: directory.appendingPathComponent(draft.proxies[index].file))
    }

    private func playCut() {
        guard let draft, let player else { return }
        let clip = draft.clips[clipIndex]
        guard let index = draft.proxyIndex(for: clip) else { return }
        if let boundary { player.removeTimeObserver(boundary) }
        let origin = draft.proxies[index].source_start_ms
        let start = CMTime(value: Int64(clip.start_ms - origin), timescale: 1000)
        let end = CMTime(value: Int64(clip.end_ms - origin), timescale: 1000)
        boundary = player.addBoundaryTimeObserver(forTimes: [NSValue(time: end)], queue: .main) {
            player.pause()
        }
        player.seek(to: start, toleranceBefore: .zero, toleranceAfter: .zero)
        player.play()
    }

    private func move(_ offset: Int) {
        guard var draft, draft.clips.indices.contains(clipIndex + offset) else { return }
        draft.clips.swapAt(clipIndex, clipIndex + offset)
        self.draft = draft
        clipIndex += offset
        loadClip()
    }

    private func applyTrim() {
        func milliseconds(_ text: String) -> Int? {
            guard let raw = Double(text.replacingOccurrences(of: ",", with: ".")),
                  raw.isFinite, (0...604_800).contains(raw)
            else { return nil }
            return Int((raw * 1000).rounded())
        }
        guard var draft, let start = milliseconds(trimStart), let end = milliseconds(trimEnd) else {
            status = "Enter valid source times in seconds."
            return
        }
        draft.clips[clipIndex].start_ms = start
        draft.clips[clipIndex].end_ms = end
        do {
            try draft.validate()
            self.draft = draft
            loadClip()
            status = "Trim applied."
        } catch { status = error.localizedDescription }
    }

    private func reset() {
        clearPlayer()
        client?.close()
        if let directory { try? FileManager.default.removeItem(at: directory) }
        directory = nil
        client = nil
        draft = nil
        peer = nil
        sent = false
        status = ""
    }
}

struct EditableReturn: FileDocument {
    static let readableContentTypes: [UTType] = [.json]
    let data: Data

    init(data: Data) { self.data = data }

    init(configuration: ReadConfiguration) throws {
        guard let data = configuration.file.regularFileContents,
              data.count <= Timeline.maxJSONBytes else {
            throw CompanionError("Invalid or oversized editable return file.")
        }
        self.data = data
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}

struct QRScanner: UIViewControllerRepresentable {
    let result: (Result<String, Error>) -> Void

    func makeCoordinator() -> Coordinator { Coordinator(result) }

    func makeUIViewController(context: Context) -> DataScannerViewController {
        let scanner = DataScannerViewController(recognizedDataTypes: [.barcode(symbologies: [.qr])],
                                                qualityLevel: .balanced, isHighlightingEnabled: true)
        scanner.delegate = context.coordinator
        let coordinator = context.coordinator
        DispatchQueue.main.async {
            do { try scanner.startScanning() }
            catch { coordinator.finish(.failure(error)) }
        }
        return scanner
    }

    func updateUIViewController(_ controller: DataScannerViewController, context: Context) {}

    static func dismantleUIViewController(_ controller: DataScannerViewController, coordinator: Coordinator) {
        controller.stopScanning()
    }

    final class Coordinator: NSObject, DataScannerViewControllerDelegate {
        private var result: ((Result<String, Error>) -> Void)?
        init(_ result: @escaping (Result<String, Error>) -> Void) { self.result = result }

        func finish(_ outcome: Result<String, Error>) {
            let callback = result
            result = nil
            callback?(outcome)
        }

        func dataScanner(_ scanner: DataScannerViewController, didAdd addedItems: [RecognizedItem], allItems: [RecognizedItem]) {
            for item in addedItems {
                if case .barcode(let barcode) = item,
                   let text = barcode.payloadStringValue, text.hasPrefix("clipcaptionai://pair?") {
                    scanner.stopScanning()
                    finish(.success(text))
                    return
                }
            }
        }
    }
}
