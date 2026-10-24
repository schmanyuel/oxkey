//! Matching entries to the website a password is requested for: the host plus a non-default
//! port (macOS AutoFill, the browser extension, later Android).

use std::net::{Ipv4Addr, Ipv6Addr};

/// A website: host and port. Two ports on the same host are different sites.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Site {
    /// Lowercase, ASCII (punycode) form, without trailing dot and without a leading `www.`.
    pub host: String,
    /// `None` is the default port of the scheme.
    pub port: Option<u16>,
}

impl Site {
    /// `example.com`, `host:5005`, `[::1]:8443`, `::1`.
    pub fn label(&self) -> String {
        match (self.host.contains(':'), self.port) {
            (_, None) => self.host.clone(),
            (true, Some(p)) => format!("[{}]:{p}", self.host),
            (false, Some(p)) => format!("{}:{p}", self.host),
        }
    }
}

/// The site of a web URL or a bare domain. `None` for anything that is not a web address: other
/// schemes (`cmd://`, `ftp://`), KeePass placeholders (`{REF:...}`), empty or invalid hosts and
/// invalid ports. A port is the default (`None`) if it is 80 for `http`, 443 for `https`, and
/// either for a bare domain.
pub(crate) fn url_site(url: &str) -> Option<Site> {
    let url = url.trim();
    // placeholders resolve to other entries' fields; not resolved here
    if url.contains('{') {
        return None;
    }
    let (default_ports, rest): (&[u16], &str) = match url.split_once("://") {
        Some((scheme, rest)) => match scheme.to_ascii_lowercase().as_str() {
            "http" => (&[80], rest),
            "https" => (&[443], rest),
            _ => return None,
        },
        None => (&[80, 443], url),
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let (host, port) = match host_port.strip_prefix('[') {
        // IPv6 literal: [::1]:8080
        Some(v6) => {
            let (host, after) = v6.split_once(']')?;
            host.parse::<Ipv6Addr>().ok()?;
            let port = match after {
                "" => "",
                _ => after.strip_prefix(':')?,
            };
            (host.to_lowercase(), port)
        }
        None => {
            let (host, port) = host_port.split_once(':').unwrap_or((host_port, ""));
            let host = idna::domain_to_ascii(host.trim_end_matches('.')).ok()?;
            let valid = !host.is_empty()
                && host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
            if !valid {
                return None;
            }
            (host.strip_prefix("www.").unwrap_or(&host).to_string(), port)
        }
    };
    let port = if port.is_empty() {
        None
    } else if port.bytes().all(|b| b.is_ascii_digit()) {
        Some(port.parse::<u16>().ok()?)
    } else {
        return None;
    };
    Some(Site {
        host,
        port: port.filter(|p| !default_ports.contains(p)),
    })
}

/// True if an entry for `entry` fits a page on `page`: `host_matches` on the hosts and the same
/// port.
pub(crate) fn site_matches(entry: &Site, page: &Site) -> bool {
    host_matches(&entry.host, &page.host) && entry.port == page.port
}

/// The URL for a new entry saved from `url`: `scheme://host[:port]` (`https` for a bare domain),
/// without `www.`, path and query.
#[allow(dead_code)] // used by the browser bridge
pub(crate) fn new_entry_url(url: &str) -> Option<String> {
    let site = url_site(url)?;
    let scheme = url
        .trim()
        .split_once("://")
        .map_or("https".to_string(), |(s, _)| s.to_ascii_lowercase());
    Some(format!("{scheme}://{}", site.label()))
}

/// True if an entry for `entry_host` fits a request for `service_host` (the hosts of `url_site`s):
/// the same host, or `entry_host` is a parent domain (`example.com` fits `login.example.com`).
/// A single label (`com`) and IP addresses only fit themselves.
pub(crate) fn host_matches(entry_host: &str, service_host: &str) -> bool {
    if entry_host == service_host {
        return true;
    }
    let is_ip = |h: &str| h.contains(':') || h.parse::<Ipv4Addr>().is_ok();
    entry_host.contains('.')
        && !is_ip(entry_host)
        && !is_ip(service_host)
        && service_host
            .strip_suffix(entry_host)
            .is_some_and(|sub| sub.ends_with('.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(host: &str, port: Option<u16>) -> Option<Site> {
        Some(Site { host: host.into(), port })
    }

    #[test]
    fn url_site_reads_web_addresses_and_bare_domains() {
        let host = |u| url_site(u).map(|s| s.host);
        assert_eq!(host("https://Login.Example.com/path?q=1#x"), Some("login.example.com".into()));
        assert_eq!(host("www.example.com/login"), Some("example.com".into()));
        assert_eq!(host("example.com."), Some("example.com".into()));
        assert_eq!(host("192.168.1.1:80"), Some("192.168.1.1".into()));
        assert_eq!(host("cmd://putty.exe"), None);
        assert_eq!(host("{REF:U@I:0000}"), None);
        assert_eq!(host("not a url"), None);
        assert_eq!(host(""), None);
    }

    #[test]
    fn url_site_reads_explicit_and_default_ports() {
        assert_eq!(url_site("https://host.ts.net:5005/x"), site("host.ts.net", Some(5005)));
        assert_eq!(url_site("http://host.ts.net:4005"), site("host.ts.net", Some(4005)));
        assert_eq!(url_site("HTTPS://Example.com:443/login"), site("example.com", None));
        assert_eq!(url_site("http://example.com:80"), site("example.com", None));
        assert_eq!(url_site("http://example.com:443"), site("example.com", Some(443)));
        assert_eq!(url_site("https://example.com:80"), site("example.com", Some(80)));
        assert_eq!(url_site("example.com"), site("example.com", None));
        assert_eq!(url_site("example.com:443"), site("example.com", None));
        assert_eq!(url_site("example.com:8443"), site("example.com", Some(8443)));
        assert_eq!(url_site("https://[::1]:8443/"), site("::1", Some(8443)));
        assert_eq!(url_site("https://[::1]/"), site("::1", None));
        assert_eq!(url_site("http://user:pw@example.com:8080/"), site("example.com", Some(8080)));
        assert_eq!(url_site("https://example.com:/"), site("example.com", None));
        assert_eq!(url_site("https://example.com:99999/"), None);
        assert_eq!(url_site("https://example.com:12ab/"), None);
    }

    #[test]
    fn url_site_normalizes_idn_to_ascii() {
        assert_eq!(url_site("https://bücher.de"), url_site("https://xn--bcher-kva.de"));
        assert_eq!(url_site("https://bücher.de").unwrap().host, "xn--bcher-kva.de");
    }

    #[test]
    fn site_matches_compares_ports() {
        let m = |e: &str, p: &str| site_matches(&url_site(e).unwrap(), &url_site(p).unwrap());
        assert!(m("https://host.ts.net:5005", "https://host.ts.net:5005/a"));
        assert!(!m("https://host.ts.net:5005", "https://host.ts.net:4005"));
        assert!(!m("https://host.ts.net:5005", "https://host.ts.net"));
        assert!(!m("https://host.ts.net", "https://host.ts.net:5005"));
        assert!(m("example.com", "https://example.com:443"));
        assert!(m("https://example.com:443", "https://login.example.com"));
        assert!(m("example.com:8443", "https://login.example.com:8443"));
        assert!(!m("example.com:8443", "https://login.example.com"));
        assert!(m("https://[::1]:8443", "https://[::1]:8443/x"));
        assert!(!m("https://[::1]:8443", "https://[::1]:8444"));
        assert!(!m("192.168.1.1:8080", "192.168.1.1"));
    }

    #[test]
    fn labels_and_new_entry_urls_keep_the_port() {
        assert_eq!(url_site("https://host.ts.net:5005/x").unwrap().label(), "host.ts.net:5005");
        assert_eq!(url_site("https://www.example.com:443").unwrap().label(), "example.com");
        assert_eq!(url_site("https://[::1]:8443").unwrap().label(), "[::1]:8443");
        assert_eq!(url_site("https://[::1]").unwrap().label(), "::1");
        assert_eq!(new_entry_url("https://host.ts.net:5005/login?x=1"), Some("https://host.ts.net:5005".into()));
        assert_eq!(new_entry_url("HTTP://Example.com/a"), Some("http://example.com".into()));
        assert_eq!(new_entry_url("example.com"), Some("https://example.com".into()));
        assert_eq!(new_entry_url("cmd://x"), None);
    }

    #[test]
    fn host_matches_same_host_and_parent_domains_only() {
        assert!(host_matches("example.com", "example.com"));
        assert!(host_matches("example.com", "login.example.com"));
        assert!(!host_matches("login.example.com", "example.com"));
        assert!(!host_matches("example.com", "badexample.com"));
        assert!(!host_matches("com", "example.com"));
        assert!(!host_matches("168.1.1", "192.168.1.1"));
        assert!(host_matches("192.168.1.1", "192.168.1.1"));
        assert!(host_matches("localhost", "localhost"));
    }
}
