#!/usr/bin/env bash
# Writes THIRD_PARTY_NOTICES.md: license texts of the Rust crates that are linked into the Mac
# app, the MPL-2.0 source pointer for UniFFI and the credit for the EFF wordlist. Fails when a
# linked crate has no license file or a license outside the allow-list (see CLAUDE.md), so run it
# (make notices) after every Cargo.lock change. Run from any cwd; needs cargo and python3.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

cargo fetch --locked --quiet
mkdir -p target
# --no-dedupe --prefix depth: the script drops everything below a proc macro, whose dependencies
# are built for the machine running cargo and would make the output differ between Mac and Linux.
{
  for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo tree --locked -p oxkey-core -e normal --no-dedupe --prefix depth --target "$target" -f '{p}'
  done
} > target/linked-crates.txt
cargo metadata --format-version 1 --locked > target/cargo-metadata.json

python3 -I - target/linked-crates.txt target/cargo-metadata.json THIRD_PARTY_NOTICES.md <<'PY'
import json, re, sys
from collections import defaultdict
from pathlib import Path

linked_file, metadata_file, out_file = sys.argv[1:]
ALLOWED = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "Unicode-3.0", "MPL-2.0"}
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense)", re.IGNORECASE)

def chosen_licenses(expr):
    """The allowed licenses that satisfy an SPDX expression (OR picks one side, preferring MIT;
    AND needs both; WITH exceptions are ignored), or None if no allowed choice exists."""
    tokens = re.findall(r"\(|\)|[^\s()/]+|/", expr)
    pos = 0

    def peek():
        return tokens[pos] if pos < len(tokens) else None

    def take():
        nonlocal pos
        pos += 1
        return tokens[pos - 1]

    def parse_or():
        options = [parse_and()]
        while peek() in ("OR", "/"):
            take()
            options.append(parse_and())
        options = [o for o in options if o is not None]
        return next((o for o in options if "MIT" in o), options[0] if options else None)

    def parse_and():
        parts = [parse_atom()]
        while peek() == "AND":
            take()
            parts.append(parse_atom())
        return None if None in parts else set().union(*parts)

    def parse_atom():
        if peek() == "(":
            take()
            inner = parse_or()
            take()  # ")"
            return inner
        name = take()
        if peek() == "WITH":
            take()
            take()
        return {name} if name in ALLOWED else None

    return parse_or()

def allowed(expr):
    return chosen_licenses(expr) is not None

def allowed_ids(expr):
    return chosen_licenses(expr)

MIT_TEXT = """MIT License

Copyright (c) {authors}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""

def standard_text(p):
    """For a package that ships no license file: the standard MIT text with the authors from its
    Cargo.toml, or for another license a pointer to the SPDX text."""
    if allowed_ids(p["license"]) & {"MIT"}:
        authors = ", ".join(a.split("<")[0].strip() for a in p["authors"]) or p["name"] + " authors"
        return "(the package ships no license file; standard text)\n\n" + MIT_TEXT.format(authors=authors)
    spdx = sorted(allowed_ids(p["license"]))[0]
    return (f"(the package ships no license file) {p['name']} is licensed under {spdx}; the text is at "
            f"https://spdx.org/licenses/{spdx}.html. Source: {p.get('repository')}")

packages = {(p["name"], p["version"]): p for p in json.load(open(metadata_file))["packages"]}
found = {}
skip_below = None  # depth of the proc macro whose subtree is being skipped
for line in open(linked_file):
    m = re.match(r"(\d+)(\S+) v(\S+)(.*)", line)
    if not m:
        continue
    depth = int(m.group(1))
    if skip_below is not None:
        if depth > skip_below:
            continue
        skip_below = None
    # proc macros run at build time and are not part of the app, nor are their dependencies
    if "(proc-macro)" in m.group(4):
        skip_below = depth
        continue
    package = packages[(m.group(2), m.group(3))]
    if package["source"]:  # workspace members have no source
        found[(package["name"], package["version"])] = package
linked = [found[k] for k in sorted(found)]

problems = []
groups = defaultdict(list)  # license texts -> crates sharing them
for p in linked:
    if not allowed(p.get("license") or ""):
        problems.append(f"{p['name']} {p['version']}: license {p.get('license')!r} is not allowed")
        continue
    files = sorted(f for f in Path(p["manifest_path"]).parent.iterdir()
                   if f.is_file() and LICENSE_FILE.match(f.name))
    if files:
        texts = tuple(f.read_text(encoding="utf-8", errors="replace").strip() for f in files)
    else:
        texts = (standard_text(p),)
    groups[texts].append(p)
if problems:
    sys.exit("third-party-notices: " + "\n".join(problems))

mpl = [p for p in linked if "MPL-2.0" in (p.get("license") or "")]
out = [
    "# Third-party notices",
    "",
    "Oxkey is GPL-3.0-licensed (see LICENSE). The Mac app contains the following third-party",
    "software and data. Generated by `scripts/third-party-notices.sh` (`make notices`); do not",
    "edit by hand.",
    "",
    "## Mozilla Public License 2.0 (UniFFI)",
    "",
    "The Swift bindings talk to the Rust core through UniFFI, used unmodified: "
    + ", ".join(f"{p['name']} {p['version']}" for p in mpl) + ".",
    "Its source code is available at " + (mpl[0].get("repository") or "https://github.com/mozilla/uniffi-rs")
    + ". The license text is at https://www.mozilla.org/MPL/2.0/.",
    "",
    "## EFF large wordlist",
    "",
    "The passphrase generator uses the EFF large wordlist, copyright Electronic Frontier Foundation,",
    "licensed under CC BY 3.0 US (https://creativecommons.org/licenses/by/3.0/us/), from",
    "https://www.eff.org/dice. It is embedded unmodified.",
    "",
    f"## Rust crates ({len(linked)})",
    "",
]
for texts, crates in sorted(groups.items(), key=lambda kv: kv[1][0]["name"]):
    out.append("### " + ", ".join(f"{p['name']} {p['version']}" for p in crates))
    out.append("")
    out.append("License: " + " / ".join(sorted({p["license"] for p in crates})))
    out.append("")
    for text in texts:
        out += ["```", text, "```", ""]
Path(out_file).write_text("\n".join(out), encoding="utf-8")
print(f"{out_file}: {len(linked)} crates, {len(groups)} license text groups")
PY
