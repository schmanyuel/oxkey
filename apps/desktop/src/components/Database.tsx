import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "preact/hooks";
import { api, errorOf } from "../api";
import { PasswordInput } from "./PasswordInput";

/** Whole-database actions: save a copy, change the master password and key file. */
export function Database({ onCopy, onClose, onNotice }: {
  onCopy: () => Promise<void>; onClose: () => void; onNotice: (text: string) => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [keyfile, setKeyfile] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => { ref.current?.showModal(); }, []);

  const ready = !busy && (password !== "" || keyfile.trim() !== "") && password === confirm;
  async function change(e: Event) {
    e.preventDefault();
    if (!ready) return;
    setBusy(true);
    setError("");
    try {
      await api.changeCredentials(password || null, keyfile.trim() || null);
      onNotice("Master password changed");
      ref.current?.close();
    } catch (err) {
      setError(errorOf(err).message);
      setBusy(false);
    }
  }

  return (
    <dialog ref={ref} class="settings" aria-labelledby="db-title" onClose={onClose}>
      <h2 id="db-title">Database</h2>
      <section>
        <button type="button" class="btn" onClick={() => void onCopy().then(() => ref.current?.close())}>Save a Copy…</button>
        <p class="muted">Writes the database as it is now to a new file. The original stays as it is.</p>
      </section>
      <hr />
      <form onSubmit={change}>
        <h3 class="sub">Change master password or key file</h3>
        <div class="field">
          <label for="db-pass">New password</label>
          <PasswordInput id="db-pass" value={password} onInput={setPassword} autoComplete="new-password" />
        </div>
        <div class="field">
          <label for="db-confirm">Repeat the password</label>
          <PasswordInput id="db-confirm" value={confirm} onInput={setConfirm} autoComplete="new-password" />
        </div>
        <div class="field">
          <label for="db-key">Key file (optional)</label>
          <span class="icon-row">
            <input id="db-key" class="input" value={keyfile} spellcheck={false} onInput={(e) => setKeyfile(e.currentTarget.value)} />
            <button type="button" class="btn small" onClick={async () => { const f = await open({}); if (f) setKeyfile(f); }}>Browse…</button>
          </span>
        </div>
        <p class="muted">The database is saved with the new credentials at once. Use the new ones the next time you unlock.</p>
        {password !== confirm && confirm !== "" && <p class="inline-error" role="alert">The passwords do not match.</p>}
        <p class="inline-error" role="alert">{error}</p>
        <div class="dialog-actions">
          <button type="button" class="btn" onClick={() => ref.current?.close()}>Cancel</button>
          <button type="submit" class="btn primary" disabled={!ready}>{busy ? "Saving…" : "Change"}</button>
        </div>
      </form>
    </dialog>
  );
}

/** Asks for a target and writes the copy; reports the outcome through `notify`. */
export async function saveCopyDialog(notify: (text: string, error?: boolean) => void) {
  const path = await save({ defaultPath: "Copy.kdbx", filters: [{ name: "KeePass database", extensions: ["kdbx"] }] });
  if (!path) return;
  try {
    await api.saveCopy(/\.kdbx$/i.test(path) ? path : `${path}.kdbx`);
    notify("Copy saved");
  } catch (e) {
    notify(errorOf(e).message, true);
  }
}
