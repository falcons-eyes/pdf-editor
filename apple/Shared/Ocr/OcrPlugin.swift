import Foundation

/// ocrPage (placeholder until the Vision port lands).
@MainActor final class OcrPlugin: BridgePlugin {
    func call(_ method: String, _ args: Args) async throws -> Any? {
        throw BridgeError("unavailable", "text recognition is not in this build yet")
    }
}
