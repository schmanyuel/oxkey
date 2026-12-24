# make install: build the Mac app and put it into /Applications. Free-team builds expire after
# 7 days; run it again then. The Rust core is only rebuilt when its inputs changed.
# OXKEY_AUTOFILL=1 adds the Password AutoFill extension (needs a paid Developer Program team).

XCFRAMEWORK := apps/macos/OxkeyKit/OxkeyCoreFFI.xcframework/Info.plist
PROJECT := apps/macos/Oxkey.xcodeproj/project.pbxproj
APP := target/xcode/Build/Products/Release/Oxkey.app
# CI replaces the flags to build ad-hoc signed, without a team (see .gitea/workflows/ci.yml).
XCODEBUILD_FLAGS ?= -allowProvisioningUpdates
XCODEBUILD = xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey $(XCODEBUILD_FLAGS)
# Ad-hoc signed, no Apple team and no Local.xcconfig needed. The app works, but the keychain
# access group is missing, so no Touch ID unlock and no browser pairing; no AutoFill either.
BASIC_FLAGS := CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY=- DEVELOPMENT_TEAM= CODE_SIGN_ENTITLEMENTS=

.PHONY: build install build-basic install-basic test extension notices push cron cron-setup wasm android android-install android-test website website-dev

# Regenerate THIRD_PARTY_NOTICES.md after changing Cargo.lock; fails on a license that is not allowed.
notices:
	scripts/third-party-notices.sh

build: $(XCFRAMEWORK) $(PROJECT)
	$(XCODEBUILD) -configuration Release -derivedDataPath target/xcode build
	mkdir -p dist/macos && rm -rf dist/macos/Oxkey.app && ditto $(APP) dist/macos/Oxkey.app

$(XCFRAMEWORK): $(shell find core/src uniffi-bindgen/src -type f) core/Cargo.toml Cargo.lock
	scripts/build-xcframework.sh

# XcodeGen also picks up added or removed Swift files. Runs every time, so switching
# OXKEY_AUTOFILL takes effect; XcodeGen leaves an unchanged project file alone.
.PHONY: $(PROJECT)
$(PROJECT):
	cd apps/macos && xcodegen -q

# Quits Oxkey normally, so unsaved changes are saved or asked about, and waits up to 30 s.
install: build
	@osascript -e 'if application "Oxkey" is running then tell application "Oxkey" to quit' 2>/dev/null || true
	@for i in $$(seq 60); do pgrep -xq Oxkey || break; sleep 0.5; done; \
	  if pgrep -xq Oxkey; then echo "Oxkey is still running; quit it and run make install again."; exit 1; fi
	rm -rf /Applications/Oxkey.app
	ditto $(APP) /Applications/Oxkey.app
	open /Applications/Oxkey.app

# Same as build / install, without an Apple team (see BASIC_FLAGS).
build-basic install-basic: XCODEBUILD_FLAGS = $(BASIC_FLAGS)
build-basic: build
install-basic: install

# Chromium: load dist/extension/chromium/ unpacked. Firefox: dist/extension/oxkey-firefox-<version>.zip
# (temporary add-on, or upload it for signing).
extension:
	rm -rf dist/extension target/extension
	mkdir -p dist/extension/chromium target/extension/firefox
	cp -R extension/src/. dist/extension/chromium/
	cp -R extension/src/. target/extension/firefox/
	cp extension/manifest.chromium.json dist/extension/chromium/manifest.json
	cp extension/manifest.firefox.json target/extension/firefox/manifest.json
	cd target/extension/firefox && zip -qr "$(CURDIR)/dist/extension/oxkey-firefox-$$(cat $(CURDIR)/VERSION).zip" .

# Static website into dist/website/ (English at /, German at /de/). No npm packages needed.
website:
	node website/build.mjs

# Preview on http://localhost:4321/, rebuilt on every change in website/.
website-dev:
	node website/serve.mjs

test: $(XCFRAMEWORK) $(PROJECT)
	test -d extension/node_modules || (cd extension && npm ci)
	cd extension && npm test
	node --test website/test/
	cargo test -p oxkey-core
	swift test --package-path apps/macos/OxkeyKit
	$(XCODEBUILD) -destination 'platform=macOS' -derivedDataPath target/xcode test

# make command for launchd
cron: build
	@osascript -e 'if application "Oxkey" is running then tell application "Oxkey" to quit' 2>/dev/null || true
	@for i in $$(seq 60); do pgrep -xq Oxkey || break; sleep 0.5; done; \
	  if pgrep -xq Oxkey; then echo "Oxkey is still running; quit it and run make install again."; exit 1; fi
	rm -rf /Applications/Oxkey.app
	ditto $(APP) /Applications/Oxkey.app

# Installs and loads the LaunchAgent that runs `make cron` every 5 days (skips if loaded; FORCE=1 reinstalls)
cron-setup:
	scripts/install-launchagent.sh

push:
	git push && git push github

# needs: cargo install wasm-bindgen-cli --version 0.2.129
wasm:
	cargo build -p oxkey-core-wasm --target wasm32-unknown-unknown --release
	wasm-bindgen --target nodejs --out-dir target/wasm target/wasm32-unknown-unknown/release/oxkey_core_wasm.wasm
	mkdir -p target/wasm && cargo run -q -p oxkey-core-wasm --example gen_realistic -- target/wasm/realistic.kdbx
	node --test core-wasm/tests

# Android debug APK (core via cargo-ndk, then Gradle). Needs the Android SDK, NDK and a JDK 17+.
android:
	scripts/build-android-core.sh
	cd apps/android && ./gradlew assembleDebug
	mkdir -p dist/android && cp apps/android/app/build/outputs/apk/debug/app-debug.apk dist/android/oxkey-$$(cat VERSION).apk

# Android tooling: Android Studio's JDK and the default SDK path. Override on the command line,
# e.g. `make android-install ANDROID_SERIAL=<adb serial>` when several devices are connected.
export JAVA_HOME ?= /Applications/Android Studio.app/Contents/jbr/Contents/Home
export ANDROID_HOME ?= $(HOME)/Library/Android/sdk

# Installs the debug build on the connected phone or emulator (run `make android` first after core changes).
android-install:
	cd apps/android && ./gradlew installDebug

# Device tests on the connected phone or emulator.
android-test:
	cd apps/android && ./gradlew connectedDebugAndroidTest
