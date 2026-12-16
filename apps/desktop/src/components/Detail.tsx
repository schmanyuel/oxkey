import { useEffect, useState } from "preact/hooks";
import { api, CopyTarget, EntryDetail, TotpCode } from "../api";
import { formatSize } from "../logic";
import { useReveal } from "../hooks";
import { CopyButton, IconButton } from "./Buttons";
import { EntryIcon } from "./EntryIcon";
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

const RING = 2 * Math.PI * 6;

/** The live one-time code: counts down locally and asks the core again when the period rolls over. */
function Totp({ id, copy }: { id: string; copy: Copy }) {
  const [t, setT] = useState<TotpCode | null>(null);
  const [left, setLeft] = useState(0);
  useEffect(() => {
    let live = true;
    let timer = 0;
    const load = () => api.totp(id).then((c) => {
      if (!live || !c) return;
      setT(c);
      setLeft(c.remaining);
      timer = window.setTimeout(load, c.remaining * 1000);
    }).catch(() => {});
    void load();
    return () => { live = false; clearTimeout(timer); };
  }, [id]);
  useEffect(() => {
    const i = setInterval(() => setLeft((l) => Math.max(0, l - 1)), 1000);
    return () => clearInterval(i);
  }, [t]);
  if (!t) return <Row label="One-Time Code"><span class="muted">…</span></Row>;
  return (
    <Row label="One-Time Code" actions={<CopyButton label="Copy One-Time Code" run={() => copy("totp", "One-time code")} />}>
      <span class="otp-line">
        <svg class="otp-ring" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
          <circle class="track" cx="8" cy="8" r="6" />
          <circle class="arc" cx="8" cy="8" r="6" style={{ strokeDashoffset: `${RING * (1 - left / t.period)}` }} />
        </svg>
        <span class="otp" aria-label={`Code ${t.code}`}>{t.code.length === 6 ? `${t.code.slice(0, 3)} ${t.code.slice(3)}` : t.code}</span>
        <span class="otp-left muted">{left} s</span>
      </span>
    </Row>
  );
}

export function Detail(p: {
  d: EntryDetail; hasTotp: boolean; inBin: boolean; copy: Copy;
  onEdit: () => void; onDelete: () => void; onRestore: () => void;
  groups: { id: string; label: string }[]; onMove: (groupId: string) => void; onHistory: () => void;
  onSaveAttachment: (name: string) => void; onRemoveAttachment: (name: string) => void; onAddAttachment: () => void;
}) {
  const { d } = p;
  const [confirming, setConfirming] = useState(false);
  const [moving, setMoving] = useState(false);
  const [target, setTarget] = useState(d.group_id);
  // "Family vault / Banking" -> "Banking"; entries in the root group show the root's name.
  const path = p.groups.find((g) => g.id === d.group_id)?.label ?? "";
  const groupLabel = path.includes(" / ") ? path.slice(path.indexOf(" / ") + 3) : path;
  return (
    <article class="detail" aria-label={d.title || "Entry"}>
      <header class="detail-head">
        <EntryIcon icon={d.icon} title={d.title} size="large" />
        <div class="detail-heading">
          <h2 class="detail-title">{d.title || "(untitled)"}</h2>
          {(groupLabel || d.tags.length > 0) && (
            <div class="detail-meta">
              {groupLabel && <span class="detail-group">{groupLabel}</span>}
              {d.tags.length > 0 && <ul class="tags" aria-label="Tags">{d.tags.map((t) => <li key={t}>{t}</li>)}</ul>}
            </div>
          )}
        </div>
        <div class="head-actions">
          {p.inBin && <button class="btn" onClick={p.onRestore}><Icon name="restore" />Restore</button>}
          {!p.inBin && <button class="btn" onClick={p.onEdit}><Icon name="edit" />Edit</button>}
          {!p.inBin && <button class="btn quiet" onClick={() => setMoving((m) => !m)} aria-expanded={moving}>Move…</button>}
          <IconButton icon="clock" label="History" onClick={p.onHistory} />
          <IconButton icon="trash" label={p.inBin ? "Delete Permanently" : "Move to Recycle Bin"} onClick={() => setConfirming(true)} />
        </div>
      </header>
      {moving && (
        <div class="confirm move-row" role="group" aria-label="Move entry">
          <select class="input" aria-label="Group" value={target} onChange={(e) => setTarget(e.currentTarget.value)}>
            {p.groups.map((g) => <option key={g.id} value={g.id}>{g.label}</option>)}
          </select>
          <button class="btn small primary" disabled={target === d.group_id} onClick={() => { setMoving(false); p.onMove(target); }}>Move</button>
          <button class="btn small" onClick={() => setMoving(false)}>Cancel</button>
        </div>
      )}
      {confirming && (
        <div class="confirm" role="group" aria-label="Confirm delete">
          <span>{p.inBin ? "Delete this entry? This cannot be undone." : "Move this entry to the Recycle Bin?"}</span>
          <button class="btn small danger" autoFocus onClick={() => { setConfirming(false); p.onDelete(); }}>{p.inBin ? "Delete Permanently" : "Move to Recycle Bin"}</button>
          <button class="btn small" onClick={() => setConfirming(false)}>Cancel</button>
        </div>
      )}
      <dl class="fields block">
        <Row label="Username" actions={<CopyButton label="Copy Username" run={() => p.copy("username", "Username")} />}>
          {d.username || <span class="muted">Empty</span>}
        </Row>
        <Secret label="Password" value={d.password} resetKey={d.id} copy={p.copy} field="password" />
        {p.hasTotp && <Totp id={d.id} copy={p.copy} />}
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
            <Row label="Credential ID"><span class="mono">{d.passkey.credential_id}</span></Row>
            {d.passkey.user_handle && <Row label="User Handle"><span class="mono">{d.passkey.user_handle}</span></Row>}
            {d.passkey.public_key && <Row label="Public Key"><pre class="mono pem">{d.passkey.public_key.trim()}</pre></Row>}
          </dl>
          <p class="muted">The private key stays in the database and is never shown. Signing in with a passkey works in the Mac app only for now.</p>
        </section>
      )}
      {d.notes && (
        <section class="section-block">
          <h3 class="sub">Notes</h3>
          <div class="block notes">{d.notes}</div>
        </section>
      )}
      {(d.attachments.length > 0 || !p.inBin) && (
        <section class="section-block">
          <h3 class="sub">Attachments</h3>
          <ul class="block attachments">
            {d.attachments.map((a) => (
              <li key={a.name}>
                <Icon name="clip" /><span class="grow">{a.name} <span class="muted">{formatSize(a.size)}</span></span>
                <IconButton small icon="download" label={`Save ${a.name}`} onClick={() => p.onSaveAttachment(a.name)} />
                {!p.inBin && <IconButton small icon="trash" label={`Remove ${a.name}`} onClick={() => p.onRemoveAttachment(a.name)} />}
              </li>
            ))}
            {!p.inBin && <li><button type="button" class="btn small" onClick={p.onAddAttachment}><Icon name="plus" />Add file…</button></li>}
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
