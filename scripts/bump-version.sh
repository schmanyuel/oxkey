#!/bin/sh
# Raises the last number of VERSION by one (or sets VERSION to $1) and writes it to every
# shipped component: browser extension (Chromium + Firefox), desktop app, native host, macOS app,
# core crates, Arch package. Run once per change that should ship as a new build.
set -eu
cd "$(dirname "$0")/.."
old=$(cat VERSION)
new=${1:-$(echo "$old" | awk -F. '{printf "%d.%d.%d", $1, $2, $3 + 1}')}
echo "$new" > VERSION
python3 - "$old" "$new" <<'PY'
import re, sys
old, new = sys.argv[1:]
def sub(path, pattern, repl, count=1):
    s = open(path).read()
    t, n = re.subn(pattern, repl, s, count=count, flags=re.M)
    assert n, f"{path}: no match for {pattern}"
    open(path, "w").write(t)
V = r'\d+\.\d+\.\d+'
for p in ["extension/manifest.chromium.json", "extension/manifest.firefox.json", "extension/package.json",
          "apps/desktop/package.json", "apps/desktop/src-tauri/tauri.conf.json"]:
    sub(p, rf'("version": ")({V})(")', rf'\g<1>{new}\g<3>')
for p in ["extension/package-lock.json", "apps/desktop/package-lock.json"]:
    try:  # name and root package entry both carry the version
        sub(p, rf'("version": ")({V})(")', rf'\g<1>{new}\g<3>', count=2)
    except FileNotFoundError:
        pass
for p in ["core/Cargo.toml", "core-wasm/Cargo.toml", "apps/desktop/src-tauri/Cargo.toml", "apps/desktop/native-host/Cargo.toml"]:
    sub(p, rf'^version = "{V}"', f'version = "{new}"')
sub("packaging/arch/PKGBUILD", rf'^pkgver={V}', f'pkgver={new}')
sub("apps/macos/project.yml", rf'(MARKETING_VERSION: ")({V})(")', rf'\g<1>{new}\g<3>')
sub("apps/macos/project.yml", r'(CURRENT_PROJECT_VERSION: ")(\d+)(")', lambda m: f'{m[1]}{int(m[2]) + 1}{m[3]}')
PY
# keep Cargo.lock in step with the crate versions
cargo update --workspace --offline >/dev/null 2>&1 || cargo metadata --offline >/dev/null
echo "$old -> $new"
