#!/usr/bin/env bash
# Builds the Linux .deb and .rpm in an Ubuntu 24.04 container (Docker), e.g. on a Mac.
# The container works on a copy, so node_modules and target/ of the checkout stay untouched.
# Output: dist-linux/. Default is the host's architecture; for x86_64 on Apple Silicon run
#   PLATFORM=linux/amd64 scripts/build-linux-packages.sh   (emulated, slow)
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist-linux
docker run --rm ${PLATFORM:+--platform "$PLATFORM"} \
  -v "$PWD":/src:ro -v "$PWD/dist-linux":/out ubuntu:24.04 bash -c '
set -e
export DEBIAN_FRONTEND=noninteractive
apt-get update -q && apt-get install -y -q curl ca-certificates build-essential git rsync pkg-config rpm \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev libssl-dev
curl -fsSL https://deb.nodesource.com/setup_22.x | bash - && apt-get install -y -q nodejs
curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal && . ~/.cargo/env
mkdir /work && rsync -a --exclude node_modules --exclude target --exclude .git --exclude dist-linux /src/ /work/
cd /work/apps/desktop && npm ci && npm run tauri build
cp /work/target/release/bundle/deb/*.deb /work/target/release/bundle/rpm/*.rpm /out/'
ls -l dist-linux
