import { useEffect, useRef, useState } from "preact/hooks";
import { api, EntryDetail, errorOf, HistoryVersion } from "../api";
import { changedFields } from "../logic";

/** The older versions of an entry, newest first, each with what it changed; Restore makes one current. */
export function History({ current, onRestore, onClose }: {
  current: EntryDetail; onRestore: (index: number) => Promise<void>; onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [versions, setVersions] = useState<HistoryVersion[] | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    ref.current?.showModal();
    api.entryHistory(current.id).then(setVersions).catch((e) => setError(errorOf(e).message));
  }, [current.id]);

  return (
    <dialog ref={ref} class="settings wide" aria-labelledby="hist-title" onClose={onClose}>
      <h2 id="hist-title">History of {current.title || "(untitled)"}</h2>
      {versions === null && !error && <p class="muted">Loading…</p>}
      {versions?.length === 0 && <p class="muted">This entry has no older versions.</p>}
      <ul class="history">
        {versions?.map((v, i) => {
          // versions are newest first; each one is compared with the version that replaced it
          const changed = changedFields(v.entry, i === 0 ? current : versions[i - 1].entry);
          return (
            <li key={v.index}>
              <div>
                <strong>{v.modified ? new Date(v.modified * 1000).toLocaleString() : "Unknown date"}</strong>
                <div class="muted">{v.entry.title || "(untitled)"}{v.entry.username ? ` · ${v.entry.username}` : ""}</div>
                <div class="muted">{changed.length ? `Changed afterwards: ${changed.join(", ")}` : "Same fields as the next version"}</div>
              </div>
              <button
                type="button" class="btn small"
                onClick={async () => { await onRestore(v.index); ref.current?.close(); }}
              >
                Restore
              </button>
            </li>
          );
        })}
      </ul>
      <p class="inline-error" role="alert">{error}</p>
      <div class="dialog-actions"><button type="button" class="btn primary" onClick={() => ref.current?.close()}>Close</button></div>
    </dialog>
  );
}
