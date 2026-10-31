import { useState } from "preact/hooks";
import { CopyTarget, EntryDetail } from "../api";
import { formatSize } from "../logic";
import { useReveal } from "../hooks";
import { CopyButton, IconButton } from "./Buttons";
import { Icon } from "./Icon";

export type Copy = (field: CopyTarget, label: string) => Promise<boolean>;

function Row(p: { label: string; children: preact.ComponentChildren; actions?: preact.ComponentChildren }) {
  return (
    <div class="row-field">
      <dt>{p.label}</dt>
      <dd><div class="value">{p.children}</div><div class="actions">{p.actions}</div></dd>
    </div>
  );
}

function Secret(p: { label: string; value: string; resetKey: string; copy: Copy; field: CopyTarget }) {
  const [shown, toggle] = useReveal(p.resetKey);
  return (
    <Row
      label={p.label}
      actions={<>
        <IconButton small icon={shown ? "eyeOff" : "eye"} label={shown ? "Hide" : "Reveal (hides after 10 seconds)"} pressed={shown} onClick={toggle} />
        <CopyButton label={`Copy ${p.label}`} run={() => p.copy(p.field, p.label)} />
      </>}
    >
      {p.value === "" ? <span class="muted">Empty</span>
        : shown ? <span class="secret">{p.value}</span>
        : <span class="secret masked" aria-label="Hidden">{"•".repeat(10)}</span>}
    </Row>
  );
}

export function Detail(p: {
  d: EntryDetail; hasTotp: boolean; inBin: boolean; copy: Copy;
  onEdit: () => void; onDelete: () => void; onRestore: () => void;
}) {
  const { d } = p;
  const [confirming, setConfirming] = useState(false);
  return (
    <article class="detail" aria-label={d.title || "Entry"}>
      <header class="detail-head">
        <span class="tile large" aria-hidden="true">{(d.title.trim()[0] ?? "?").toUpperCase()}</span>
        <h2 class="detail-title">{d.title || "(untitled)"}</h2>
        <div class="head-actions">
          {p.inBin && <button class="btn" onClick={p.onRestore}><Icon name="restore" />Restore</button>}
          {!p.inBin && <button class="btn" onClick={p.onEdit}><Icon name="edit" />Edit</button>}
          <IconButton icon="trash" label={p.inBin ? "Delete Permanently" : "Move to Recycle Bin"} onClick={() => setConfirming(true)} />
        </div>
      </header>
      {confirming && (
        <div class="confirm" role="group" aria-label="Confirm delete">
          <span>{p.inBin ? "Delete this entry? This cannot be undone." : "Move this entry to the Recycle Bin?"}</span>
          <button class="btn small danger" autoFocus onClick={() => { setConfirming(false); p.onDelete(); }}>{p.inBin ? "Delete Permanently" : "Move to Recycle Bin"}</button>
          <button class="btn small" onClick={() => setConfirming(false)}>Cancel</button>
        </div>
      )}
      {d.tags.length > 0 && <ul class="tags" aria-label="Tags">{d.tags.map((t) => <li key={t}>{t}</li>)}</ul>}
      <dl class="fields block">
        <Row label="Username" actions={<CopyButton label="Copy Username" run={() => p.copy("username", "Username")} />}>
          {d.username || <span class="muted">Empty</span>}
        </Row>
        <Secret label="Password" value={d.password} resetKey={d.id} copy={p.copy} field="password" />
        {p.hasTotp && <Row label="One-Time Code"><span class="muted">This entry has a one-time code.</span></Row>}
        <Row label="URL" actions={d.url ? <CopyButton label="Copy URL" run={() => p.copy("url", "URL")} /> : null}>
          {d.url ? <span class="url">{d.url}</span> : <span class="muted">Empty</span>}
        </Row>
        {d.custom_fields.map((f) =>
          f.protected
            ? <Secret key={f.key} label={f.key} value={f.value} resetKey={d.id} copy={p.copy} field={{ custom: f.key }} />
            : <Row key={f.key} label={f.key} actions={<CopyButton label={`Copy ${f.key}`} run={() => p.copy({ custom: f.key }, f.key)} />}>{f.value || <span class="muted">Empty</span>}</Row>,
        )}
      </dl>
      {d.passkey && (
        <section class="section-block">
          <h3 class="sub">Passkey</h3>
          <dl class="fields block">
            <Row label="Website">{d.passkey.relying_party}</Row>
            {d.passkey.username && <Row label="Username">{d.passkey.username}</Row>}
          </dl>
        </section>
      )}
      {d.notes && (
        <section class="section-block">
          <h3 class="sub">Notes</h3>
          <div class="block notes">{d.notes}</div>
        </section>
      )}
      {d.attachments.length > 0 && (
        <section class="section-block">
          <h3 class="sub">Attachments</h3>
          <ul class="block attachments">
            {d.attachments.map((a) => <li key={a.name}><Icon name="clip" />{a.name} <span class="muted">{formatSize(a.size)}</span></li>)}
          </ul>
        </section>
      )}
    </article>
  );
}

export function DetailEmpty() {
  return (
    <div class="empty detail-empty">
      <h3>No Entry Selected</h3>
      <p class="muted">Select an entry to see its fields.</p>
      <ul class="hints">
        <li><kbd>↑</kbd> <kbd>↓</kbd> move through the list</li>
        <li><kbd>Ctrl</kbd>+<kbd>C</kbd> copies the password</li>
        <li><kbd>Ctrl</kbd>+<kbd>B</kbd> copies the user name</li>
        <li><kbd>Enter</kbd> edits the entry</li>
      </ul>
    </div>
  );
}
