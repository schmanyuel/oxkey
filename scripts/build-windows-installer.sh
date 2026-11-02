#!/bin/sh
# Cross-compiles the Windows installer (NSIS, unsigned) on a Mac.
# One-time setup: brew install nsis llvm; cargo install --locked cargo-xwin;
# rustup target add x86_64-pc-windows-msvc. Result: target/x86_64-pc-windows-msvc/release/bundle/nsis/
set -eu
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/llvm/bin:/usr/local/opt/llvm/bin:$PATH"
T=x86_64-pc-windows-msvc
cargo xwin build --release --target $T -p oxkey-native-host
cd apps/desktop
[ -d node_modules ] || npm ci
npm run tauri build -- --runner cargo-xwin --target $T --bundles nsis \
  --config "{\"bundle\":{\"resources\":{\"../../../target/$T/release/oxkey-native-host.exe\":\"oxkey-native-host.exe\"}}}"
ls ../../target/$T/release/bundle/nsis/
