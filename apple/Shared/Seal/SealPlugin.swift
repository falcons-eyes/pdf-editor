import Foundation

/// The seal's storage and native key store (placeholder until the port of mobile's SealKeys.kt lands).
@MainActor final class SealPlugin: BridgePlugin {
    let store: URL
    weak var pickers: Pickers?
    init(store: URL, pickers: Pickers) { self.store = store; self.pickers = pickers }
    func call(_ method: String, _ args: Args) async throws -> Any? {
        throw BridgeError("EUNAVAILABLE", "the seal is not ready in this build")
    }
    func keyRoute(_ url: URL) async -> (status: Int, body: Data, type: String) {
        (404, Data("ENOENT: the seal is not ready in this build".utf8), "text/plain; charset=utf-8")
    }
}
