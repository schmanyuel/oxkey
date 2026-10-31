import { useEffect, useRef, useState } from "preact/hooks";
import { api, errorOf, GroupNode, unlockMessage } from "../api";
import { PasswordInput } from "./PasswordInput";

export function Unlock({ onOpen }: { onOpen: (tree: GroupNode) => void }) {
  const [path, setPath] = useState("");
  const [password, setPassword] = useState("");
  const [keyfile, setKeyfile] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const pathRef = useRef<HTMLInputElement>(null);
  const passRef = useRef<HTMLDivElement>(null);
  useEffect(() => pathRef.current?.focus(), []);

  async function submit(e: Event) {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError("");
    try {
      const tree = await api.unlock(path.trim(), password || null, keyfile.trim() || null);
      setPassword("");
      onOpen(tree);
    } catch (err) {
      setError(unlockMessage(errorOf(err)));
      passRef.current?.querySelector("input")?.focus();
    } finally {
      setBusy(false);
    }
  }

  return (
    <main class="unlock-screen">
      <form class="unlock" onSubmit={submit}>
        <h1>Oxkey</h1>
        <p class="muted">Unlock a KeePass database.</p>
        <div class="field">
          <label for="db-path">Database file</label>
          <div class="with-action">
            <input
              id="db-path" ref={pathRef} class="input" value={path} required
              placeholder="C:\Users\you\Passwords.kdbx" spellcheck={false}
              onInput={(e) => setPath(e.currentTarget.value)}
            />
            {/* TODO: open a native file dialog once the Tauri dialog plugin is installed. */}
            <button type="button" class="btn" disabled title="File picker not available yet" aria-label="Browse for database file">Browse</button>
          </div>
        </div>
        <div class="field" ref={passRef}>
          <label for="db-pass">Master password</label>
          <PasswordInput id="db-pass" value={password} onInput={setPassword} autoComplete="current-password" />
        </div>
        <div class="field">
          <label for="db-key">Key file (optional)</label>
          <input id="db-key" class="input" value={keyfile} spellcheck={false} onInput={(e) => setKeyfile(e.currentTarget.value)} />
        </div>
        <p class="inline-error" role="alert">{error}</p>
        <button class="btn primary" type="submit" disabled={busy}>{busy ? "Unlocking…" : "Unlock"}</button>
      </form>
    </main>
  );
}
