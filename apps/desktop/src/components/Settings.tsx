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

  const select = (id: string, label: string, hint: string, value: number, options: [number, string][], key: "idle_lock_secs" | "clipboard_clear_secs") => (
    <div class="pref">
      <div class="pref-text">
        <label for={id}>{label}</label>
        {hint && <span class="muted">{hint}</span>}
      </div>
      <select id={id} class="input" value={value} disabled={!prefs} onChange={(e) => void change({ [key]: +e.currentTarget.value })}>
        {options.map(([v, t]) => <option key={v} value={v}>{t}</option>)}
      </select>
    </div>
  );

  const toggle = (label: string, hint: string, checked: boolean, disabled: boolean, onChange: (on: boolean) => void) => (
    <label class="pref">
      <span class="pref-text">
        <span>{label}</span>
        <span class="muted">{hint}</span>
      </span>
      <input type="checkbox" class="switch" checked={checked} disabled={disabled} onChange={(e) => onChange(e.currentTarget.checked)} />
    </label>
  );

  return (
    <dialog ref={ref} class="settings" aria-labelledby="settings-title" onClose={onClose}>
      <h2 id="settings-title">Settings</h2>
      <section aria-labelledby="set-sec">
        <h3 id="set-sec" class="pref-group">Security</h3>
        <div class="pref-card">
          {select("set-lock", "Lock after no activity for", "Also locks when the computer sleeps or the screen locks. Unsaved changes are saved first.", prefs?.idle_lock_secs ?? 300, LOCK, "idle_lock_secs")}
          {select("set-clip", "Clear the clipboard after", "", prefs?.clipboard_clear_secs ?? 30, CLIP, "clipboard_clear_secs")}
        </div>
      </section>
      <section aria-labelledby="set-gen">
        <h3 id="set-gen" class="pref-group">General</h3>
        <div class="pref-card">
          {toggle("Save automatically after every edit", "When off, save with Ctrl+S. Locking still saves first.", prefs?.autosave ?? true, !prefs, (on) => void change({ autosave: on }))}
          {toggle("Download website icons automatically", "Contacts the entry's website after saving. Entries with a custom icon are left alone.", prefs?.download_icons ?? true, !prefs, (on) => void change({ download_icons: on }))}
          <div class="pref">
            <div class="pref-text">
              <label for="set-quick">Quick Search shortcut</label>
              <span class="muted">Opens the search window from anywhere.</span>
            </div>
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
        </div>
      </section>
      <section aria-labelledby="set-browser">
        <h3 id="set-browser" class="pref-group">Browser</h3>
        <div class="pref-card">
          {saveOnly !== null && toggle(
            "Save only (never fill from this database)",
            "For customer vaults: the browser extension and the system never get logins or passkeys from it. You can still save new logins, search and copy.",
            saveOnly, false, (on) => void run(api.setSaveOnly(on)),
          )}
          {toggle("Browser integration", "Lets the Oxkey browser extension fill logins from this app. Off until you turn it on.", s?.enabled ?? false, !s, (on) => void run(api.setBrowserIntegration(on)))}
          {s?.enabled && (
            <div class="pref-sub">
              {s.pairings.length === 0 ? (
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
              )}
            </div>
          )}
        </div>
      </section>
      <p class="inline-error" role="alert">{error}</p>
      <div class="dialog-actions"><button type="button" class="btn primary" onClick={onClose}>Done</button></div>
    </dialog>
  );
}
