import { useEffect, useState } from "preact/hooks";
import { ask } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, GroupNode, Settings as Prefs } from "../api";
import { Browser } from "./Browser";
import { Horizon } from "./Horizon";
import { Settings } from "./Settings";
import { Unlock } from "./Unlock";

export function App() {
  const [tree, setTree] = useState<GroupNode | null>(null);
  const [settings, setSettings] = useState(false);
  const [prefs, setPrefs] = useState<Prefs | null>(null);
  useEffect(() => { api.settings().then(setPrefs).catch(() => {}); }, []);
  // After a webview reload the backend may still hold an open database.
  useEffect(() => {
    api.state().then((s) => (s === "unlocked" ? api.tree().then(setTree) : undefined)).catch(() => {});
  }, []);
  // The backend locks on idle.
  useEffect(() => {
    const un = listen("locked", () => setTree(null));
    return () => void un.then((f) => f());
  }, []);
  useEffect(() => {
    const un = listen<string>("close-failed", async (e) => {
      if (await ask(`${e.payload}\n\nQuit without saving?`, { kind: "warning" })) void api.forceQuit();
    });
    return () => void un.then((f) => f());
  }, []);
  // Unmounting Browser drops every decrypted value held in component state.
  return (
    <>
      <Horizon vault={!!tree} />
      {tree ? <Browser initial={tree} autosave={prefs?.autosave ?? true} onLocked={() => setTree(null)} onSettings={() => setSettings(true)} /> : <Unlock onOpen={setTree} onSettings={() => setSettings(true)} />}
      <Settings open={settings} prefs={prefs} onPrefs={setPrefs} onClose={() => setSettings(false)} />
    </>
  );
}
