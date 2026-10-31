import { useEffect, useState } from "preact/hooks";
import { api, GroupNode } from "../api";
import { Browser } from "./Browser";
import { Horizon } from "./Horizon";
import { Unlock } from "./Unlock";

export function App() {
  const [tree, setTree] = useState<GroupNode | null>(null);
  // After a webview reload the backend may still hold an open database.
  useEffect(() => {
    api.state().then((s) => (s === "unlocked" ? api.tree().then(setTree) : undefined)).catch(() => {});
  }, []);
  // Unmounting Browser drops every decrypted value held in component state.
  return (
    <>
      <Horizon vault={!!tree} />
      {tree ? <Browser initial={tree} onLocked={() => setTree(null)} /> : <Unlock onOpen={setTree} />}
    </>
  );
}
