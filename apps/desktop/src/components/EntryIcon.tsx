import { useEffect, useState } from "preact/hooks";
import { api, EntryIcon as Ic } from "../api";
import { Icon, IconName } from "./Icon";

/** KeePass' 69 built-in icons in index order, as the closest glyphs we draw (same idea as the Mac's SF Symbol table). */
export const BUILTIN: IconName[] = [
  "key", "globe", "alert", "server", "star", "person", "code", "edit", "wifi", "person",
  "doc", "doc", "wifi", "key", "bolt", "doc", "star", "download", "server", "mail",
  "gear", "clip", "doc", "server", "bolt", "download", "server", "server", "help", "lock",
  "code", "doc", "stack", "arrowRight", "gear", "server", "stack", "bank", "server", "clock",
  "mail", "flag", "server", "trash", "doc", "clock", "help", "stack", "folder", "folder",
  "folderPlus", "lock", "lock", "check", "edit", "doc", "doc", "list", "person", "gear",
  "house", "star", "leaf", "leaf", "globe", "doc", "bank", "check", "chat",
];

const cache = new Map<string, string>();
/** Dropped when the vault locks, so no database content outlives the session in the webview. */
export const clearIconCache = () => cache.clear();

function useCustom(id: string | null): string | null {
  const [url, setUrl] = useState<string | null>(id ? cache.get(id) ?? null : null);
  useEffect(() => {
    if (!id) return setUrl(null);
    const hit = cache.get(id);
    if (hit) return setUrl(hit);
    let live = true;
    api.customIcon(id).then((u) => { cache.set(id, u); if (live) setUrl(u); }).catch(() => {});
    return () => { live = false; };
  }, [id]);
  return url;
}

export const isDefaultIcon = (i: Ic) => "Builtin" in i && (i.Builtin.index === 0 || i.Builtin.index === 48);

/** The entry's icon: a custom image, a built-in glyph, or (for the default key) a letter tile like the Mac. */
export function EntryIcon({ icon, title, size = "" }: { icon: Ic; title: string; size?: "large" | "small" | "" }) {
  const custom = useCustom("Custom" in icon ? icon.Custom.id : null);
  if ("Custom" in icon && custom) {
    return <span class={`tile img ${size}`} aria-hidden="true"><img src={custom} alt="" /></span>;
  }
  if ("Builtin" in icon && icon.Builtin.index !== 0) {
    return <span class={`tile glyph ${size}`} aria-hidden="true"><Icon name={BUILTIN[icon.Builtin.index] ?? "key"} /></span>;
  }
  return <span class={`tile ${size}`} aria-hidden="true">{(title.trim()[0] ?? "?").toUpperCase()}</span>;
}
