// Builds the static site into dist/website/: English at /, German at /de/. No dependencies.
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import links from "./site.config.mjs";
import de from "./src/content/de.mjs";
import en from "./src/content/en.mjs";
import { render, renderPrivacy } from "./src/page.mjs";

const root = fileURLToPath(new URL(".", import.meta.url));
export const OUT = fileURLToPath(new URL("../dist/website/", import.meta.url));

export function build(out = OUT) {
  rmSync(out, { recursive: true, force: true });
  mkdirSync(`${out}de`, { recursive: true });
  mkdirSync(`${out}assets`, { recursive: true });
  writeFileSync(`${out}index.html`, render(en, de, links));
  writeFileSync(`${out}de/index.html`, render(de, en, links));
  mkdirSync(`${out}privacy`, { recursive: true });
  mkdirSync(`${out}de/datenschutz`, { recursive: true });
  writeFileSync(`${out}privacy/index.html`, renderPrivacy(en, de, links));
  writeFileSync(`${out}de/datenschutz/index.html`, renderPrivacy(de, en, links));
  cpSync(`${root}src/styles.css`, `${out}assets/styles.css`);
  cpSync(`${root}src/main.js`, `${out}assets/main.js`);
  cpSync(`${root}src/quick-search.mjs`, `${out}assets/quick-search.mjs`);
  cpSync(`${root}src/assets/logo.svg`, `${out}assets/logo.svg`);
  return out;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) console.log(`built ${build()}`);
