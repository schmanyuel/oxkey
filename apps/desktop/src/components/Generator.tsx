import { useEffect, useState } from "preact/hooks";
import { api, errorOf, Generated } from "../api";
import { Icon } from "./Icon";

/** Password or passphrase generator; the randomness and the entropy estimate come from the core. */
export function Generator({ onUse, onClose }: { onUse: (password: string) => void; onClose: () => void }) {
  const [words, setWords] = useState(false);
  const [length, setLength] = useState(20);
  const [count, setCount] = useState(5);
  const [sets, setSets] = useState({ lowercase: true, uppercase: true, digits: true, symbols: true, excludeAmbiguous: false });
  const [out, setOut] = useState<Generated | null>(null);
  const [error, setError] = useState("");

  async function run() {
    try {
      setOut(words ? await api.generatePassphrase(count, "-") : await api.generatePassword({ length, ...sets }));
      setError("");
    } catch (e) {
      setOut(null);
      setError(errorOf(e).message);
    }
  }
  useEffect(() => { void run(); }, [words, length, count, sets]);

  const flag = (k: keyof typeof sets, label: string) => (
    <label class="check">
      <input type="checkbox" checked={sets[k]} onChange={(e) => setSets({ ...sets, [k]: e.currentTarget.checked })} />{label}
    </label>
  );
  return (
    <div class="gen" role="group" aria-label="Password generator">
      <div class="row-line">
        <label class="check"><input type="radio" name="gen-mode" checked={!words} onChange={() => setWords(false)} />Characters</label>
        <label class="check"><input type="radio" name="gen-mode" checked={words} onChange={() => setWords(true)} />Passphrase</label>
      </div>
      {words ? (
        <div class="row-line">
          <label for="gen-count">Words: {count}</label>
          <input id="gen-count" type="range" min={3} max={10} value={count} onInput={(e) => setCount(+e.currentTarget.value)} />
        </div>
      ) : (
        <>
          <div class="row-line">
            <label for="gen-len">Length: {length}</label>
            <input id="gen-len" type="range" min={8} max={64} value={length} onInput={(e) => setLength(+e.currentTarget.value)} />
          </div>
          <div class="row-line">
            {flag("lowercase", "a–z")}{flag("uppercase", "A–Z")}{flag("digits", "0–9")}{flag("symbols", "!#$")}{flag("excludeAmbiguous", "No look-alikes")}
          </div>
        </>
      )}
      <div class="preview" aria-live="polite">{out?.password ?? <span class="muted">—</span>}</div>
      {out && <span class="muted">{Math.round(out.entropy_bits)} bits of entropy</span>}
      <p class="inline-error" role="alert">{error}</p>
      <div class="row-line">
        <button type="button" class="btn small" onClick={() => void run()}><Icon name="restore" />Regenerate</button>
        <button type="button" class="btn small primary" disabled={!out} onClick={() => { if (out) onUse(out.password); }}>Use</button>
        <button type="button" class="btn small" onClick={onClose}>Close</button>
      </div>
    </div>
  );
}
