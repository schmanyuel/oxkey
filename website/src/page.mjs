import { readFileSync } from "node:fs";
import { filter, row } from "./quick-search.mjs";

const ICONS = new URL("./assets/icons/", import.meta.url);

const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const cache = new Map();
export function icon(name, cls = "icon") {
  if (!cache.has(name)) cache.set(name, readFileSync(new URL(`${name}.svg`, ICONS), "utf8").trim());
  return cache.get(name).replace("<svg ", `<svg class="${cls}" aria-hidden="true" focusable="false" `);
}

const lines = (arr) => arr.map(esc).join("<br>");
// Replaces "{link}" in a sentence with a link; the rest is escaped.
const withLink = (text, label, href) => {
  const [a, b] = text.split("{link}");
  return `${esc(a)}<a href="${esc(href)}">${esc(label)}</a>${esc(b ?? "")}`;
};

const head = (t) => `
      <div class="section-head">
        <div class="section-title">
          <p class="eyebrow">${esc(t.eyebrow)}</p>
          <h2 id="${t.id}-title">${lines(t.title)}</h2>
        </div>
        ${t.aside ? `<p class="aside">${lines(t.aside)}</p>` : ""}
      </div>`;

const footer = (t, links) => {
  const hrefs = { ...links, privacy: t.privacy.path };
  return `  <footer class="site-footer">
    <p>${esc(t.footer.copyright)}</p>
    <nav aria-label="${esc(t.footer.label)}">
      <ul>${t.footer.links.map(([label, key]) => `<li><a href="${esc(hrefs[key])}">${esc(label)}</a></li>`).join("")}</ul>
    </nav>
  </footer>`;
};

