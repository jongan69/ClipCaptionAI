import Foundation

struct CompanionError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}

struct Invitation {
    let endpoint: URL
    let host: String
    let port: Int
    let fingerprint: String
    let token: String

    init(_ text: String) throws {
        guard text.utf8.count <= 512,
              let components = URLComponents(string: text.trimmingCharacters(in: .whitespacesAndNewlines)),
              components.scheme == "clipcaptionai", components.host == "pair",
              components.path.isEmpty, components.user == nil, components.password == nil,
              components.port == nil, components.fragment == nil,
              let items = components.queryItems, items.count == 4
        else { throw CompanionError("Scan a ClipCaptionAI pairing QR.") }

        var fields: [String: String] = [:]
        for item in items {
            guard let value = item.value, fields.updateValue(value, forKey: item.name) == nil
            else { throw CompanionError("Invalid pairing invitation.") }
        }
        guard fields["v"] == "1", let address = fields["host"],
              let fingerprint = fields["cert"], Self.isDigest(fingerprint),
              let token = fields["token"], Self.isDigest(token)
        else { throw CompanionError("Unsupported pairing invitation.") }

        let parts = address.split(separator: ":", omittingEmptySubsequences: false)
        guard parts.count == 2, let port = Int(parts[1]), (1...65535).contains(port),
              String(port) == parts[1]
        else { throw CompanionError("Invalid desktop port.") }
        let host = String(parts[0])
        let octets = host.split(separator: ".", omittingEmptySubsequences: false)
        let numbers = octets.compactMap { part -> UInt8? in
            guard let n = UInt8(part), String(n) == part else { return nil }
            return n
        }
        guard numbers.count == 4, octets.count == 4,
              numbers[0] == 10 || (numbers[0] == 172 && (16...31).contains(numbers[1]))
                  || (numbers[0] == 192 && numbers[1] == 168) || numbers[0] == 127,
              let endpoint = URL(string: "https://\(host):\(port)")
        else { throw CompanionError("The desktop must use a private IPv4 address.") }
        self.endpoint = endpoint
        self.host = host
        self.port = port
        self.fingerprint = fingerprint
        self.token = token
    }

    static func isDigest(_ text: String) -> Bool {
        text.utf8.count == 64 && text.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }
}

struct Timeline: Codable {
    struct Clip: Codable {
        var label: String
        let role: String
        var start_ms: Int
        var end_ms: Int
    }
    struct Word: Codable {
        let id: Int
        var text: String
        let start_ms: Int
        let end_ms: Int
    }
    struct Proxy: Codable {
        let file: String
        let bytes: Int
        let sha256: String
        let source_start_ms: Int
        let source_end_ms: Int
    }

    static let maxJSONBytes = 8 * 1024 * 1024
    static let maxProxyBytes = 128 * 1024 * 1024
    static let maxBundleBytes = 256 * 1024 * 1024
    let version: Int
    let source_sha256: String
    let source_duration_ms: Int
    let base_revision: String
    var clips: [Clip]
    var words: [Word]
    let proxies: [Proxy]

    func proxyIndex(for clip: Clip) -> Int? {
        proxies.firstIndex { $0.source_start_ms <= clip.start_ms && $0.source_end_ms >= clip.end_ms }
    }

    func validate() throws {
        guard version == 1, (1...604_800_000).contains(source_duration_ms),
              Invitation.isDigest(source_sha256), Invitation.isDigest(base_revision),
              (1...200).contains(clips.count), clips.count == proxies.count,
              Set(words.map(\.id)).count == words.count
        else { throw CompanionError("Unsupported or incomplete Companion timeline.") }
        func range(_ start: Int, _ end: Int) -> Bool {
            start >= 0 && end > start && end <= source_duration_ms
        }
        for (index, item) in proxies.enumerated() {
            guard item.file == String(format: "clip-%03d.mp4", index + 1),
                  (1...Self.maxProxyBytes).contains(item.bytes), Invitation.isDigest(item.sha256),
                  range(item.source_start_ms, item.source_end_ms)
            else { throw CompanionError("Invalid preview entry.") }
        }
        guard proxies.reduce(0, { $0 + $1.bytes }) <= Self.maxBundleBytes else {
            throw CompanionError("These previews exceed the 256 MiB phone bundle limit.")
        }
        var duration = 0
        for clip in clips {
            guard range(clip.start_ms, clip.end_ms), proxyIndex(for: clip) != nil,
                  ["A-roll", "B-roll", "Clip"].contains(clip.role), Self.validText(clip.label)
            else { throw CompanionError("Keep each clip within its available preview.") }
            duration += clip.end_ms - clip.start_ms
        }
        guard duration <= 120_000 else { throw CompanionError("The timeline may be up to two minutes.") }
        guard words.allSatisfy({ $0.id >= 0 && range($0.start_ms, $0.end_ms) && Self.validText($0.text) })
        else { throw CompanionError("Invalid caption word or timing.") }
    }

    func encodedReturn() throws -> Data {
        try validate()
        let data = try JSONEncoder().encode(self)
        guard data.count <= Self.maxJSONBytes else {
            throw CompanionError("The edited timeline is too large.")
        }
        return data
    }

    static func validText(_ text: String) -> Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.utf8.count <= 256
            && !text.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) })
    }
}
