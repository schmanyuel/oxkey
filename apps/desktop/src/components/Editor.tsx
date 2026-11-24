import { useRef, useState } from "preact/hooks";
import { open as pickFile } from "@tauri-apps/plugin-dialog";
import { api, EntryDetail, errorOf } from "../api";
import { buildDraft, Draft, draftChanged, validateFields } from "../logic";
import { Icon } from "./Icon";
import { IconButton } from "./Buttons";
import { EntryIcon } from "./EntryIcon";
import { Generator } from "./Generator";
import { IconChoice, IconPicker } from "./IconPicker";
import { PasswordInput } from "./PasswordInput";

function initial(d: EntryDetail | null): Draft {
  return {
    id: d?.id ?? null,
    title: d?.title ?? "",
    username: d?.username ?? "",
    password: d?.password ?? "",
    url: d?.url ?? "",
    notes: d?.notes ?? "",
    custom_fields: d?.custom_fields.map((f) => ({ ...f })) ?? [],
    tags: d?.tags ?? [],
  };
}

export function Editor(p: {
  detail: EntryDetail | null; groups: { id: string; label: string }[]; groupId: string; onGroup: (id: string) => void; onSave: (draft: Draft, extras: { icon: IconChoice | null; totp: string | null }) => Promise<boolean>; onCancel: () => void;
  /** Browser calls this on Esc: closes at once when nothing changed, otherwise asks first. */
  escRef: { current: () => void };
}) {
  const [f, setF] = useState(() => initial(p.detail));
  const [tags, setTags] = useState(() => (p.detail?.tags ?? []).join(", "));
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [discarding, setDiscarding] = useState(false);
  const [generating, setGenerating] = useState(false);
  const [icon, setIcon] = useState<IconChoice | null>(null);
  const [picking, setPicking] = useState(false);
  // One-time code: null = unchanged, "" = remove, otherwise the secret key or URI to set on save.
  const [totp, setTotp] = useState<string | null>(null);
  const [settingUp, setSettingUp] = useState(false);
  const [totpText, setTotpText] = useState("");
  const [totpError, setTotpError] = useState("");
  const hasTotp = totp === null ? !!p.detail?.has_totp : totp !== "";
  const start = useRef(initial(p.detail));
  p.escRef.current = () => (draftChanged(start.current, f, tags) || icon || totp !== null ? setDiscarding(true) : p.onCancel());
  const lastRow = useRef<HTMLInputElement>(null);
  const set = <K extends keyof Draft>(k: K, v: Draft[K]) => setF((x) => ({ ...x, [k]: v }));
  const setField = (i: number, patch: Partial<Draft["custom_fields"][number]>) =>
    set("custom_fields", f.custom_fields.map((c, j) => (j === i ? { ...c, ...patch } : c)));

  async function applyTotp() {
    try {
      await api.checkTotp(totpText);
      setTotp(totpText.trim());
      setTotpText("");
      setTotpError("");
      setSettingUp(false);
    } catch (e) {
      setTotpError(errorOf(e).message);
    }
  }

  /** Fills the setup field from the QR code of a PNG file or of the screenshot on the clipboard. */
  async function readQr(source: "file" | "clipboard") {
    try {
      const path = source === "file" ? await pickFile({ filters: [{ name: "PNG image", extensions: ["png"] }] }) : null;
      if (source === "file" && !path) return;
      setTotpText(source === "file" ? await api.readQrFile(path as string) : await api.readQrClipboard());
      setTotpError("");
    } catch (e) {
      setTotpError(errorOf(e).message);
    }
  }

  async function submit(e?: Event) {
    e?.preventDefault();
    if (busy) return;
    const problem = validateFields(f.custom_fields);
    if (problem) return setError(problem);
    setError("");
    setBusy(true);
    const ok = await p.onSave(buildDraft(f, tags), { icon, totp });
    if (!ok) setBusy(false);
  }

  return (
    <form
      class="editor" aria-label={p.detail ? "Edit entry" : "New entry"} onSubmit={submit}
      onKeyDown={(e) => {
        if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") { e.preventDefault(); void submit(); }
      }}
    >
      <h2 class="detail-title">{p.detail ? "Edit entry" : "New entry"}</h2>
      <div class="field">
        <span class="icon-row">
          {icon && "png" in icon ? <span class="tile img large" aria-hidden="true"><img src={`data:image/png;base64,${icon.png}`} alt="" /></span> : <EntryIcon
            icon={icon && "builtin" in icon ? { Builtin: { index: icon.builtin } } : p.detail?.icon ?? { Builtin: { index: 0 } }}
            title={f.title} size="large"
          />}
          <span class="muted">{icon && "image" in icon ? `Image: ${icon.image.split(/[\\/]/).pop()}` : icon && "png" in icon ? "Website icon" : ""}</span>
          <button type="button" class="btn small" aria-expanded={picking} onClick={() => setPicking((x) => !x)}>Icon…</button>
        </span>
        {picking && (
          <IconPicker
            current={icon && "builtin" in icon ? icon.builtin : p.detail && "Builtin" in p.detail.icon ? p.detail.icon.Builtin.index : null}
            allowImage url={f.url} onPick={(c) => { setIcon(c); setPicking(false); }} onClose={() => setPicking(false)}
          />
        )}
      </div>
      <div class="field">
        <label for="ed-title">Title</label>
        <input id="ed-title" class="input" autoFocus value={f.title} onInput={(e) => set("title", e.currentTarget.value)} />
      </div>
      {!p.detail && (
        <div class="field">
          <label for="ed-group">Group</label>
          <select id="ed-group" class="input" value={p.groupId} onChange={(e) => p.onGroup(e.currentTarget.value)}>
            {p.groups.map((g) => <option key={g.id} value={g.id}>{g.label}</option>)}
          </select>
        </div>
      )}
      <div class="field">
        <label for="ed-user">Username</label>
        <input id="ed-user" class="input" autoComplete="off" spellcheck={false} value={f.username} onInput={(e) => set("username", e.currentTarget.value)} />
      </div>
      <div class="field">
        <label for="ed-pass">Password</label>
        <PasswordInput id="ed-pass" value={f.password} onInput={(v) => set("password", v)} resetKey={f.id} />
        <button type="button" class="btn small" aria-expanded={generating} onClick={() => setGenerating((g) => !g)}><Icon name="dice" />Generate…</button>
        {generating && <Generator onUse={(v) => { set("password", v); setGenerating(false); }} onClose={() => setGenerating(false)} />}
      </div>
      <div class="field">
        <label for="ed-url">URL</label>
        <input id="ed-url" class="input" autoComplete="off" spellcheck={false} value={f.url} onInput={(e) => set("url", e.currentTarget.value)} />
      </div>
      <div class="field">
        <label for="ed-notes">Notes</label>
        <textarea id="ed-notes" class="textarea" value={f.notes} onInput={(e) => set("notes", e.currentTarget.value)} />
      </div>
      <div class="field">
        <span class="label">One-Time Code</span>
        <span class="icon-row">
          <span class="muted">
            {totp === "" ? "Will be removed" : totp !== null ? "Will be set when you save" : hasTotp ? "Set up" : "Not set up"}
          </span>
          <button type="button" class="btn small" aria-expanded={settingUp} onClick={() => setSettingUp((x) => !x)}>
            {hasTotp ? "Change…" : "Set Up…"}
          </button>
          {hasTotp && <button type="button" class="btn small" onClick={() => { setTotp(""); setSettingUp(false); }}>Remove</button>}
        </span>
        {settingUp && (
          <div class="gen" role="group" aria-label="Set up the one-time code">
            <label for="ed-totp">Secret key or otpauth:// link</label>
            <textarea
              id="ed-totp" class="textarea" rows={2} spellcheck={false} autoComplete="off" autoFocus value={totpText}
              placeholder="JBSW Y3DP EHPK 3PXP  or  otpauth://totp/…" onInput={(e) => setTotpText(e.currentTarget.value)}
            />
            <p class="inline-error" role="alert">{totpError}</p>
            <div class="row-line">
              <button type="button" class="btn small" onClick={() => void readQr("file")}>QR Code from Image…</button>
              <button type="button" class="btn small" onClick={() => void readQr("clipboard")}>Paste QR Code</button>
            </div>
            <div class="row-line">
              <button type="button" class="btn small primary" disabled={!totpText.trim()} onClick={() => void applyTotp()}>Use</button>
              <button type="button" class="btn small" onClick={() => { setSettingUp(false); setTotpError(""); }}>Cancel</button>
            </div>
          </div>
        )}
      </div>
      <fieldset class="custom">
        <legend>Custom fields</legend>
        {f.custom_fields.map((c, i) => (
          <div class="custom-row" key={i}>
            <input
              class="input" aria-label={`Field ${i + 1} name`} placeholder="Name" value={c.key} spellcheck={false}
              ref={i === f.custom_fields.length - 1 ? lastRow : undefined}
              onInput={(e) => setField(i, { key: e.currentTarget.value })}
            />
            <input
              class="input" aria-label={`Field ${i + 1} value`} placeholder="Value" autoComplete="off" spellcheck={false}
              type={(c.protected ? "password" : "text") as "text"} value={c.value}
              onInput={(e) => setField(i, { value: e.currentTarget.value })}
            />
            <label class="check">
              <input type="checkbox" checked={c.protected} onChange={(e) => setField(i, { protected: e.currentTarget.checked })} />
              Protect
            </label>
            <IconButton icon="close" label={`Remove field ${c.key || i + 1}`} onClick={() => set("custom_fields", f.custom_fields.filter((_, j) => j !== i))} />
          </div>
        ))}
        <button
          type="button" class="btn small"
          onClick={() => { set("custom_fields", [...f.custom_fields, { key: "", value: "", protected: false }]); setTimeout(() => lastRow.current?.focus(), 0); }}
        >
          <Icon name="plus" />Add field
        </button>
      </fieldset>
      <div class="field">
        <label for="ed-tags">Tags</label>
        <input id="ed-tags" class="input" placeholder="Separate with commas" value={tags} spellcheck={false} onInput={(e) => setTags(e.currentTarget.value)} />
      </div>
      <p class="inline-error" role="alert">{error}</p>
      {discarding && (
        <div class="confirm" role="group" aria-label="Discard changes">
          <span>Discard changes?</span>
          <button type="button" class="btn small danger" onClick={p.onCancel}>Discard</button>
          <button type="button" class="btn small" autoFocus onClick={() => setDiscarding(false)}>Keep editing</button>
        </div>
      )}
      <div class="editor-actions">
        <button class="btn primary" type="submit" disabled={busy}>{busy ? "Saving…" : "Save"} <kbd>Ctrl+S</kbd></button>
        <button class="btn" type="button" onClick={p.onCancel}>Cancel <kbd>Esc</kbd></button>
      </div>
    </form>
  );
}
