import { useEffect, useRef, useState } from "preact/hooks";
import { api, errorOf, GroupNode, unlockMessage } from "../api";
import { Icon } from "./Icon";
import { IconButton } from "./Buttons";
import { open, save } from "@tauri-apps/plugin-dialog";
import logo from "../assets/logo.png";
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
  const [creating, setCreating] = useState(false);
  const [confirm, setConfirm] = useState("");
  const [customer, setCustomer] = useState(false);
  const [recent, setRecent] = useState<{ database: string; keyfile: string | null }[]>([]);
  const [showRecent, setShowRecent] = useState(false);
  const [shown, toggle] = useReveal();
  const pathRef = useRef<HTMLInputElement>(null);
  const passRef = useRef<HTMLInputElement>(null);
  // The last database and key file, so a launch is one password away from the vault.
  useEffect(() => {
    api.lastDatabase().then((p) => {
      setRecent(p.recent ?? []);
      if (p.database) { setPath((cur) => cur || p.database!); passRef.current?.focus(); } else pathRef.current?.focus();
      if (p.keyfile) { setKeyfile((cur) => cur || p.keyfile!); setShowKey(true); }
    }).catch(() => pathRef.current?.focus());
  }, []);
  const canSubmit = !busy && path.trim() !== "" && (!creating || (password !== "" && password === confirm));

  async function submit(e: Event) {
    e.preventDefault();
    if (!canSubmit) return;
    setBusy(true);
    setError("");
    try {
      const key = keyfile.trim() || null;
      const tree = creating
        ? await api.createDatabase(path.trim(), password, key, customer)
        : await api.unlock(path.trim(), password || null, key);
      setPassword("");
      setConfirm("");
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
      setCreating(false);
      setPath(file);
      passRef.current?.focus();
    }
  }

  async function chooseKeyfile() {
    const file = await open({});
    if (file) setKeyfile(file);
  }

  async function chooseNew() {
    const file = await save({ defaultPath: "Passwords.kdbx", filters: [{ name: "KeePass database", extensions: ["kdbx"] }] });
    if (file) {
      setPath(/\.kdbx$/i.test(file) ? file : `${file}.kdbx`);
      passRef.current?.focus();
    }
  }

  function pickRecent(r: { database: string; keyfile: string | null }) {
    setCreating(false);
    setPath(r.database);
    setKeyfile(r.keyfile ?? "");
    setShowKey(!!r.keyfile);
    setPassword("");
    setError("");
    setShowRecent(false);
    passRef.current?.focus();
  }

  function startCreate() {
    setCreating(true);
    setPath("");
    setPassword("");
    setConfirm("");
    setError("");
    void chooseNew();
  }

  return (
    <main class="unlock-screen force-dark">
      <div class="spacer" />
      <form class="unlock" onSubmit={submit}>
        <img class="unlock-logo" src={logo} alt="" width={72} height={72} />
        <h1>{creating ? "New Database" : stem(path)}</h1>
        <div class="chip">
          <input
            ref={pathRef} value={path} aria-label="Database file" spellcheck={false}
            placeholder={creating ? "Where to save the new .kdbx file" : "Path to a .kdbx file"} onInput={(e) => setPath(e.currentTarget.value)}
          />
          {creating && <button type="button" onClick={chooseNew}>Choose…</button>}
        </div>
        <div class="pw-field">
          <input
            ref={passRef} type={(shown ? "text" : "password") as "text"} value={password} aria-label="Master password"
            placeholder={creating ? "Choose a master password" : "Master password"} autoComplete={creating ? "new-password" : "current-password"} spellcheck={false}
            onInput={(e) => setPassword(e.currentTarget.value)}
          />
          <IconButton small icon={shown ? "eyeOff" : "eye"} label={shown ? "Hide" : "Reveal (hides after 10 seconds)"} pressed={shown} onClick={toggle} />
          {!creating && (
            <button class="go" type="submit" disabled={!canSubmit} aria-label="Unlock" title="Unlock">
              {busy ? <span class="sr-only">Unlocking…</span> : <Icon name="arrowRight" />}
            </button>
          )}
        </div>
        {creating && (
          <div class="pw-field">
            <input
              type={(shown ? "text" : "password") as "text"} value={confirm} aria-label="Repeat master password"
              placeholder="Repeat the password" autoComplete="new-password" spellcheck={false}
              onInput={(e) => setConfirm(e.currentTarget.value)}
            />
            <button class="go" type="submit" disabled={!canSubmit} aria-label="Create database" title="Create database">
              {busy ? <span class="sr-only">Creating…</span> : <Icon name="arrowRight" />}
            </button>
          </div>
        )}
        {creating && (
          <label class="check">
            <input type="checkbox" checked={customer} onChange={(e) => setCustomer(e.currentTarget.checked)} />
            Customer vault (starter groups for servers, network, Microsoft 365, mail, admin access, licenses)
          </label>
        )}
        {creating && confirm !== "" && password !== confirm &&<p class="inline-error" role="alert"><Icon name="alert" />The passwords do not match.</p>}
        {showKey && (
          <div class="keyfile-field">
            <input
              class="input" aria-label="Key file" placeholder={creating ? "Path to an existing key file (optional)" : "Path to a key file"} value={keyfile} spellcheck={false}
              onInput={(e) => setKeyfile(e.currentTarget.value)}
            />
            <button type="button" class="btn small" onClick={chooseKeyfile}>Browse…</button>
          </div>
        )}
        <p class="inline-error" role="alert">{error && <><Icon name="alert" />{error}</>}</p>
        {showRecent && recent.length > 1 && (
          <ul class="recent" aria-label="Recent databases">
            {recent.map((r) => (
              <li key={r.database}>
                <button type="button" class="link" title={r.database} aria-current={r.database === path ? "true" : undefined} onClick={() => pickRecent(r)}>
                  {stem(r.database)}
                </button>
              </li>
            ))}
          </ul>
        )}
      </form>
      <div class="spacer" />
      <div class="unlock-links">
        <button type="button" class="link" onClick={() => setShowKey((s) => !s)} aria-expanded={showKey}>Key File…</button>
        <span aria-hidden="true">·</span>
        <button type="button" class="link" onClick={choose}>Choose Database…</button>
        <span aria-hidden="true">·</span>
        {recent.length > 1 && (
          <>
            <button type="button" class="link" onClick={() => setShowRecent((s) => !s)} aria-expanded={showRecent}>Recent…</button>
            <span aria-hidden="true">·</span>
          </>
        )}
        {creating
          ? <button type="button" class="link" onClick={() => { setCreating(false); setError(""); }}>Open Existing…</button>
          : <button type="button" class="link" onClick={startCreate}>New Database…</button>}
        <span aria-hidden="true">·</span>
        <button type="button" class="link" onClick={onSettings}>Settings…</button>
      </div>
    </main>
  );
}
