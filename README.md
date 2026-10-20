# Weakbox

> Reverse Engineer Strongbox, a Mac and iPhone Client for KeepassXC. 

For this project, the target is a Mac app, which is designwise leaned on Strongbox and Apples Premium, minimal, but not too minimal, Design.
An Android App, as well as a Browser extension are also in the project scope.

## Build (macOS app)

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin   # once
scripts/build-xcframework.sh        # Rust core -> WeakboxKit xcframework + Swift bindings
brew install xcodegen
cd apps/macos && xcodegen           # generates Weakbox.xcodeproj
open Weakbox.xcodeproj
```

## Tests

From the repo root:

```sh
cargo test -p weakbox-core
swift test --package-path apps/macos/WeakboxKit
xcodebuild test -project apps/macos/Weakbox.xcodeproj -scheme Weakbox -destination 'platform=macOS'
```

See the [MVP spec](docs/specs/2026-10-20-weakbox-mvp.md) and the [roadmap](docs/ROADMAP.md).
