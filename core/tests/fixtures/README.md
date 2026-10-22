# Test fixtures

All fixtures are synthetic. There is no real data in them. Do not open them with anything
that saves in place; tests copy to a temp dir before writing.

Test password for every database: `weakbox-test`.

| File | Format | Credentials | Notes |
|---|---|---|---|
| `kdbx3.kdbx` | KDBX 3.1 (AES-KDF), written by `keepassxc-cli` 2.7.12 | password | |
| `kdbx4-password.kdbx` | KDBX 4 (Argon2d, 1 MiB / 50 rounds) | password | |
| `kdbx4-keyfile.kdbx` | KDBX 4 | password + `test.keyx` | |
| `kdbx40-keepassxc.kdbx` | KDBX 4.0 (header minor 0), written by `keepassxc-cli` 2.7.12 | password | same content plus CustomData on the Banking group and the Bank Login entry (`GroupKey`, `EntryKey`); `keepassxc-cli import` writes 4.0 instead of 3.1 as soon as the XML has group/entry CustomData |
| `test.keyx` | KeePass XML key file v2 | n/a | made by `keepassxc-cli db-create --set-key-file` |
| `garbage.kdbx` | first 200 bytes of `kdbx4-password.kdbx` | n/a | truncated, must be `InvalidFile` |
| `fixture.xml` | KeePass 2 XML source | n/a | synthetic, input for `make-fixtures.sh` |
| `1pux/export.data`, `1pux/export.attributes` | 1Password 1PUX export contents (JSON) | n/a | synthetic: 5 items in vault Personal (Login, Credit Card, Identity, Database, archived Secure Note); input for `sample.1pux` |
| `sample.1pux` | zip of the two files above | n/a | built with `zip -X` by `make-fixtures.sh`; tests read the committed file |

## Content (identical in all databases)

```
Root                       (entry: Root Note, id ...0014)
├── Email                  (Work Mail ...0010, "Ünïcødé 🔑" ...0011)
└── Banking                (Bank Login ...0012)
    └── Cards              (Visa ...0013)
```

5 entries, 4 groups. IDs are `00000000-0000-0000-0000-0000000000NN`.

- `Bank Login`: password `bank-pass-3`, custom fields `PIN` = `4242` (protected in the KDBX4
  files, plain in `kdbx3.kdbx`) and `Account` = `DE00 0000 0000 0000 0000 00` (plain), attachment
  `note.txt`, a custom icon (1x1 PNG), 2 history items.
- `Ünïcødé 🔑`: username `ünï`, password `pässwörd-🔑`.

## Regenerating

`./make-fixtures.sh` (needs `keepassxc-cli` from KeePassXC, never the GUI, and cargo).

Why it is not just `keepassxc-cli`: version 2.7.12 writes KDBX 3.1 (or 4.0 when the XML has CustomData; `db-create` and
`import` have no format option), and `import` segfaults on `Protected="True"` values. So
`kdbx3.kdbx` is written by the CLI, and the KDBX4 files are produced from it by the `keepass`
crate (`core/examples/to_kdbx4.rs`: Argon2 KDF, protects `PIN`). The script then checks that
`keepassxc-cli` can read both KDBX4 files, so the keepass crate's KDBX4 writer is cross-checked
against KeePassXC.

`kdbx40-keepassxc.kdbx` is the one KDBX4 file written by KeePassXC itself. It is KDBX 4.0, which
the keepass crate cannot write (it writes 4.1 only), so Oxkey bumps 4.0 to 4.1 when it opens a
file. The script builds its XML from `fixture.xml` with two `sed` insertions and checks the header.

Note: re-running `make-fixtures.sh` produces new random keys/salts, so every fixture file changes
bytes. Do not commit regenerated copies of the existing fixtures unless you mean to.
