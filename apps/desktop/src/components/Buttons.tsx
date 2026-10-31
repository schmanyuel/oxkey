import { useEffect, useState } from "preact/hooks";
import { Icon, IconName } from "./Icon";

export function IconButton(p: {
  icon: IconName; label: string; onClick: () => void; disabled?: boolean; pressed?: boolean; small?: boolean; title?: string;
}) {
  return (
    <button
      type="button"
      class={`btn quiet icon-only${p.small ? " small" : ""}`}
      aria-label={p.label}
      title={p.title ?? p.label}
      aria-pressed={p.pressed}
      disabled={p.disabled}
      onClick={p.onClick}
    >
      <Icon name={p.icon} />
    </button>
  );
}

/** Calls `run` (which copies in Rust); shows a check for a moment when it worked. */
export function CopyButton({ label, run }: { label: string; run: () => Promise<boolean> }) {
  const [done, setDone] = useState(false);
  useEffect(() => {
    if (!done) return;
    const t = setTimeout(() => setDone(false), 1500);
    return () => clearTimeout(t);
  }, [done]);
  return (
    <IconButton
      small
      icon={done ? "check" : "copy"}
      label={label}
      onClick={async () => setDone(await run())}
    />
  );
}
