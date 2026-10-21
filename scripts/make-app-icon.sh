#!/usr/bin/env bash
# Resizes a 1024 px icon PNG into the macOS AppIcon set of the app's asset catalog.
set -euo pipefail
SRC="$1"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SET="$ROOT/apps/macos/Weakbox/Assets.xcassets/AppIcon.appiconset"
mkdir -p "$SET"
images=""
for pt in 16 32 128 256 512; do
  for scale in 1 2; do
    px=$((pt * scale))
    name="icon_${pt}x${pt}@${scale}x.png"
    sips -z "$px" "$px" "$SRC" --out "$SET/$name" >/dev/null
    images+="    { \"filename\": \"$name\", \"idiom\": \"mac\", \"scale\": \"${scale}x\", \"size\": \"${pt}x${pt}\" },"$'\n'
  done
done
printf '{\n  "images": [\n%s  ],\n  "info": { "author": "xcode", "version": 1 }\n}\n' "${images%,$'\n'}"$'\n' > "$SET/Contents.json"
printf '{\n  "info": { "author": "xcode", "version": 1 }\n}\n' > "$SET/../Contents.json"
