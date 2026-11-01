import { useEffect, useRef, useState } from "preact/hooks";
import { api, errorOf, GroupNode, unlockMessage } from "../api";
import { Icon } from "./Icon";
import { IconButton } from "./Buttons";
import { open } from "@tauri-apps/plugin-dialog";
import { useReveal } from "../hooks";

function stem(path: string): string {
  const name = path.trim().split(/[\\/]/).pop() ?? "";
  return name.replace(/\.kdbx$/i, "") || "Oxkey";
}

export function Unlock({ onOpen, onSettings }: { onOpen: (tree: GroupNode) => void; onSettings: () => void }) {
  const [path, setPath] = useState("");
  const [password, setPassword] = useState("");
  const [keyfile, setKeyfile] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [shown, toggle] = useReveal();
  const pathRef = useRef<HTMLInputElement>(null);
  const passRef = useRef<HTMLInputElement>(null);
  useEffect(() => pathRef.current?.focus(), []);
  const canSubmit = !busy && path.trim() !== "";

  async function submit(e: Event) {
    e.preventDefault();
    if (!canSubmit) return;
    setBusy(true);
    setError("");
    try {
      const tree = await api.unlock(path.trim(), password || null, keyfile.trim() || null);
      setPassword("");
      onOpen(tree);
    } catch (err) {
      setError(unlockMessage(errorOf(err)));
      passRef.current?.focus();
    } finally {
      setBusy(false);
    }
  }

  async function choose() {
    const file = await open({ filters: [{ name: "KeePass database", extensions: ["kdbx"] }] });
    if (file) {
      setPath(file);
      passRef.current?.focus();
    }
  }

  return (
    <main class="unlock-screen force-dark">
      <div class="spacer" />
      <form class="unlock" onSubmit={submit}>
        <h1>{stem(path)}</h1>
        <div class="chip">
          <input
            ref={pathRef} value={path} aria-label="Database file" spellcheck={false}
            placeholder="Path to a .kdbx file" onInput={(e) => setPath(e.currentTarget.value)}
          />
        </div>
        <div class="pw-field">
          <input
            ref={passRef} type={(shown ? "text" : "password") as "text"} value={password} aria-label="Master password"
            placeholder="Master password" autoComplete="current-password" spellcheck={false}
            onInput={(e) => setPassword(e.currentTarget.value)}
          />
          <IconButton small icon={shown ? "eyeOff" : "eye"} label={shown ? "Hide" : "Reveal (hides after 10 seconds)"} pressed={shown} onClick={toggle} />
          <button class="go" type="submit" disabled={!canSubmit} aria-label="Unlock" title="Unlock">
            {busy ? <span class="sr-only">Unlocking…</span> : <Icon name="arrowRight" />}
          </button>
        </div>
        {showKey && (
          <div class="keyfile-field">
            <input
              class="input" aria-label="Key file" placeholder="Path to a key file" value={keyfile} spellcheck={false} autoFocus
              onInput={(e) => setKeyfile(e.currentTarget.value)}
            />
          </div>
        )}
        <p class="inline-error" role="alert">{error && <><Icon name="alert" />{error}</>}</p>
      </form>
      <div class="spacer" />
      <div class="unlock-links">
        <button type="button" class="link" onClick={() => setShowKey((s) => !s)} aria-expanded={showKey}>Key File…</button>
        <span aria-hidden="true">·</span>
        <button type="button" class="link" onClick={choose}>Choose Database…</button>
        <span aria-hidden="true">·</span>
        <button type="button" class="link" onClick={onSettings}>Settings…</button>
      </div>
    </main>
  );
}
