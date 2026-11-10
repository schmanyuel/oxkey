import { useEffect, useRef, useState } from "preact/hooks";
import { api, BrowserSettings, errorOf, Settings as Prefs } from "../api";

/** Settings in a native modal <dialog>: focus trap, Esc and the backdrop come from the platform. */
const LOCK: [number, string][] = [[60, "1 minute"], [120, "2 minutes"], [300, "5 minutes"], [600, "10 minutes"], [900, "15 minutes"], [1800, "30 minutes"], [0, "Never"]];
const CLIP: [number, string][] = [[10, "10 seconds"], [20, "20 seconds"], [30, "30 seconds"], [60, "1 minute"], [120, "2 minutes"], [0, "Never"]];

/** "Ctrl+Shift+K" in the form the backend's shortcut parser reads, from a key press. */
function combo(e: KeyboardEvent): string | null {
  if (["Control", "Shift", "Alt", "Meta"].includes(e.key)) return null;
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
  return mods.length ? [...mods, e.code].join("+") : null;
}

/** Settings in a native modal <dialog>: focus trap, Esc and the backdrop come from the platform. */
export function Settings({ open, prefs, onPrefs, onClose }: {
  open: boolean; prefs: Prefs | null; onPrefs: (p: Prefs) => void; onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [s, setS] = useState<BrowserSettings | null>(null);
  const [error, setError] = useState("");
  const [recording, setRecording] = useState(false);
  const [saveOnly, setSaveOnly] = useState<boolean | null>(null); // null: no database open

  const refresh = () => {
    api.saveOnly().then(setSaveOnly).catch(() => setSaveOnly(null));
    return api.browserIntegration().then(setS).catch((e) => setError(errorOf(e).message));
  };
  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (open && !d.open) { setError(""); void refresh(); d.showModal(); }
    if (!open && d.open) d.close();
  }, [open]);

  async function run(p: Promise<unknown>) {
    setError("");
    try { await p; } catch (e) { setError(errorOf(e).message); }
    await refresh();
  }

  async function change(patch: Partial<Prefs>) {
    if (!prefs) return;
    setError("");
    try { onPrefs(await api.setSettings({ ...prefs, ...patch })); } catch (e) { setError(errorOf(e).message); }
  }

  const select = (id: string, label: string, value: number, options: [number, string][], key: "idle_lock_secs" | "clipboard_clear_secs") => (
    <div class="field">
      <label for={id}>{label}</label>
      <select id={id} class="input" value={value} disabled={!prefs} onChange={(e) => void change({ [key]: +e.currentTarget.value })}>
        {options.map(([v, t]) => <option key={v} value={v}>{t}</option>)}
      </select>
    </div>
  );

  return (
    <dialog ref={ref} class="settings" aria-labelledby="settings-title" onClose={onClose}>
      <h2 id="settings-title">Settings</h2>
      <section>
        {select("set-lock", "Lock after no activity for", prefs?.idle_lock_secs ?? 300, LOCK, "idle_lock_secs")}
        <p class="muted">The database also locks when the computer sleeps or the screen locks. Unsaved changes are saved first.</p>
        {select("set-clip", "Clear the clipboard after", prefs?.clipboard_clear_secs ?? 30, CLIP, "clipboard_clear_secs")}
        <label class="check">
          <input type="checkbox" checked={prefs?.autosave ?? true} disabled={!prefs} onChange={(e) => void change({ autosave: e.currentTarget.checked })} />
          <span>Save automatically after every edit</span>
        </label>
        <p class="muted">When off, save with Ctrl+S. Locking still saves first.</p>
        <label class="check">
          <input type="checkbox" checked={prefs?.download_icons ?? true} disabled={!prefs} onChange={(e) => void change({ download_icons: e.currentTarget.checked })} />
          <span>Download website icons automatically</span>
        </label>
        <p class="muted">Contacts the entry's website after saving. Entries with a custom icon are left alone.</p>
        <div class="field">
          <label for="set-quick">Quick Search shortcut</label>
          <button
            id="set-quick" type="button" class="btn" disabled={!prefs} aria-live="polite"
            onClick={() => setRecording(true)} onBlur={() => setRecording(false)}
            onKeyDown={(e) => {
              if (!recording) return;
              e.preventDefault();
              e.stopPropagation();
              if (e.key === "Escape") return setRecording(false);
              const c = combo(e);
              if (c) { setRecording(false); void change({ quick_shortcut: c }); }
            }}
          >
            {recording ? "Press the new shortcut…" : (prefs?.quick_shortcut ?? "").replace("Key", "").replace("Digit", "")}
          </button>
        </div>
      </section>
      <hr />
      {saveOnly !== null && (
        <>
          <section>
            <label class="check">
              <input type="checkbox" checked={saveOnly} onChange={(e) => void run(api.setSaveOnly(e.currentTarget.checked))} />
              <span>Save only (never fill from this database)</span>
            </label>
            <p class="muted">For customer vaults: the browser extension and the system never get logins or passkeys from it. You can still save new logins, search and copy.</p>
          </section>
          <hr />
        </>
      )}
      <section>
        <label class="check">
          <input
            type="checkbox" checked={s?.enabled ?? false} disabled={!s}
            onChange={(e) => void run(api.setBrowserIntegration(e.currentTarget.checked))}
          />
          <span>Browser integration</span>
        </label>
        <p class="muted">Lets the Oxkey browser extension fill logins from this app. Off until you turn it on.</p>
        {s?.enabled && (s.pairings.length === 0 ? (
          <p class="muted">No browser paired yet. Open the extension and choose Connect.</p>
        ) : (
          <ul class="pairings" aria-label="Paired browsers">
            {s.pairings.map((p) => (
              <li key={p.id}>
                <span>{p.browser}<span class="muted"> · {new Date(p.paired * 1000).toLocaleDateString()}</span></span>
                <button type="button" class="btn quiet small" onClick={() => void run(api.removePairing(p.id))}>Remove</button>
              </li>
            ))}
          </ul>
        ))}
      </section>
      <p class="inline-error" role="alert">{error}</p>
      <div class="dialog-actions"><button type="button" class="btn primary" onClick={onClose}>Done</button></div>
    </dialog>
  );
}
