#!/usr/bin/env bash
# Redraws the keyhole layers of the Icon Composer icon (apps/macos/Weakbox/AppIcon.icon). The
# background gradients (light and dark) live in its icon.json. actool turns the .icon into the
# macOS 26 light/dark/tinted icon plus an AppIcon.icns for older macOS.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ASSETS="$ROOT/apps/macos/Weakbox/AppIcon.icon/Assets"
mkdir -p "$ASSETS"
swift "$ROOT/scripts/make-app-icon.swift" "$ASSETS/keyhole.png" --layer
swift "$ROOT/scripts/make-app-icon.swift" "$ASSETS/keyhole-dark.png" --layer --dark
