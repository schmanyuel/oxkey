# make install: build the Mac app and put it into /Applications. Free-team builds expire after
# 7 days; run it again then. The Rust core and the Xcode project are only rebuilt when their
# inputs changed.

XCFRAMEWORK := apps/macos/WeakboxKit/WeakboxCoreFFI.xcframework/Info.plist
PROJECT := apps/macos/Weakbox.xcodeproj/project.pbxproj
APP := target/xcode/Build/Products/Release/Weakbox.app
XCODEBUILD := xcodebuild -project apps/macos/Weakbox.xcodeproj -scheme Weakbox -allowProvisioningUpdates

.PHONY: build install test

build: $(XCFRAMEWORK) $(PROJECT)
	$(XCODEBUILD) -configuration Release -derivedDataPath target/xcode build

$(XCFRAMEWORK): $(shell find core/src uniffi-bindgen/src -type f) core/Cargo.toml Cargo.lock
	scripts/build-xcframework.sh

# XcodeGen also picks up added or removed Swift files
$(PROJECT): apps/macos/project.yml $(wildcard apps/macos/Weakbox/*.swift apps/macos/WeakboxTests/*.swift)
	cd apps/macos && xcodegen -q

# Quits Weakbox normally, so unsaved changes are saved or asked about, and waits up to 30 s.
install: build
	@osascript -e 'if application "Weakbox" is running then tell application "Weakbox" to quit' 2>/dev/null || true
	@for i in $$(seq 60); do pgrep -xq Weakbox || break; sleep 0.5; done; \
	  if pgrep -xq Weakbox; then echo "Weakbox is still running; quit it and run make install again."; exit 1; fi
	rm -rf /Applications/Weakbox.app
	ditto $(APP) /Applications/Weakbox.app
	open /Applications/Weakbox.app

test: $(XCFRAMEWORK) $(PROJECT)
	cargo test -p weakbox-core
	swift test --package-path apps/macos/WeakboxKit
	$(XCODEBUILD) -destination 'platform=macOS' -derivedDataPath target/xcode test
