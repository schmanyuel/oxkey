import { render } from "preact";
import { useState } from "preact/hooks";
import { api, ApiError, GroupNode } from "./api";
import "./style.css";

function Unlock({ onOpen }: { onOpen: (tree: GroupNode) => void }) {
  const [path, setPath] = useState("");
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(e: Event) {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      onOpen(await api.unlock(path, password, null));
      setPassword("");
    } catch (err) {
      setError((err as ApiError).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <form class="unlock" onSubmit={submit}>
      <h1>Oxkey</h1>
      <label>
        Database
        <input value={path} onInput={(e) => setPath(e.currentTarget.value)} required />
      </label>
      <label>
        Master password
        <input
          type="password"
          value={password}
          onInput={(e) => setPassword(e.currentTarget.value)}
        />
      </label>
      {error && <p class="error" role="alert">{error}</p>}
      <button disabled={busy}>{busy ? "Unlocking…" : "Unlock"}</button>
    </form>
  );
}

function Group({ node }: { node: GroupNode }) {
  return (
    <li>
      {node.name}
      <ul>
        {node.children.map((c) => <Group key={c.id} node={c} />)}
        {node.entries.map((e) => <li key={e.id}>{e.title}</li>)}
      </ul>
    </li>
  );
}

function App() {
  const [tree, setTree] = useState<GroupNode | null>(null);

  async function lock() {
    await api.lock();
    setTree(null);
  }

  if (!tree) return <Unlock onOpen={setTree} />;
  return (
    <main>
      <button onClick={lock}>Lock</button>
      <ul><Group node={tree} /></ul>
    </main>
  );
}

render(<App />, document.getElementById("app")!);
