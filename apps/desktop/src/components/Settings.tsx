import { useEffect, useRef, useState } from "preact/hooks";
import { api, BrowserSettings, errorOf } from "../api";

/** Settings in a native modal <dialog>: focus trap, Esc and the backdrop come from the platform. */
export function Settings({ open, onClose }: { open: boolean; onClose: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const [s, setS] = useState<BrowserSettings | null>(null);
  const [error, setError] = useState("");

  const refresh = () => api.browserIntegration().then(setS).catch((e) => setError(errorOf(e).message));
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

  return (
    <dialog ref={ref} class="settings" aria-labelledby="settings-title" onClose={onClose}>
      <h2 id="settings-title">Settings</h2>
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
