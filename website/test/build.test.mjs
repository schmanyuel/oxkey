import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import links from "../site.config.mjs";
import { build } from "../build.mjs";
import { render } from "../src/page.mjs";
import de from "../src/content/de.mjs";
import en from "../src/content/en.mjs";

const out = build(mkdtempSync(join(tmpdir(), "oxkey-site-")) + "/");
after(() => rmSync(out, { recursive: true, force: true }));
const page = (p) => readFileSync(join(out, p), "utf8");

// Same keys and list lengths in both languages, so neither page silently loses a block.
function shape(v) {
  if (Array.isArray(v)) return v.map(shape);
  if (v && typeof v === "object") return Object.fromEntries(Object.keys(v).sort().map((k) => [k, shape(v[k])]));
  return typeof v;
}

test("German and English content have the same shape", () => {
  assert.deepEqual(shape(en), shape(de));
});

test("builds both languages with their assets", () => {
  for (const f of ["index.html", "en/index.html", "assets/styles.css", "assets/main.js", "assets/logo.svg"]) {
    assert.ok(existsSync(join(out, f)), f);
  }
  assert.match(page("index.html"), /<html lang="de">/);
  assert.match(page("en/index.html"), /<html lang="en">/);
  assert.match(page("index.html"), /href="\/en\/" hreflang="en"/);
  assert.match(page("en/index.html"), /href="\/" hreflang="de"/);
});

test("every in-page link points at an element on that page", () => {
  const placeholders = new Set(Object.values(links).filter((h) => h.startsWith("#") && h !== "#download"));
  for (const f of ["index.html", "en/index.html"]) {
    const html = page(f);
    const ids = new Set([...html.matchAll(/ id="([^"]+)"/g)].map((m) => m[1]));
    for (const [, target] of html.matchAll(/href="#([^"]+)"/g)) {
      if (placeholders.has(`#${target}`)) continue;
      assert.ok(ids.has(target), `${f}: #${target} has no element`);
    }
  }
});

test("pages load nothing from other hosts", () => {
  for (const f of ["index.html", "en/index.html"]) {
    assert.doesNotMatch(page(f), /<(script|link|img)[^>]+(src|href)="https?:/);
  }
  assert.doesNotMatch(page("assets/styles.css"), /url\(|@font-face|@import/);
});

test("copy is escaped", () => {
  const html = render({ ...de, hero: { ...de.hero, sub: '<script>"x"</script>' } }, en, links);
  assert.match(html, /&lt;script&gt;&quot;x&quot;&lt;\/script&gt;/);
  assert.doesNotMatch(html, /<script>"x"/);
});
