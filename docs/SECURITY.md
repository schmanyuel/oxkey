# Encryption and security

How Oxkey protects a database file, what it does not protect against, and how the settings compare with KeePassXC. Oxkey does not implement the cryptography itself. The `keepass` crate reads and writes the KDBX format, and `core/` picks the settings.

## The short version

- A database is a KDBX 4 file encrypted with AES-256. Password fields get a second layer, ChaCha20.
- The AES key is not stored anywhere. It is derived from your master password (and key file, if any) every time you unlock.
- That derivation uses Argon2id with 64 MiB of memory and 4 lanes. When it creates a database, Oxkey times your machine and picks the iteration count that makes one unlock take about one second. You can choose another unlock time per database in Encryption.
- Nobody breaks AES-256. An attacker with your file has to guess your master password, and Argon2id makes each guess expensive. Your password is the weak point, not the cipher.

## From password to plaintext

This is what happens on unlock, in order.

1. **Composite key.** SHA-256 of the password, combined with the hash of the key file if you use one.
2. **Key derivation.** The composite key and a random salt from the file header go into Argon2id. The result is 32 bytes.
3. **Master key.** SHA-256 over the `master_seed` from the header and the 32 bytes from step 2. This is the AES-256 key.
4. **Password check.** An HMAC key is derived from the same inputs and checked against the header HMAC. A wrong password fails here, before anything is decrypted. Every data block carries its own HMAC, so a modified file is rejected too.
5. **Decrypt.** AES-256-CBC with the master key and the IV from the header.
6. **Unpack.** GZip, then XML. The XML holds your groups and entries.
7. **Protected fields.** Password fields inside the XML are encrypted again with ChaCha20 and only decrypted when you show or copy them.

Salt, seeds, IV and KDF parameters sit in the header in the clear. An attacker needs them to test a guess, and they reveal nothing about the password.

## What Argon2id does with the 64 MiB

The memory holds none of your data. It is a work buffer filled with pseudorandom values and thrown away afterwards.

Argon2id splits the buffer into 65,536 blocks of 1 KiB, spread over 4 lanes. The first blocks come from a hash of the password, salt and parameters. Every later block is computed from the block before it and a second block somewhere earlier in the buffer. In the first half of the first pass, the position decides which one. After that, the data does. Each iteration passes over the whole buffer. At the end the lanes are combined and hashed to 32 bytes.

Each block depends on earlier ones in an order the attacker cannot predict, so the whole buffer has to stay in RAM. A graphics card with 16 GB can run about 250 guesses at once at 64 MiB, not thousands. Memory is the main defense against GPU and ASIC cracking. Iterations only add time.

| Parameter | Oxkey | What it does |
|---|---|---|
| Memory | 64 MiB | RAM per guess. Strongest effect against parallel cracking. |
| Iterations | measured, 10 to 200 | Passes over the buffer. Cost grows linearly. |
| Parallelism | 4 | Lanes, computed on up to 4 threads. |
| Variant | Argon2id | Data-independent in the first half of pass one, data-dependent after. Combines the side-channel resistance of Argon2i with the GPU resistance of Argon2d. |

### The benchmark

When you create a database, Oxkey runs Argon2id twice with the real memory and lane settings, once with 1 iteration and once with 5. The difference gives the time per iteration. A single run would undershoot because it also counts setup work (allocating 64 MiB, starting threads). Oxkey then sets iterations to the target time (1 s) divided by the time per iteration, limited to 10 to 200.

- The floor of 10 keeps a very fast machine from ending up with a weak KDF.
- The ceiling of 200 keeps a database created on a very fast machine usable on a slow one, such as a phone.
- If the benchmark fails, Oxkey uses the floor.
- The count is fixed when the database is created. A database made on a fast Mac takes longer to unlock on an older one.

Saving runs the KDF again, so each save takes about as long as an unlock. Auto-save works on a snapshot, so you can keep editing meanwhile.

## Comparison with KeePassXC

| | Oxkey | KeePassXC |
|---|---|---|
| Format | KDBX 4 (reads 3.1) | KDBX 4 (reads 3.1) |
| Outer cipher | AES-256 | AES-256 by default, ChaCha20 and Twofish selectable |
| KDF | Argon2id | Argon2d or Argon2id, AES-KDF for old files |
| Memory | 64 MiB | adjustable |
| Iterations | measured for about 1 s, adjustable | measured for about 1 s by default, adjustable |
| Change settings later | yes (File > Encryption) | yes |

Each opens the other's files. Oxkey keeps the cipher and KDF of any file it opens, so a KeePassXC database stays at its own settings. A KDBX 3.1 file stays 3.1 until you accept the upgrade to 4.

On similar hardware the cost per guess is about the same.

## What this protects against

- **Someone gets the file** (stolen laptop, leaked cloud backup, a sync server). They need your master password and key file. With a long random password, guessing is out of reach. With a short or common one, the KDF only slows them down.
- **Someone edits the file.** HMACs on the header and every block detect it.

## What it does not protect against

- **A weak master password.** No KDF setting fixes this. Use a long passphrase, and add a key file if you can store it separately.
- **Malware on your Mac while the database is unlocked.** Decrypted data lives in memory.
- **A keylogger while you type the master password.**
- **The clipboard.** A copied password stays there until Oxkey clears it after 30 seconds. The copy is marked local-only, so it does not sync to other devices.

## Where convenience weakens the model

- **Touch ID.** If you turn it on, the master password sits in the macOS keychain, tied to the current set of enrolled fingerprints. Adding a fingerprint invalidates it. Anyone who passes Touch ID on your Mac can open the database.
- **AutoFill.** Oxkey keeps an encrypted copy of the database in an app group container for the AutoFill extension. It stays encrypted with your key. Only builds made with `OXKEY_AUTOFILL=1` have it.
- **Browser extension.** It talks to the app through a paired native host. Each browser pairs once with a shared secret, and each passkey sign-in or registration asks for Touch ID.
- **Auto-lock.** Oxkey locks after idle time, sleep and screen lock, which drops the decrypted data from memory.
