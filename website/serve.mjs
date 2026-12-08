// Local preview: rebuilds on every change in website/ and serves dist/website/ on PORT (default 4321).
import { watch, readFileSync, existsSync, statSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const port = Number(process.env.PORT) || 4321;
const types = { ".html": "text/html; charset=utf-8", ".css": "text/css", ".js": "text/javascript", ".mjs": "text/javascript", ".svg": "image/svg+xml", ".woff2": "font/woff2" };

const out = fileURLToPath(new URL("../dist/website/", import.meta.url));
// A fresh process per build, so edits to content and templates show up.
const rebuild = () => {
  try {
    execFileSync(process.execPath, [join(root, "build.mjs")], { stdio: "inherit" });
  } catch {
    // build.mjs already printed the error
  }
};
rebuild();
let timer;
watch(root, { recursive: true }, () => {
  clearTimeout(timer);
  timer = setTimeout(rebuild, 80);
});

createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^(\.\.[/\\])+/, "");
  let file = join(out, path);
  if (existsSync(file) && statSync(file).isDirectory()) file = join(file, "index.html");
  if (!file.startsWith(out) || !existsSync(file)) {
    res.writeHead(404).end("not found");
    return;
  }
  res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
  res.end(readFileSync(file));
}).listen(port, () => console.log(`http://localhost:${port}/`));
