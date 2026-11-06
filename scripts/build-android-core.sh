#!/usr/bin/env bash
# Builds the Rust core for Android (cargo-ndk) and generates the Kotlin bindings into
# apps/android/app. Idempotent: old output is deleted first. Run from any cwd.
# Needs: rustup targets aarch64-linux-android, armv7-linux-androideabi, x86_64-linux-android,
# `cargo install cargo-ndk`, and the NDK (ANDROID_NDK_HOME, or the newest one under the SDK).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

APP=apps/android/app/src/main
JNI="$APP/jniLibs"
GEN="$APP/kotlin/uniffi"

if [ -z "${ANDROID_NDK_HOME:-}" ]; then
  SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}"
  ANDROID_NDK_HOME="$(ls -d "$SDK"/ndk/* 2>/dev/null | sort -V | tail -1)"
  [ -n "$ANDROID_NDK_HOME" ] || { echo "No Android NDK found; set ANDROID_NDK_HOME" >&2; exit 1; }
  export ANDROID_NDK_HOME
fi

rm -rf "$JNI" "$GEN"
mkdir -p "$JNI"

cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o "$JNI" build -p oxkey-core --release

# Bindings come from a host build of the same library (UniFFI 0.32 auto-detects a library).
cargo build -p oxkey-core -p uniffi-bindgen --release
case "$(uname -s)" in
  Darwin) HOSTLIB=target/release/liboxkey_core.dylib ;;
  *) HOSTLIB=target/release/liboxkey_core.so ;;
esac
target/release/uniffi-bindgen generate "$HOSTLIB" --language kotlin --no-format --out-dir "$APP/kotlin"
