import { useEffect, useRef, useState } from "preact/hooks";
import { CsvTable, ImportField } from "../api";

const FIELDS: [ImportField, string][] = [
  ["Ignore", "Ignore"], ["Title", "Title"], ["Username", "Username"], ["Password", "Password"],
  ["Url", "URL"], ["Notes", "Notes"], ["Otp", "One-time code"], ["Group", "Group"],
  ["Tags", "Tags"], ["Custom", "Custom field"], ["ProtectedCustom", "Protected field"],
];
const HIDDEN: ImportField[] = ["Password", "Otp", "ProtectedCustom"];

/** The first value of the column; hidden for passwords, one-time codes and protected fields. */
export function example(table: CsvTable, col: number): string {
  const v = table.rows.map((r) => r[col]).find((c) => c);
  if (v === undefined) return "—";
  return HIDDEN.includes(table.mapping[col]) ? "••••••••" : v.replace(/\s*\n\s*/g, " ");
}

/** Review of an export before anything is written: what each column becomes, and where it goes. */
export function Import({ fileName, initial, onImport, onClose }: {
  fileName: string; initial: CsvTable; onImport: (t: CsvTable, group: string) => Promise<boolean>; onClose: () => void;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  const [table, setTable] = useState(initial);
  const [group, setGroup] = useState(`Imported from ${fileName.replace(/\.[^.]*$/, "")}`);
  const [busy, setBusy] = useState(false);
  useEffect(() => { ref.current?.showModal(); }, []);

  const n = table.rows.length;
  const ok = group.trim() !== "" && table.mapping.some((m) => m !== "Ignore") && !busy;
  async function run() {
    setBusy(true);
    if (!(await onImport(table, group.trim()))) setBusy(false);
  }

  return (
    <dialog ref={ref} class="settings wide" aria-labelledby="import-title" onClose={onClose}>
      <h2 id="import-title">Import “{fileName}”</h2>
      <p class="muted">{n} {n === 1 ? "row" : "rows"}. Check what each column becomes. Nothing is written until you choose Import.</p>
      <div class="map-scroll">
        <table class="map">
          <thead><tr><th scope="col">Column</th><th scope="col">Example</th><th scope="col">Becomes</th></tr></thead>
          <tbody>
            {table.headers.map((h, i) => (
              <tr key={i}>
                <th scope="row">{h || `Column ${i + 1}`}</th>
                <td class="muted">{example(table, i)}</td>
                <td>
                  <select
                    class="input" aria-label={`${h || `Column ${i + 1}`} becomes`} value={table.mapping[i]}
                    onChange={(e) => { const m = table.mapping.slice(); m[i] = e.currentTarget.value as ImportField; setTable({ ...table, mapping: m }); }}
                  >
                    {FIELDS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                  </select>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {table.warnings.map((w) => <p class="muted" key={w}>{w}</p>)}
      <div class="field">
        <label for="import-group">Into new group</label>
        <input id="import-group" class="input" value={group} onInput={(e) => setGroup(e.currentTarget.value)} />
      </div>
      <p class="warn">The exported file holds your passwords in plain text. Delete it once the import worked.</p>
      <div class="dialog-actions">
        <button type="button" class="btn" onClick={onClose}>Cancel</button>
        <button type="button" class="btn primary" disabled={!ok} onClick={() => void run()}>Import</button>
      </div>
    </dialog>
  );
}
