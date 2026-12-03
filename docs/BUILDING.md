# Building Oxkey

## Requirements

- macOS 14 or later, Apple Silicon or Intel
- [Rust](https://rustup.rs) (stable) and both macOS targets:
  ```sh
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  ```
- Xcode (with command line tools), signed in with an Apple ID (Xcode > Settings > Accounts). A free personal team is enough. Touch ID needs a team-signed build for its keychain access group; put your own team ID in `apps/macos/Local.xcconfig` (gitignored) as `DEVELOPMENT_TEAM = ABCDE12345`. Free-team builds expire after 7 days, then build again. No Apple team at all: `make build-basic` / `make install-basic` sign ad-hoc (no Touch ID, browser pairing or AutoFill).
- [XcodeGen](https://github.com/yonaskolb/XcodeGen): `brew install xcodegen`
- Optional, for regenerating fixtures and the compatibility tests: `brew install --cask keepassxc`

## Build and install

From the repo root:

```sh
make install    # builds the app and copies it to /Applications
make test       # Rust, Swift package and app tests
```

`make build` only builds. The Rust core and the Xcode project are rebuilt only when their inputs changed. Free-team builds stop launching after 7 days; run `make install` again then.

The steps behind it, also from the repo root:

```sh
scripts/build-xcframework.sh          # Rust core -> OxkeyKit XCFramework + Swift bindings
(cd apps/macos && xcodegen)           # generates apps/macos/Oxkey.xcodeproj
open apps/macos/Oxkey.xcodeproj
```

Then run the `Oxkey` scheme in Xcode, or build from the command line (`-allowProvisioningUpdates` lets Xcode create the signing certificate and profile):

```sh
xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -configuration Release -derivedDataPath target/xcode -allowProvisioningUpdates build
```

The app lands in `target/xcode/Build/Products/Release/Oxkey.app`. The XCFramework and the generated Swift bindings are build output and are not committed, so run the script again after you change anything in `core/`.

## Windows and Linux

The desktop app is a Tauri 2 project in `apps/desktop` (frontend in `src/`, Rust in `src-tauri/`) that links `oxkey-core` directly. Node 22 and Rust are required on both systems.

**Linux.** Install the build dependencies (Debian and Ubuntu names):

```sh
sudo apt install build-essential pkg-config rpm libwebkit2gtk-4.1-dev libgtk-3-dev \
  libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev libssl-dev
```

Then build the packages:

```sh
cd apps/desktop
npm ci
npm run tauri build
```

`tauri.linux.conf.json` makes this build a `.deb` and a `.rpm` in `target/release/bundle/` and also builds `oxkey-native-host`, which the packages install next to the app in `/usr/bin`. Install with `sudo apt install ./target/release/bundle/deb/Oxkey_*.deb`. Browser pairing secrets go to the Secret Service, so a keyring (GNOME Keyring, KWallet) has to run.

On a Mac, `scripts/build-linux-packages.sh` builds the same packages in an Ubuntu container and writes them to `dist/linux/`. It builds for the host architecture; `PLATFORM=linux/amd64` gives x86_64 but runs emulated and slowly.

**Arch, CachyOS, Manjaro.** `cd packaging/arch && PKGDEST=../../dist/linux makepkg -sif` builds the app from this checkout and installs it with `pacman` (needs `rust`, `nodejs`, `npm`; runtime `webkit2gtk-4.1`, `gtk3`, `libayatana-appindicator`). For browser pairing a Secret Service provider (`gnome-keyring`, KWallet, KeePassXC) has to run. `scripts/test-arch-package.sh` builds the package in an Arch container (x86_64, emulated on Apple Silicon). The app writes the browser manifests itself when you switch on browser integration.

**Windows.** `npm run tauri build -- --bundles nsis --config src-tauri/tauri.installer.conf.json` in `apps/desktop` makes an unsigned per-user installer. On a Mac, `scripts/build-windows-installer.sh` cross-compiles it and copies it to `dist/windows/` (setup steps are at the top of the script).

**Tests.** `cargo test -p oxkey-desktop` after `npm run build` in `apps/desktop`, because the Tauri context embeds `apps/desktop/dist`.

## Android

The Android app in `apps/android` is a Gradle project (Jetpack Compose) around the same Rust core.

Requirements: Android Studio (it brings the SDK, a JDK and the emulator), the NDK (SDK Manager, "NDK (Side by side)"), and

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
```

```sh
make android                                   # core for 3 ABIs + Kotlin bindings, then the debug APK
scripts/build-android-core.sh                  # only the core and bindings
cd apps/android && ./gradlew testDebugUnitTest # JVM tests (group symbols, colours, browse logic)
cd apps/android && ./gradlew connectedDebugAndroidTest   # needs a device or emulator
```

Use the JDK from Android Studio (`JAVA_HOME=".../Android Studio.app/Contents/jbr/Contents/Home"`); the Gradle wrapper is checked in. The device tests read the core's fixtures (`core/tests/fixtures/`, password `weakbox-test`) as assets. The generated bindings (`app/src/main/kotlin/uniffi/`) and the `.so` files (`app/src/main/jniLibs/`) are gitignored. `core/uniffi.toml` renames the error field `message` to `detail` for Kotlin, because it clashes with `Throwable.message`. Saving back into a picked file goes through `FileSaver` (hash check, private backup in `filesDir/backups/`, read-back); the tests use plain file URIs. The app has no network permission and sets `FLAG_SECURE`, so screenshots and the recents thumbnail are blocked; to look at it, use the phone.

## Tests

From the repo root:

```sh
cargo test -p oxkey-core
swift test --package-path apps/macos/OxkeyKit
xcodebuild test -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -destination 'platform=macOS' -allowProvisioningUpdates
```

The last two need the XCFramework and the Xcode project from the Build step.

To also run the tests that check files against KeePassXC itself:

```sh
KEEPASSXC_CLI=/Applications/KeePassXC.app/Contents/MacOS/keepassxc-cli cargo test -p oxkey-core -- --include-ignored
```

The test databases are synthetic. See [`core/tests/fixtures/README.md`](core/tests/fixtures/README.md).

## Repository layout

```
core/                 Rust core (crate oxkey-core) and its tests and fixtures
uniffi-bindgen/       Binding generator used by the build script
scripts/              build-xcframework.sh, build-android-core.sh, make-app-icon.swift/.sh (renders every logo asset: AppIcon.icon layers, docs, extension, desktop, Android)
apps/macos/
  project.yml         XcodeGen spec for the app
  Oxkey/              SwiftUI app
  OxkeyKit/           Swift package around the XCFramework
  OxkeyTests/         App tests
apps/android/         Jetpack Compose app (Gradle)
docs/                 MVP spec and roadmap
```

**Results and versions.** Everything you install ends up in `dist/` (gitignored): `dist/extension/` (Chromium folder, Firefox zip), `dist/macos/`, `dist/linux/`, `dist/windows/`, `dist/android/`. `scripts/bump-version.sh` raises the last number of `VERSION` and writes it to all components; run it by hand before a build that should ship as a new version.
