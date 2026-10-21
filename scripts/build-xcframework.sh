#!/usr/bin/env bash
# Builds the Rust core as a universal macOS XCFramework and generates the Swift bindings
# into apps/macos/OxkeyKit. Idempotent: old output is deleted first. Run from any cwd.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

PKG=apps/macos/OxkeyKit
OUT="$PKG/OxkeyCoreFFI.xcframework"
GEN="$PKG/Sources/OxkeyKit/Generated"
STAGE=target/xcframework
ARM=target/aarch64-apple-darwin/release
X86=target/x86_64-apple-darwin/release

rm -rf "$OUT" "$GEN" "$STAGE" target/swift
mkdir -p "$GEN" "$STAGE/headers" target/swift

cargo build -p oxkey-core --release --target aarch64-apple-darwin
cargo build -p oxkey-core --release --target x86_64-apple-darwin
cargo build -p uniffi-bindgen --release

lipo -create "$ARM/liboxkey_core.a" "$X86/liboxkey_core.a" -output "$STAGE/liboxkey_core.a"

# UniFFI 0.32 auto-detects a library as SOURCE; `--library` is deprecated and not needed.
target/release/uniffi-bindgen generate "$ARM/liboxkey_core.dylib" \
  --language swift --out-dir target/swift

cp target/swift/oxkey_core.swift "$GEN/"
cp target/swift/oxkey_coreFFI.h "$STAGE/headers/"
cp target/swift/oxkey_coreFFI.modulemap "$STAGE/headers/module.modulemap"

xcodebuild -create-xcframework -library "$STAGE/liboxkey_core.a" \
  -headers "$STAGE/headers" -output "$OUT"
