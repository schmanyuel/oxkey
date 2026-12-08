// Builds the static site into dist/website/: German at /, English at /en/. No dependencies.
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import links from "./site.config.mjs";
import de from "./src/content/de.mjs";
import en from "./src/content/en.mjs";
import { render } from "./src/page.mjs";

const root = fileURLToPath(new URL(".", import.meta.url));
export const OUT = fileURLToPath(new URL("../dist/website/", import.meta.url));

export function build(out = OUT) {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(`${out}en`, { recursive: true });
  mkdirSync(`${out}assets`, { recursive: true });
  writeFileSync(`${out}index.html`, render(de, en, links));
  writeFileSync(`${out}en/index.html`, render(en, de, links));
  cpSync(`${root}src/styles.css`, `${out}assets/styles.css`);
  cpSync(`${root}src/main.js`, `${out}assets/main.js`);
  cpSync(`${root}src/quick-search.mjs`, `${out}assets/quick-search.mjs`);
  cpSync(`${root}src/assets/logo.svg`, `${out}assets/logo.svg`);
  return out;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) console.log(`built ${build()}`);
