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
  for (const f of ["index.html", "de/index.html", "assets/styles.css", "assets/main.js", "assets/logo.svg"]) {
    assert.ok(existsSync(join(out, f)), f);
  }
  assert.match(page("index.html"), /<html lang="en">/);
  assert.match(page("de/index.html"), /<html lang="de">/);
  assert.match(page("index.html"), /href="\/de\/" hreflang="de"/);
  assert.match(page("de/index.html"), /href="\/" hreflang="en"/);
});

test("every in-page link points at an element on that page", () => {
  const placeholders = new Set(Object.values(links).filter((h) => h.startsWith("#") && h !== "#download"));
  for (const f of ["index.html", "de/index.html"]) {
    const html = page(f);
    const ids = new Set([...html.matchAll(/ id="([^"]+)"/g)].map((m) => m[1]));
    for (const [, target] of html.matchAll(/href="#([^"]+)"/g)) {
      if (placeholders.has(`#${target}`)) continue;
      assert.ok(ids.has(target), `${f}: #${target} has no element`);
    }
  }
});

test("pages load nothing from other hosts", () => {
  for (const f of ["index.html", "de/index.html"]) {
    assert.doesNotMatch(page(f), /<(script|link|img)[^>]+(src|href)="https?:/);
  }
  assert.doesNotMatch(page("assets/styles.css"), /url\(|@font-face|@import/);
});

test("copy is escaped", () => {
  const html = render({ ...de, hero: { ...de.hero, sub: '<script>"x"</script>' } }, en, links);
  assert.match(html, /&lt;script&gt;&quot;x&quot;&lt;\/script&gt;/);
  assert.doesNotMatch(html, /<script>"x"/);
});

test("quick search finds by name, user and group, names first", async () => {
  const { filter } = await import("../src/quick-search.mjs");
  const e = de.quickSearch.entries;
  const names = (q) => filter(e, q).map((i) => e[i][0]);
  assert.deepEqual(names("github"), ["GitHub", "GitHub Enterprise", "GitHub Gist"]);
  assert.deepEqual(names("STEAM"), ["Steam"]);
  assert.deepEqual(names("finanzen"), ["Bank", "PayPal"]);
  assert.deepEqual(names("example.org paypal"), ["PayPal"]);
  assert.deepEqual(names("nichts-davon"), []);
  assert.equal(names("  ").length, e.length);
});

test("one-time codes look real and change every 30 seconds", async () => {
  const { code } = await import("../src/quick-search.mjs");
  const t = 1_700_000_000_000;
  assert.match(code("GitHub", "totp", t), /^\d{3} \d{3}$/);
  assert.match(code("Steam", "steam", t), /^[2-9BCDFGHJKMNPQRTVWXY]{5}$/);
  const start = t - (t % 30000);
  assert.equal(code("GitHub", "totp", start), code("GitHub", "totp", start + 29_999));
  assert.notEqual(code("GitHub", "totp", start), code("GitHub", "totp", start + 30_000));
});

test("the search data in the page parses and contains no raw '<'", () => {
  const html = page("de/index.html");
  const json = html.match(/<script type="application\/json" data-qs-data>(.*?)<\/script>/s)[1];
  assert.doesNotMatch(json, /</);
  assert.equal(JSON.parse(json).entries.length, de.quickSearch.entries.length);
});

test("the main buttons lead to GitHub, not to a download", () => {
  for (const f of ["index.html", "de/index.html"]) {
    const html = page(f);
    assert.doesNotMatch(html, /href="#download"/);
    assert.equal([...html.matchAll(new RegExp(`class="btn[^"]*" href="${links.source}"`, "g"))].length, 4, f);
  }
});

test("each language has a privacy page, and there is no imprint", () => {
  for (const [home, privacy, t] of [["index.html", "privacy/index.html", en], ["de/index.html", "de/datenschutz/index.html", de]]) {
    assert.ok(page(home).includes(`href="${t.privacy.path}"`), home);
    assert.match(page(privacy), /Vercel/);
    assert.doesNotMatch(page(home), /href="#(impressum|datenschutz)"/);
    assert.doesNotMatch(page(privacy), /<(script|link|img)[^>]+(src|href)="https?:/);
  }
});
