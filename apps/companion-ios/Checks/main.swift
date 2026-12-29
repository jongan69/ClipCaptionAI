import Foundation

let fingerprint = String(repeating: "a", count: 64)
let token = String(repeating: "b", count: 64)
let invite = try Invitation("clipcaptionai://pair?v=1&host=192.168.1.8:55221&cert=\(fingerprint)&token=\(token)")
precondition(invite.host == "192.168.1.8" && invite.port == 55221)
precondition(invite.fingerprint == fingerprint && invite.token == token)
for host in ["8.8.8.8", "127.00.0.1", "192.168.1.8.example", "192.168.1.8@localhost"] {
    precondition((try? Invitation("clipcaptionai://pair?v=1&host=\(host):55221&cert=\(fingerprint)&token=\(token)")) == nil)
}
precondition((try? Invitation("clipcaptionai://pair?v=1&host=192.168.1.8:55221&cert=\(fingerprint)&cert=\(fingerprint)")) == nil)

let proxies = [
    Timeline.Proxy(file: "clip-001.mp4", bytes: 1024, sha256: fingerprint, source_start_ms: 0, source_end_ms: 60001),
    Timeline.Proxy(file: "clip-002.mp4", bytes: 2048, sha256: fingerprint, source_start_ms: 61000, source_end_ms: 121000),
]
var timeline = Timeline(version: 1, source_sha256: fingerprint, source_duration_ms: 122000,
                        base_revision: token, clips: [
    .init(label: "First", role: "Clip", start_ms: 0, end_ms: 60000),
    .init(label: "Second", role: "Clip", start_ms: 61000, end_ms: 121000),
], words: [.init(id: 0, text: "Caption", start_ms: 100, end_ms: 900)], proxies: proxies)
try timeline.validate()
timeline.clips[0].end_ms = 60001
do {
    try timeline.validate()
    preconditionFailure("Expected a timeline longer than two minutes to fail")
} catch let error as CompanionError {
    precondition(error.errorDescription == "The timeline may be up to two minutes.")
}
timeline.clips[0].end_ms = 59950
timeline.clips.swapAt(0, 1)
timeline.words[0].text = "Edited"
try timeline.validate()
let returned = try JSONDecoder().decode(Timeline.self, from: JSONEncoder().encode(timeline))
try returned.validate()
precondition(returned.clips[0].label == "Second" && returned.words[0].text == "Edited")
print("Companion invitation and timeline checks passed")
