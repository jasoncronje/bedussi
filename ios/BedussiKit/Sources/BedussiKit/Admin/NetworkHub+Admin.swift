import Foundation

/// The admin routes of the real hub (docs/API.md, Routes and Updates).
extension NetworkHub: HubAdmin {
    public func logs(lines: Int = 300) async throws -> HubLogs {
        var request = request("v1/logs")
        request.url?.append(queryItems: [URLQueryItem(name: "lines", value: String(lines))])
        return try await get(request, missing: "logs; update the hub first")
    }

    public func storage() async throws -> HubStorage {
        try await get(request("v1/storage"), missing: "storage; update the hub first")
    }

    public func restart() async throws {
        let (data, status) = try await Self.perform(request("v1/restart", method: "POST"), session: session, trust: trust)
        if status == 404 { throw HubError.notFound("a restart; update the hub first") }
        try Self.check(status: status == 202 ? 200 : status, data: data)
    }

    public func devices() async throws -> HubDeviceList {
        try await get(request("v1/devices"), missing: "its devices")
    }

    public func removeDevice(id: String) async throws {
        let (data, status) = try await Self.perform(request("v1/devices/\(id)", method: "DELETE"), session: session, trust: trust)
        // Already gone counts as removed.
        if status == 404 { return }
        try Self.check(status: status, data: data)
    }

    public func exportDatabase() async throws -> URL {
        var request = request("v1/export")
        request.timeoutInterval = 300
        let (file, response): (URL, URLResponse)
        do {
            (file, response) = try await session.download(for: request)
        } catch {
            if trust.sawMismatch { throw HubError.untrusted }
            if Task.isCancelled { throw CancellationError() }
            throw HubError.unreachable(error.localizedDescription)
        }
        let status = (response as? HTTPURLResponse)?.statusCode ?? 0
        guard status == 200 else {
            let data = (try? Data(contentsOf: file)) ?? Data()
            try? FileManager.default.removeItem(at: file)
            try Self.check(status: status, data: data)
            throw HubError.unreachable("The hub answered \(status).")
        }
        // The hub names the file by Unix time; a local date reads better in Files.
        let name = "Bedussi \(Date.now.formatted(Date.ISO8601FormatStyle(timeZone: .current).year().month().day())).db"
        let folder = FileManager.default.temporaryDirectory.appending(path: "export", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        let target = folder.appending(path: name)
        try? FileManager.default.removeItem(at: target)
        try FileManager.default.moveItem(at: file, to: target)
        return target
    }

    public func updateStatus() async throws -> HubUpdateStatus {
        try await get(request("v1/update"), missing: "updates; update it from the Mac once")
    }

    public func setChannel(_ channel: ReleaseChannel) async throws -> HubUpdateStatus {
        var request = request("v1/update/channel", method: "POST")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONEncoder().encode(["channel": channel.rawValue])
        return try await get(request, missing: "updates; update it from the Mac once")
    }

    public func uploadPackage(_ binary: Data) async throws -> String {
        var request = request("v1/update/package", method: "PUT")
        request.setValue("application/octet-stream", forHTTPHeaderField: "Content-Type")
        request.timeoutInterval = 300
        let (data, response): (Data, URLResponse)
        do {
            (data, response) = try await session.upload(for: request, from: binary)
        } catch {
            if trust.sawMismatch { throw HubError.untrusted }
            if Task.isCancelled { throw CancellationError() }
            throw HubError.unreachable(error.localizedDescription)
        }
        try Self.check(status: (response as? HTTPURLResponse)?.statusCode ?? 0, data: data)
        guard let reply = try? JSONDecoder().decode(WirePackage.self, from: data) else {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
        return reply.sha256
    }

    public func install(manifest: Data) async throws {
        var request = request("v1/update/install", method: "POST")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = manifest
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        try Self.check(status: status == 202 ? 200 : status, data: data)
    }

    public func rollback() async throws {
        let (data, status) = try await Self.perform(request("v1/update/rollback", method: "POST"), session: session, trust: trust)
        try Self.check(status: status == 202 ? 200 : status, data: data)
    }

    private func get<T: Decodable>(_ request: URLRequest, missing: String) async throws -> T {
        let (data, status) = try await Self.perform(request, session: session, trust: trust)
        if status == 404 { throw HubError.notFound(missing) }
        try Self.check(status: status, data: data)
        do {
            return try HubJSON.decoder.decode(T.self, from: data)
        } catch {
            throw HubError.unreachable("The hub sent a reply this app doesn't understand.")
        }
    }
}

private struct WirePackage: Decodable {
    var sha256: String
}
