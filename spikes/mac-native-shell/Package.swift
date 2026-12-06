// swift-tools-version: 6.2
// Throwaway spike: a native SwiftUI frame (Liquid Glass) around Sealworks' web page. Not production code.
import PackageDescription

let package = Package(
    name: "SealworksShell",
    platforms: [.macOS(.v26)],
    targets: [
        .executableTarget(name: "SealworksShell", path: "Sources/SealworksShell")
    ]
)
