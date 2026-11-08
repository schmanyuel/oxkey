# SSH keys and the SSH agent

Oxkey can hold your SSH private keys in the database and hand them to `ssh`, `git`, `scp` and every other tool that talks to an SSH agent. The key never leaves the app: the tool asks Oxkey to sign, Oxkey signs, and only the signature goes back.

## How it works (technical)

**Storage.** Keys are stored the way KeePassXC and KeeAgent store them, so the same database works in all three. An entry holds two attachments: the private key in OpenSSH format (`BEGIN OPENSSH PRIVATE KEY`) and `KeeAgent.settings`, a small XML file that names the key attachment and carries two switches (`AllowUseOfSshKey`, `UseConfirmConstraint`). A key with a passphrase opens with the entry's password. Ed25519, ECDSA P-256 and RSA (SHA-256/512) are supported. PEM-format keys (`BEGIN RSA PRIVATE KEY`) and legacy SHA-1 `ssh-rsa` signatures are not.

**The agent.** With the SSH agent switched on, Oxkey listens on a Unix socket, `~/.ssh/oxkey-agent.sock` (mode 0600, only your own user can connect). It speaks the standard SSH agent protocol (draft-miller-ssh-agent): "list identities" and "sign". The parsing, key handling and signing live in the Rust core (`core/src/ssh.rs`); the Mac app only owns the socket (`SSHAgent.swift`) and asks Touch ID.

**What is offered.** Only keys of entries outside the Recycle Bin with "Offer to ssh" on, and only while the database is unlocked. Locked, the agent refuses every request, so `ssh` moves on to its other keys.

**Confirmation.** A key with "Ask Touch ID every time" asks (Touch ID or the Mac's password) for each signature. If a confirmation is already showing, the next request is denied instead of stacking prompts.

**Telling ssh about the agent.** `ssh` uses the agent named by `IdentityAgent` in `~/.ssh/config` or, without it, by `SSH_AUTH_SOCK`. Oxkey adds:

```
# >>> Oxkey SSH agent >>>
Host *
  IdentityAgent ~/.ssh/oxkey-agent.sock
# <<< Oxkey SSH agent <<<
```

ssh uses the **first** value it reads for an option, so the block goes to the top of the file and wins over later `IdentityAgent` lines (1Password, the system agent). The marker lines let Oxkey find its block again.

## Using it (user view)

1. **Put a key in the database.** File > SSH Keys… > Add SSH Key… (or an entry's Attachments area), pick the private key file and an entry (search by title, user or URL). The SSH Keys list has a search field too. Oxkey refuses public keys and keys whose passphrase is not the entry's password, and tells you why. Existing KeePassXC/KeeAgent entries work as they are.
2. **Switch the agent on.** In File > SSH Keys… or Settings > Security > SSH.
3. **Connect ssh once.** Click **Add to ~/.ssh/config…**. Oxkey asks first, copies your current config to `config.oxkey-backup-<date>-<time>` next to it, then adds the block above at the top. Nothing else in the file changes, a symlinked config (dotfiles) is written through the link, permissions are kept, and clicking again changes nothing (or updates the block in place). If the file is not UTF-8 text, Oxkey stops without touching it. Prefer to do it yourself? **Copy** puts the two lines on the clipboard, or set `SSH_AUTH_SOCK` to the socket for one shell.
4. **Use ssh as usual.** `ssh host`, `git pull`. While Oxkey is unlocked the keys are offered; with Touch ID on, a prompt names the key and fingerprint.

**Check it works:** `ssh-add -L` lists the public keys Oxkey offers (empty or an error when locked).

**Good to know**
- With `IdentityAgent` set, ssh asks only Oxkey's agent, so keys that live in the macOS keychain agent are not offered for hosts matched by `Host *`. Key *files* in `~/.ssh` still work as ssh's fallback.
- Turn the agent off and ssh just carries on without it; you can leave the block in the config.
- To undo: delete the block, or copy a `config.oxkey-backup-…` file back. Oxkey never deletes old backups.
- Removing a key in Oxkey keeps it in the entry's history.
