#!/usr/bin/env bash
# Builds the Rust core as a universal macOS XCFramework and generates the Swift bindings
# into apps/macos/WeakboxKit. Idempotent: old output is deleted first. Run from any cwd.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

PKG=apps/macos/WeakboxKit
OUT="$PKG/WeakboxCoreFFI.xcframework"
GEN="$PKG/Sources/WeakboxKit/Generated"
STAGE=target/xcframework
ARM=target/aarch64-apple-darwin/release
X86=target/x86_64-apple-darwin/release

rm -rf "$OUT" "$GEN" "$STAGE" target/swift
mkdir -p "$GEN" "$STAGE/headers" target/swift

cargo build -p weakbox-core --release --target aarch64-apple-darwin
cargo build -p weakbox-core --release --target x86_64-apple-darwin
cargo build -p uniffi-bindgen --release

lipo -create "$ARM/libweakbox_core.a" "$X86/libweakbox_core.a" -output "$STAGE/libweakbox_core.a"

# UniFFI 0.32 auto-detects a library as SOURCE; `--library` is deprecated and not needed.
target/release/uniffi-bindgen generate "$ARM/libweakbox_core.dylib" \
  --language swift --out-dir target/swift

cp target/swift/weakbox_core.swift "$GEN/"
cp target/swift/weakbox_coreFFI.h "$STAGE/headers/"
cp target/swift/weakbox_coreFFI.modulemap "$STAGE/headers/module.modulemap"

xcodebuild -create-xcframework -library "$STAGE/libweakbox_core.a" \
  -headers "$STAGE/headers" -output "$OUT"