export function render(t, other, links) {
  const sections = [t.features, t.platforms, t.security, t.faq];
  const github = (cls, label) => `<a class="${cls}" href="${esc(links.source)}"><span>${esc(label)}</span></a>`;

  return `<!doctype html>
<html lang="${t.lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${esc(t.title)}</title>
  <meta name="description" content="${esc(t.description)}">
  <meta name="theme-color" content="#0D0909">
  <meta property="og:title" content="${esc(t.title)}">
  <meta property="og:description" content="${esc(t.description)}">
  <meta property="og:type" content="website">
  <link rel="alternate" hreflang="${t.lang}" href="${t.path}">
  <link rel="alternate" hreflang="${other.lang}" href="${other.path}">
  <link rel="icon" href="/assets/logo.svg" type="image/svg+xml">
  <link rel="stylesheet" href="/assets/styles.css">
  <script src="/assets/main.js" defer></script>
  <script src="/assets/quick-search.mjs" type="module"></script>
</head>
<body>
  <a class="skip" href="#main">${esc(t.skip)}</a>
  <div class="glow glow-top" aria-hidden="true"></div>

  <header class="site-header" data-header>
    <nav class="nav" aria-label="${esc(t.nav.label)}">
      <a class="brand" href="${t.path}">
        <img src="/assets/logo.svg" alt="" width="22" height="22">
        <span>oxkey</span>
      </a>
      <ul class="nav-links" data-links>
        ${sections.map((s) => `<li><a href="#${s.id}" data-spy="${s.id}">${esc(s.nav)}</a></li>`).join("\n        ")}
        <li><a href="${esc(links.source)}">${esc(t.source)}</a></li>
      </ul>
      <div class="nav-right">
        <div class="lang" role="group" aria-label="${esc(t.nav.language)}">
          <span aria-current="true">${t.lang.toUpperCase()}</span><span class="sep" aria-hidden="true">/</span><a href="${other.path}" hreflang="${other.lang}" lang="${other.lang}">${other.lang.toUpperCase()}</a>
        </div>
        ${github("btn btn-small", t.nav.github)}
        <button class="menu-button" type="button" aria-expanded="false" aria-controls="mobile-menu" data-menu-button
          data-label-open="${esc(t.nav.menu)}" data-label-close="${esc(t.nav.close)}" aria-label="${esc(t.nav.menu)}">
          ${icon("menu")}
        </button>
      </div>
    </nav>
    <div class="mobile-menu" id="mobile-menu" hidden data-menu>
      <ul>
        ${sections.map((s) => `<li><a href="#${s.id}">${esc(s.nav)}</a></li>`).join("\n        ")}
        <li><a href="${esc(links.source)}">${esc(t.source)}</a></li>
      </ul>
      ${github("btn btn-primary btn-block", t.hero.primary)}
    </div>
  </header>

  <main id="main">
    <section class="hero" aria-labelledby="hero-title">
      <h1 id="hero-title"><span>${esc(t.hero.title[0])}</span> <span>${esc(t.hero.title[1])}</span></h1>
      <p class="hero-sub">${esc(t.hero.sub)}</p>
      <div class="hero-ctas">
        ${github("btn btn-primary", t.hero.primary)}
      </div>
      <ul class="hero-meta" aria-label="${esc(t.hero.metaLabel)}">
        ${t.hero.meta.map((m) => `<li>${esc(m)}</li>`).join("")}
      </ul>
      <div class="quick-search" role="search" aria-label="${esc(t.quickSearch.label)}" data-qs>
        <div class="qs-input">
          ${icon("search")}
          <input type="search" value="${esc(t.quickSearch.query)}" placeholder="${esc(t.quickSearch.placeholder)}"
            aria-label="${esc(t.quickSearch.inputLabel)}" role="combobox" aria-expanded="true" aria-controls="qs-list"
            aria-autocomplete="list" autocomplete="off" spellcheck="false" data-qs-input>
          <kbd>⇧⌘Space</kbd>
        </div>
        <ul class="qs-results" id="qs-list" role="listbox" aria-label="${esc(t.quickSearch.inputLabel)}" data-qs-list>
          ${filter(t.quickSearch.entries, t.quickSearch.query)
            .map((i, k) => row(t.quickSearch.entries[i], i, k === 0, t.quickSearch))
            .join("\n          ")}
        </ul>
        <p class="qs-empty" hidden data-qs-empty></p>
        <p class="visually-hidden" aria-live="polite" data-qs-status></p>
        <script type="application/json" data-qs-data>${JSON.stringify(t.quickSearch).replace(/</g, "\\u003c")}</script>
      </div>
      <p class="qs-caption">${esc(t.quickSearch.caption)}</p>
    </section>

    <section class="section" id="${t.features.id}" aria-labelledby="${t.features.id}-title">
      <div class="container">${head(t.features)}
        <ul class="feature-grid">
          ${t.features.items
            .map(
              ([ic, title, desc]) => `<li class="feature">
            <span class="icon-tile">${icon(ic)}</span>
            <div><h3>${esc(title)}</h3><p>${esc(desc)}</p></div>
          </li>`,
            )
            .join("\n          ")}
        </ul>
      </div>
    </section>

    <section class="section" id="${t.platforms.id}" aria-labelledby="${t.platforms.id}-title">
      <div class="container">${head(t.platforms)}
        <ul class="platform-grid">
          ${t.platforms.items
            .map(
              ([ic, name, tech, desc], i) => `<li class="platform${i === 0 ? " is-main" : ""}">
            <div class="platform-top">${icon(ic, "icon platform-icon")}<span class="chip">${esc(t.platforms.status)}</span></div>
            <div class="platform-name"><h3>${esc(name)}</h3><p class="tech">${esc(tech)}</p></div>
            <p class="platform-desc">${esc(desc)}</p>
          </li>`,
            )
            .join("\n          ")}
        </ul>
      </div>
    </section>

    <section class="section section-band" id="${t.security.id}" aria-labelledby="${t.security.id}-title">
      <div class="container split">
        <div class="split-left">
          <p class="eyebrow">${esc(t.security.eyebrow)}</p>
          <h2 id="${t.security.id}-title">${lines(t.security.title)}</h2>
          <p class="body">${withLink(t.security.body, t.security.bodyLink, links.securityDoc)}</p>
        </div>
        <dl class="spec">
          ${t.security.rows.map(([k, v]) => `<div><dt>${esc(k)}</dt><dd>${esc(v)}</dd></div>`).join("\n          ")}
        </dl>
      </div>
    </section>

    <section class="section" id="${t.faq.id}" aria-labelledby="${t.faq.id}-title">
      <div class="container split">
        <div class="split-left">
          <p class="eyebrow">${esc(t.faq.eyebrow)}</p>
          <h2 id="${t.faq.id}-title">${lines(t.faq.title)}</h2>
          <p class="body">${withLink(t.faq.body, t.faq.bodyLink, links.issues)}</p>
        </div>
        <div class="faq">
          ${t.faq.items
            .map(
              ([q, a], i) => `<details${i === 0 ? " open" : ""}>
            <summary><span>${esc(q)}</span>${icon("plus", "icon faq-plus")}${icon("minus", "icon faq-minus")}</summary>
            <p>${esc(a)}</p>
          </details>`,
            )
            .join("\n          ")}
        </div>
      </div>
    </section>

    <section class="final-cta" id="download" aria-labelledby="cta-title">
      <h2 id="cta-title">${esc(t.cta.title)}</h2>
      <p>${esc(t.cta.sub)}</p>
      ${github("btn btn-primary", t.hero.primary)}
    </section>
  </main>

${footer(t, links)}
  <div class="glow glow-bottom" aria-hidden="true"></div>
</body>
</html>
`;
}

export function renderPrivacy(t, other, links) {
  return `<!doctype html>
<html lang="${t.lang}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${esc(t.privacy.title)} · Oxkey</title>
  <meta name="theme-color" content="#0D0909">
  <link rel="alternate" hreflang="${other.lang}" href="${other.privacy.path}">
  <link rel="icon" href="/assets/logo.svg" type="image/svg+xml">
  <link rel="stylesheet" href="/assets/styles.css">
</head>
<body>
  <div class="glow glow-top" aria-hidden="true"></div>
  <main class="section">
    <div class="container legal">
      <p class="body"><a href="${t.path}">← Oxkey</a> · <a href="${other.privacy.path}" hreflang="${other.lang}" lang="${other.lang}">${other.lang.toUpperCase()}</a></p>
      <h2>${esc(t.privacy.title)}</h2>
      ${t.privacy.body.map((line) => `<p class="body">${esc(line)}</p>`).join("\n      ")}
    </div>
  </main>
${footer(t, links)}
</body>
</html>
`;
}
