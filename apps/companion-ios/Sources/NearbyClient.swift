import CryptoKit
import Foundation
import Security

final class NearbyClient: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private let invitation: Invitation
    private var connection: URLSession?

    init(_ invitation: Invitation) { self.invitation = invitation }

    // Client lifecycle methods are called by the main-actor editor.
    @MainActor private func session() -> URLSession {
        if let connection { return connection }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        configuration.httpShouldSetCookies = false
        configuration.timeoutIntervalForRequest = 20
        configuration.timeoutIntervalForResource = 120
        configuration.urlCache = nil
        configuration.connectionProxyDictionary = [:]
        configuration.allowsCellularAccess = false
        let session = URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
        connection = session
        return session
    }

    @MainActor func close() {
        connection?.invalidateAndCancel()
        connection = nil
    }

    private func request(_ path: String) -> URLRequest {
        var request = URLRequest(url: path.split(separator: "/").reduce(invitation.endpoint) { $0.appendingPathComponent(String($1)) })
        request.setValue("Bearer \(invitation.token)", forHTTPHeaderField: "Authorization")
        return request
    }

    @MainActor func receive(into directory: URL) async throws -> Timeline {
        let (manifest, response) = try await session().download(for: request("timeline"))
        defer { try? FileManager.default.removeItem(at: manifest) }
        try requireStatus(response, 200)
        let size = try manifest.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
        guard (1...Timeline.maxJSONBytes).contains(size) else { throw CompanionError("Timeline is too large.") }
        let timeline = try JSONDecoder().decode(Timeline.self, from: Data(contentsOf: manifest))
        try timeline.validate()
        for (index, proxy) in timeline.proxies.enumerated() {
            try Task.checkCancellation()
            let (temporary, response) = try await session().download(for: request("proxy/" + String(index + 1)))
            defer { try? FileManager.default.removeItem(at: temporary) }
            try requireStatus(response, 200)
            try await Task.detached(priority: .utility) {
                let size = try temporary.resourceValues(forKeys: [.fileSizeKey]).fileSize
                guard size == proxy.bytes, try Self.digest(temporary) == proxy.sha256 else {
                    throw CompanionError("A preview failed its size or checksum check.")
                }
                try FileManager.default.moveItem(at: temporary, to: directory.appendingPathComponent(proxy.file))
            }.value
        }
        return timeline
    }

    @MainActor func send(_ timeline: Timeline) async throws {
        try timeline.validate()
        var request = request("return")
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let json = try JSONEncoder().encode(timeline)
        guard json.count <= Timeline.maxJSONBytes else { throw CompanionError("The edited timeline is too large.") }
        request.httpBody = json
        let (_, response) = try await session().data(for: request)
        try requireStatus(response, 204)
    }

    private func requireStatus(_ response: URLResponse, _ expected: Int) throws {
        guard (response as? HTTPURLResponse)?.statusCode == expected else {
            throw CompanionError("The desktop could not accept this request. Check the Companion session.")
        }
    }

    private static func digest(_ url: URL) throws -> String {
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        var hash = SHA256()
        while let data = try file.read(upToCount: 64 * 1024), !data.isEmpty { hash.update(data: data) }
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge,
                    completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        let space = challenge.protectionSpace
        guard space.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              space.host == invitation.host, space.port == invitation.port, let trust = space.serverTrust,
              let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate],
              let leaf = chain.first
        else { completionHandler(.cancelAuthenticationChallenge, nil); return }
        let hash = SHA256.hash(data: SecCertificateCopyData(leaf) as Data)
            .map { String(format: "%02x", $0) }.joined()
        guard hash == invitation.fingerprint else {
            completionHandler(.cancelAuthenticationChallenge, nil)
            return
        }
        completionHandler(.useCredential, URLCredential(trust: trust))
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
                    newRequest request: URLRequest, completionHandler: @escaping (URLRequest?) -> Void) {
        completionHandler(nil)
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {}

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64,
                    totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        let path = downloadTask.originalRequest?.url?.path ?? ""
        let limit = Int64(path.hasPrefix("/proxy/") ? Timeline.maxProxyBytes : Timeline.maxJSONBytes)
        if totalBytesWritten > limit || totalBytesExpectedToWrite > limit { downloadTask.cancel() }
    }
}
