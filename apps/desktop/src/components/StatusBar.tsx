import { Icon } from "./Icon";

export type SaveState = "saved" | "saving" | "unsaved" | "failed";
export interface Notice { text: string; error?: boolean }

const LABEL: Record<SaveState, string> = {
  saved: "Saved",
  saving: "Saving…",
  unsaved: "Unsaved changes",
  failed: "Not saved",
};

export function SaveBanner({ message, onRetry, onCopy, busy }: { message: string; onRetry: () => void; onCopy: () => void; busy: boolean }) {
  return (
    <div class="banner" role="alert">
      <Icon name="alert" />
      <span class="banner-text"><strong>Your changes are not saved.</strong> {message}</span>
      <button class="btn small" onClick={onRetry} disabled={busy}>{busy ? "Retrying…" : "Retry"}</button>
      <button class="btn small" onClick={onCopy}>Save a Copy…</button>
    </div>
  );
}

export function StatusBar(p: { state: SaveState; notice: Notice | null; helpOpen: boolean; onHelp: () => void }) {
  return (
    <footer class="status">
      <span class={`save-state ${p.state}`} role="status">
        <span class="dot" aria-hidden="true" />{LABEL[p.state]}
      </span>
      <span class={`notice${p.notice?.error ? " error" : ""}`} role="status" aria-live="polite">{p.notice?.text}</span>
      <span class="hints-line muted">
        <kbd>Ctrl+F</kbd> search · <kbd>Ctrl+N</kbd> new · <kbd>Ctrl+L</kbd> lock
      </span>
      <button class="btn quiet small" aria-expanded={p.helpOpen} aria-controls="shortcuts" onClick={p.onHelp}>
        <Icon name="help" />Shortcuts
      </button>
    </footer>
  );
}

const KEYS: [string, string][] = [
  ["Ctrl+F", "Search"], ["Ctrl+N", "New entry"], ["Ctrl+S", "Save now"], ["Ctrl+L", "Lock"],
  ["Ctrl+C", "Copy password of the selected entry"], ["Ctrl+B", "Copy user name"],
  ["↑ ↓", "Move through the list"], ["Enter", "Edit the selected entry"],
  ["F2", "Rename the selected group"], ["Esc", "Close the editor or clear the search"],
];

export function Shortcuts() {
  return (
    <div id="shortcuts" class="shortcuts" role="region" aria-label="Keyboard shortcuts">
      <dl>
        {KEYS.map(([k, d]) => <div key={k}><dt><kbd>{k}</kbd></dt><dd>{d}</dd></div>)}
      </dl>
    </div>
  );
}
