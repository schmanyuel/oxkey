import { useEffect, useRef, useState } from "preact/hooks";
import { api, AuditReport, EntrySummary, errorOf } from "../api";

/** "Check for breached passwords" asks the service for 5-character hash prefixes only (k-anonymity). */
async function fetchRange(prefix: string, signal: AbortSignal): Promise<string> {
  if (!/^[0-9A-F]{5}$/.test(prefix)) throw new Error("bad prefix"); // never send more than a prefix
  const r = await fetch(`https://api.pwnedpasswords.com/range/${prefix}`, { headers: { "Add-Padding": "true" }, signal });
  if (!r.ok) throw new Error(String(r.status));
  return r.text();
}

export function Audit({ entries, onShow, onClose }: {
  entries: EntrySummary[]; onShow: (id: string) => void; onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [report, setReport] = useState<AuditReport | null>(null);
  const [counts, setCounts] = useState<Map<string, number> | null>(null);
  const [progress, setProgress] = useState<[number, number] | null>(null);
  const [error, setError] = useState("");
  const abort = useRef(new AbortController());

  useEffect(() => {
    ref.current?.showModal();
    api.audit().then(setReport).catch((e) => setError(errorOf(e).message));
    return () => abort.current.abort();
  }, []);

  async function checkBreaches() {
    setError("");
    const signal = abort.current.signal;
    try {
      const prefixes = await api.breachPrefixes();
      const found = new Map<string, number>();
      let done = 0;
      setProgress([0, prefixes.length]);
      const queue = prefixes.slice();
      const worker = async () => {
        for (let p = queue.pop(); p !== undefined; p = queue.pop()) {
          const hits = await api.breachMatches(p, await fetchRange(p, signal));
          hits.forEach((h) => found.set(h.entry_id, h.count));
          setProgress([++done, prefixes.length]);
        }
      };
      await Promise.all([worker(), worker(), worker(), worker()]);
      setCounts(found);
    } catch (e) {
      if (!signal.aborted) setError("The breach check could not reach the service. Try again later.");
    }
    setProgress(null);
  }

  const byId = new Map(entries.map((e) => [e.id, e]));
  const breached = counts ? [...counts].flatMap(([id, n]) => (byId.has(id) ? [[byId.get(id)!, n] as const] : [])) : [];
  const clean = report && report.weak.length === 0 && report.reused.length === 0 && breached.length === 0;

  const row = (e: EntrySummary, note?: string) => (
    <li key={e.id}>
      <button type="button" class="audit-row" onClick={() => { onShow(e.id); onClose(); }}>
        <span class="tile small" aria-hidden="true">{(e.title.trim()[0] ?? "?").toUpperCase()}</span>
        <span class="entry-text"><span class="entry-title">{e.title}</span>{e.username && <span class="entry-sub muted">{e.username}</span>}</span>
        {note && <span class="bad">{note}</span>}
      </button>
    </li>
  );

  return (
    <dialog ref={ref} class="settings wide" aria-labelledby="audit-title" onClose={onClose}>
      <h2 id="audit-title">Audit Passwords</h2>
      <div class="audit-bar">
        <p class="muted">Weak and reused passwords. The breach check sends only the first 5 characters of each password’s hash.</p>
        <button type="button" class="btn" disabled={!report || !!progress} onClick={() => void checkBreaches()}>
          {progress ? `Checking ${progress[0]} / ${progress[1]}…` : "Check for breached passwords"}
        </button>
      </div>
      <p class="inline-error" role="alert">{error}</p>
      <div class="audit-body" aria-busy={!report && !error}>
        {!report && !error && <p class="muted">Checking passwords…</p>}
        {clean && <p>No problems found{counts ? "." : ". The breach check has not run."}</p>}
        {breached.length > 0 && <section><h3>Found in breaches</h3><ul>{breached.map(([e, n]) => row(e, `${n.toLocaleString()} times`))}</ul></section>}
        {report && report.weak.length > 0 && <section><h3>Weak</h3><ul>{report.weak.map((e) => row(e))}</ul></section>}
        {report?.reused.map((g, i) => (
          <section key={i}><h3>Reused by {g.entries.length} entries</h3><ul>{g.entries.map((e) => row(e))}</ul></section>
        ))}
      </div>
      <div class="dialog-actions"><button type="button" class="btn primary" onClick={onClose}>Done</button></div>
    </dialog>
  );
}
