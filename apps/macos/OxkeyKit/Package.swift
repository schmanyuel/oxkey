// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "OxkeyKit",
    platforms: [.macOS(.v14)],
    products: [.library(name: "OxkeyKit", targets: ["OxkeyKit"])],
    targets: [
        // Built by scripts/build-xcframework.sh (gitignored).
        .binaryTarget(name: "OxkeyCoreFFI", path: "OxkeyCoreFFI.xcframework"),
        // Sources/OxkeyKit/Generated/oxkey_core.swift is produced by the same script.
        .target(name: "OxkeyKit", dependencies: ["OxkeyCoreFFI"]),
        .testTarget(name: "OxkeyKitTests", dependencies: ["OxkeyKit"]),
    ]
)
