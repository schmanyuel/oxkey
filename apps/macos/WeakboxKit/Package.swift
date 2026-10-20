// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "WeakboxKit",
    platforms: [.macOS(.v14)],
    products: [.library(name: "WeakboxKit", targets: ["WeakboxKit"])],
    targets: [
        // Built by scripts/build-xcframework.sh (gitignored).
        .binaryTarget(name: "WeakboxCoreFFI", path: "WeakboxCoreFFI.xcframework"),
        // Sources/WeakboxKit/Generated/weakbox_core.swift is produced by the same script.
        .target(name: "WeakboxKit", dependencies: ["WeakboxCoreFFI"]),
        .testTarget(name: "WeakboxKitTests", dependencies: ["WeakboxKit"]),
    ]
)
