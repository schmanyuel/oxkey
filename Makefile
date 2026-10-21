# make install: build the Mac app and put it into /Applications. Free-team builds expire after
# 7 days; run it again then. The Rust core and the Xcode project are only rebuilt when their
# inputs changed.

XCFRAMEWORK := apps/macos/OxkeyKit/OxkeyCoreFFI.xcframework/Info.plist
PROJECT := apps/macos/Oxkey.xcodeproj/project.pbxproj
APP := target/xcode/Build/Products/Release/Oxkey.app
XCODEBUILD := xcodebuild -project apps/macos/Oxkey.xcodeproj -scheme Oxkey -allowProvisioningUpdates

.PHONY: build install test

build: $(XCFRAMEWORK) $(PROJECT)
	$(XCODEBUILD) -configuration Release -derivedDataPath target/xcode build

$(XCFRAMEWORK): $(shell find core/src uniffi-bindgen/src -type f) core/Cargo.toml Cargo.lock
	scripts/build-xcframework.sh

# XcodeGen also picks up added or removed Swift files
$(PROJECT): apps/macos/project.yml $(wildcard apps/macos/Oxkey/*.swift apps/macos/OxkeyTests/*.swift)
	cd apps/macos && xcodegen -q

# Quits Oxkey normally, so unsaved changes are saved or asked about, and waits up to 30 s.
install: build
	@osascript -e 'if application "Oxkey" is running then tell application "Oxkey" to quit' 2>/dev/null || true
	@for i in $$(seq 60); do pgrep -xq Oxkey || break; sleep 0.5; done; \
	  if pgrep -xq Oxkey; then echo "Oxkey is still running; quit it and run make install again."; exit 1; fi
	rm -rf /Applications/Oxkey.app
	ditto $(APP) /Applications/Oxkey.app
	open /Applications/Oxkey.app

test: $(XCFRAMEWORK) $(PROJECT)
	cargo test -p oxkey-core
	swift test --package-path apps/macos/OxkeyKit
	$(XCODEBUILD) -destination 'platform=macOS' -derivedDataPath target/xcode test
