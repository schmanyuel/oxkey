import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "preact/hooks";
import { api, errorOf } from "../api";
import { BUILTIN } from "./EntryIcon";
import { Icon } from "./Icon";

/** What the user picked; applied when the entry is saved (or at once for a group). */
export type IconChoice = { builtin: number } | { image: string } | { png: string };

/** The 69 KeePass icons as a grid, plus a PNG file for entries (the core takes up to 256 KB). */
export function IconPicker({ current, allowImage, url = "", onPick, onClose }: {
  current: number | null; allowImage: boolean; /** The entry's URL field, for Download Favicon. */ url?: string;
  onPick: (c: IconChoice) => void; onClose: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const site = /^https?:\/\/[^\s/]+/i.test(url.trim());
  async function favicon() {
    setBusy(true);
    setError("");
    try { onPick({ png: await api.fetchFavicon(url) }); } catch (e) { setError(errorOf(e).message); }
    setBusy(false);
  }
  async function chooseImage() {
    const path = await open({ filters: [{ name: "PNG image", extensions: ["png"] }] });
    if (path) onPick({ image: path });
  }
  return (
    <div class="icon-picker gen" role="group" aria-label="Choose an icon">
      <div class="icon-grid">
        {BUILTIN.map((name, i) => (
          <button
            key={i} type="button" class={`icon-cell${current === i ? " on" : ""}`} aria-label={`Icon ${i + 1}`}
            aria-pressed={current === i} onClick={() => onPick({ builtin: i })}
          >
            <Icon name={name} />
          </button>
        ))}
      </div>
      <div class="row-line">
        {allowImage && <button type="button" class="btn small" onClick={() => void chooseImage()}>Choose Image…</button>}
        {allowImage && (
          <button type="button" class="btn small" disabled={!site || busy} title="Contacts the website to fetch its icon" onClick={() => void favicon()}>
            {busy ? "Downloading…" : "Download Favicon"}
          </button>
        )}
        <button type="button" class="btn small" onClick={onClose}>Close</button>
      </div>
      <p class="inline-error" role="alert">{error}</p>
    </div>
  );
}
