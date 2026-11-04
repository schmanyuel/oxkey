// True when the password contains the site's own name ("Github.2026" on github.com): the first
// thing anyone guessing tries. Every host label but the last (the TLD) and "www" counts, so
// "login.github.com" and "github.co.uk" both catch "github". Short labels (< 4) would match by accident.
export function mentionsSite(url, password) {
  let host;
  try { host = new URL(url).hostname.toLowerCase(); } catch { return false; }
  if (/^[\d.]+$/.test(host) || host.includes(':')) return false; // an IP address has no name
  const pw = password.toLowerCase();
  return host.split('.').slice(0, -1).some((label) => label !== 'www' && label.length >= 4 && pw.includes(label));
}
