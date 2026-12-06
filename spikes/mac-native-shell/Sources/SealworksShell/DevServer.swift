import Foundation

/// Runs the repo's `web/dev_server.py` as a child process with a fresh temporary home (PDFE_DEV_HOME),
/// so the page gets the dev server's stand-in `desktop` bridge and never touches the real app's data.
/// Spike only: the real app would bundle the page and talk to native code directly.
@MainActor
final class DevServer {
    static let forbiddenPorts: Set<UInt16> = [4321, 4343, 4386, 4391] // other sessions' servers: never use

    let repoRoot: URL
    let home: URL
    private(set) var port: UInt16 = 0
    private var process: Process?

    init() {
        if let env = ProcessInfo.processInfo.environment["SEALWORKS_REPO"] {
            repoRoot = URL(fileURLWithPath: env)
        } else {
            // <repo>/spikes/mac-native-shell/Sources/SealworksShell/DevServer.swift
            repoRoot = URL(fileURLWithPath: #filePath)
                .deletingLastPathComponent().deletingLastPathComponent()
                .deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        }
        home = FileManager.default.temporaryDirectory
            .appendingPathComponent("sealworks-shell-spike-\(UUID().uuidString.prefix(8))", isDirectory: true)
    }

    var documents: URL { home.appendingPathComponent("Documents", isDirectory: true) }

    func start() async throws -> URL {
        // a home like a real one: the page saves to ~/Downloads by default and offers ~/Desktop
        for d in ["Documents", "Downloads", "Desktop"] {
            try FileManager.default.createDirectory(at: home.appendingPathComponent(d, isDirectory: true), withIntermediateDirectories: true)
        }
        let wanted = UInt16(ProcessInfo.processInfo.environment["SPIKE_PORT"] ?? "") ?? 4561
        port = try firstFreePort(from: wanted)

        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        p.arguments = ["python3", repoRoot.appendingPathComponent("web/dev_server.py").path, String(port)]
        var env = ProcessInfo.processInfo.environment
        env["PDFE_DEV_HOME"] = home.path
        p.environment = env
        let log = home.appendingPathComponent("dev_server.log")
        FileManager.default.createFile(atPath: log.path, contents: nil)
        let fh = try FileHandle(forWritingTo: log)
        p.standardOutput = fh
        p.standardError = fh
        try p.run()
        process = p

        let url = URL(string: "http://localhost:\(port)/?desktop=1&standalone=1")!
        for _ in 0..<100 { // ~10 s
            if let (_, r) = try? await URLSession.shared.data(from: URL(string: "http://localhost:\(port)/")!),
               (r as? HTTPURLResponse)?.statusCode == 200 { return url }
            try await Task.sleep(for: .milliseconds(100))
        }
        throw NSError(domain: "DevServer", code: 1, userInfo: [NSLocalizedDescriptionKey: "dev_server.py did not answer on port \(port) (log: \(log.path))"])
    }

    func stop() {
        process?.terminate()
        process = nil
        try? FileManager.default.removeItem(at: home)
    }

    private func firstFreePort(from start: UInt16) throws -> UInt16 {
        var p = start
        while p < start + 40 {
            if !Self.forbiddenPorts.contains(p), isFree(p) { return p }
            p += 1
        }
        throw NSError(domain: "DevServer", code: 2, userInfo: [NSLocalizedDescriptionKey: "no free port near \(start)"])
    }

    private func isFree(_ port: UInt16) -> Bool {
        let fd = socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else { return false }
        defer { close(fd) }
        var addr = sockaddr_in()
        addr.sin_family = sa_family_t(AF_INET)
        addr.sin_port = port.bigEndian
        addr.sin_addr.s_addr = inet_addr("127.0.0.1")
        let r = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) { bind(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) }
        }
        return r == 0
    }
}
