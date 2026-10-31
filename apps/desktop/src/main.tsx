import { render } from "preact";
import { App } from "./components/App";
import { Quick } from "./components/Quick";
import "./tokens.css";
import "./base.css";
import "./horizon.css";
import "./unlock.css";
import "./browser.css";

async function start() {
  // Dev-only preview without the Rust backend: http://localhost:1420/?mock
  if (import.meta.env.DEV && new URLSearchParams(location.search).has("mock")) {
    await (await import("./dev-mock")).install();
  }
  render(location.hash === "#quick" ? <Quick /> : <App />, document.getElementById("app")!);
}
void start();
