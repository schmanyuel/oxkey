#!/bin/sh
# Regenerates the synthetic KDBX fixtures. Needs keepassxc-cli (the CLI only, never the GUI app)
# and cargo. All passwords are test-only; see README.md.
#
# keepassxc-cli 2.7 writes KDBX 3.1 only (db-create/import have no format option), and
# `import` crashes on Protected="True" values. So:
#   kdbx3.kdbx           = written by keepassxc-cli
#   kdbx4-*.kdbx         = kdbx3.kdbx converted by the keepass crate (examples/to_kdbx4.rs),
#                          PIN field protected; verified readable by keepassxc-cli below.
set -eu
cd "$(dirname "$0")"
K="${KEEPASSXC_CLI:-/Applications/KeePassXC.app/Contents/MacOS/keepassxc-cli}"
PW=weakbox-test
rm -f kdbx3.kdbx kdbx4-password.kdbx kdbx4-keyfile.kdbx garbage.kdbx test.keyx
TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT

# KDBX 3.1, password only. `import` creates a new database from the XML.
printf '%s\n%s\n' "$PW" "$PW" | "$K" import -q -p fixture.xml kdbx3.kdbx

# Key file: db-create writes a KeePass key file (v2 .keyx) if it does not exist yet.
printf '%s\n%s\n' "$PW" "$PW" | "$K" db-create -q -p -t 100 --set-key-file test.keyx "$TMP/unused.kdbx"
chmod 644 test.keyx

cargo run -q -p weakbox-core --example to_kdbx4 -- kdbx3.kdbx kdbx4-password.kdbx "$PW"
cargo run -q -p weakbox-core --example to_kdbx4 -- kdbx3.kdbx kdbx4-keyfile.kdbx "$PW" "$PWD/test.keyx"

# Not a database: the first 200 bytes of a real one.
head -c 200 kdbx4-password.kdbx > garbage.kdbx

# Cross-check: KeePassXC must be able to read what the keepass crate wrote.
echo "$PW" | "$K" ls -q kdbx4-password.kdbx >/dev/null
echo "$PW" | "$K" ls -q -k test.keyx kdbx4-keyfile.kdbx >/dev/null
chmod 644 ./*.kdbx
