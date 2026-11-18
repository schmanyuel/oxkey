#!/usr/bin/env bash
# Builds packaging/arch/PKGBUILD in an Arch container (CachyOS is Arch-based). x86_64 only, so
# emulated and slow on Apple Silicon. Output: dist/linux/*.pkg.tar.zst
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p dist/linux
docker run --rm --platform linux/amd64 -v "$PWD":/src:ro -v "$PWD/dist/linux":/out archlinux bash -c '
set -e
pacman --disable-sandbox -Syu --noconfirm --needed base-devel git rsync rust nodejs npm webkit2gtk-4.1 gtk3 libayatana-appindicator
useradd -m builder
mkdir -p /work && rsync -a --exclude node_modules --exclude target --exclude .git --exclude dist/linux /src/ /work/
chown -R builder /work
su builder -c "cd /work/packaging/arch && makepkg -f --noconfirm"
cp /work/packaging/arch/*.pkg.tar.zst /out/'
ls -l dist/linux
