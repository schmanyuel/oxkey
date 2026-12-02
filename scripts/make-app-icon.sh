#!/usr/bin/env bash
# Renders every Oxkey logo asset from scripts/make-app-icon.swift:
# - the mark layers of the Icon Composer icon (apps/macos/Oxkey/AppIcon.icon); its background
#   gradients (light and dark) live in icon.json, actool turns the .icon into the macOS 26
#   light/dark/tinted icon plus an AppIcon.icns for older macOS
# - docs (icon, avatar, the icon embedded in the README banners)
# - browser extension toolbar icons, Tauri desktop icons and logo, Android launcher and splash
# Needs macOS (swift, sips) and the desktop app's npm dependencies (Tauri CLI).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DRAW="$ROOT/scripts/make-app-icon.swift"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

draw() { swift "$DRAW" "$@"; }
# resize <src> <px> <dst>
resize() { sips -z "$2" "$2" "$1" --out "$3" >/dev/null; }

draw "$TMP/icon.png"
draw "$TMP/avatar.png" --avatar
draw "$TMP/tile.png" --tile
draw "$TMP/layer.png" --layer
draw "$TMP/layer-dark.png" --layer --dark

# macOS: Icon Composer layers
ASSETS="$ROOT/apps/macos/Oxkey/AppIcon.icon/Assets"
mkdir -p "$ASSETS"
cp "$TMP/layer.png" "$ASSETS/keyhole.png"
cp "$TMP/layer-dark.png" "$ASSETS/keyhole-dark.png"

# docs and README banners (both banners show the light icon at 160 pt, embedded at 256 px)
resize "$TMP/icon.png" 512 "$ROOT/docs/assets/icon.png"
cp "$TMP/avatar.png" "$ROOT/docs/assets/avatar.png"
resize "$TMP/icon.png" 256 "$TMP/banner-icon.png"
for banner in "$ROOT"/docs/assets/banner-*.svg; do
  ICON_B64="$(base64 < "$TMP/banner-icon.png" | tr -d '\n')" \
    perl -0pi -e 's/data:image\/png;base64,[A-Za-z0-9+\/=]+/data:image\/png;base64,$ENV{ICON_B64}/' "$banner"
done

# browser extension: the icon fills the toolbar slot, corners stay transparent
for px in 16 32 48 128; do resize "$TMP/tile.png" "$px" "$ROOT/extension/src/icons/oxkey-$px.png"; done

# Tauri desktop app: regenerate into a scratch directory, keep only the files the repo tracks
DESKTOP="$ROOT/apps/desktop"
(cd "$DESKTOP" && npx --no-install tauri icon "$TMP/icon.png" -o "$TMP/tauri" >/dev/null 2>&1)
for f in "$DESKTOP"/src-tauri/icons/*; do cp "$TMP/tauri/$(basename "$f")" "$f"; done
resize "$TMP/icon.png" 256 "$DESKTOP/src/assets/logo.png"

# Android: white mask for the adaptive icon (tinted in ic_launcher.xml), gradient mark for the splash
RES="$ROOT/apps/android/app/src/main/res/drawable-nodpi"
resize "$TMP/layer.png" 432 "$RES/ic_launcher_foreground.png"
resize "$TMP/layer-dark.png" 864 "$RES/ic_splash.png"
