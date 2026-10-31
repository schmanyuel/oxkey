import { useEffect, useState } from "preact/hooks";

const AUTO_HIDE_MS = 10_000;

/** A reveal toggle that hides the secret again after 10 s. `reset` hides when the subject changes. */
export function useReveal(reset?: unknown): [boolean, () => void] {
  const [shown, setShown] = useState(false);
  useEffect(() => setShown(false), [reset]);
  useEffect(() => {
    if (!shown) return;
    const t = setTimeout(() => setShown(false), AUTO_HIDE_MS);
    return () => clearTimeout(t);
  }, [shown]);
  return [shown, () => setShown((s) => !s)];
}
