//! Matching entries to the website a password is requested for (macOS AutoFill, later Android).

use std::net::Ipv4Addr;

/// The host of a web URL or a bare domain, lowercased, without a trailing dot and without a
/// leading `www.`. `None` for anything that is not a web address: other schemes (`cmd://`,
/// `ftp://`), KeePass placeholders (`{REF:...}`), empty or invalid hosts.
pub(crate) fn url_host(url: &str) -> Option<String> {
    let url = url.trim();
    // placeholders resolve to other entries' fields; not resolved here
    if url.contains('{') {
        return None;
    }
    let rest = match url.split_once("://") {
        Some((scheme, rest)) => {
            let scheme = scheme.to_ascii_lowercase();
            if scheme != "http" && scheme != "https" {
                return None;
            }
            rest
        }
        None => url,
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = match host_port.strip_prefix('[') {
        // IPv6 literal: [::1]:8080
        Some(v6) => v6.split_once(']')?.0,
        None => host_port.split(':').next().unwrap_or_default(),
    };
    let host = host.trim_end_matches('.').to_lowercase();
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    if !valid {
        return None;
    }
    Some(host.strip_prefix("www.").unwrap_or(&host).to_string())
}

/// True if an entry for `entry_host` fits a request for `service_host` (both from `url_host`):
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

    #[test]
    fn url_host_reads_web_addresses_and_bare_domains() {
        let host = |u| url_host(u);
        assert_eq!(
            host("https://Login.Example.com/path?q=1#x"),
            Some("login.example.com".into())
        );
        assert_eq!(
            host("http://user:pw@example.com:8080/"),
            Some("example.com".into())
        );
        assert_eq!(host("www.example.com/login"), Some("example.com".into()));
        assert_eq!(host("example.com."), Some("example.com".into()));
        assert_eq!(host("https://[::1]:8443/"), Some("::1".into()));
        assert_eq!(host("192.168.1.1:80"), Some("192.168.1.1".into()));
        assert_eq!(host("https://bücher.de"), Some("bücher.de".into()));
        assert_eq!(host("cmd://putty.exe"), None);
        assert_eq!(host("{REF:U@I:0000}"), None);
        assert_eq!(host("not a url"), None);
        assert_eq!(host(""), None);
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
