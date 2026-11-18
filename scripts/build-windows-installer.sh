#!/bin/sh
# Cross-compiles the Windows installer (NSIS, unsigned) on a Mac.
# One-time setup: brew install nsis llvm; cargo install --locked cargo-xwin;
# rustup target add x86_64-pc-windows-msvc. Result: dist/windows/
set -eu
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/llvm/bin:/usr/local/opt/llvm/bin:$PATH"
T=x86_64-pc-windows-msvc
# lld-link embeds the manifest (build.rs) through `mt.exe`; llvm-mt does the same job.
SHIM=$(mktemp -d); trap 'rm -rf "$SHIM"' EXIT
for d in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
  [ -x "$d/llvm-mt" ] && ln -s "$d/llvm-mt" "$SHIM/mt.exe"
done
export PATH="$SHIM:$PATH"
cargo xwin build --release --target $T -p oxkey-native-host
cd apps/desktop
[ -d node_modules ] || npm ci
npm run tauri build -- --runner cargo-xwin --target $T --bundles nsis \
  --config "{\"bundle\":{\"resources\":{\"../../../target/$T/release/oxkey-native-host.exe\":\"oxkey-native-host.exe\"}}}"
mkdir -p ../../dist/windows
cp ../../target/$T/release/bundle/nsis/*.exe ../../dist/windows/
ls ../../dist/windows/
