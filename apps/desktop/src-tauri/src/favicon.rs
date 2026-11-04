//! A website's icon for an entry. The app's only network access, and only when the user asks for
//! it in the icon picker: the start page's best `<link rel="icon">`, else `/favicon.ico`, as a
//! PNG of at most 128x128. https only (an http URL is upgraded); PNG and ICO images are read.

use std::{io::Cursor, time::Duration};

use image::{imageops::FilterType, ImageFormat};
use url::Url;

const MAX_BYTES: u64 = 1_000_000;
const MAX_CANDIDATES: usize = 5;
const SIZE: u32 = 128;

/// An entry's URL field as the https start page of its site, if it is an http(s) URL.
fn start_page(text: &str) -> Option<Url> {
    let mut url = Url::parse(text.trim()).ok()?;
    url.host_str()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    url.set_scheme("https").ok()?;
    if url.port() == Some(80) {
        let _ = url.set_port(None);
    }
    url.set_path("/");
    url.set_query(None);
    url.set_fragment(None);
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some(url)
}

/// The icon as PNG bytes, or an error text for the user.
pub fn fetch(site: &str) -> Result<Vec<u8>, String> {
    let page = start_page(site).ok_or("The URL is not a web address.")?;
    let host = page.host_str().unwrap_or_default().to_string();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(true)
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .build()
        .into();
    let load = |url: &Url| -> Option<Vec<u8>> {
        let mut response = agent.get(url.as_str()).call().ok()?;
        response.body_mut().with_config().limit(MAX_BYTES).read_to_vec().ok()
    };

    let mut candidates = load(&page)
        .map(|html| icon_links(&String::from_utf8_lossy(&html), &page))
        .unwrap_or_default();
    // the fallback always gets its try, even behind a long list of <link> icons
    candidates.truncate(MAX_CANDIDATES - 1);
    candidates.extend(page.join("favicon.ico").ok());

    candidates
        .iter()
        .filter_map(|c| {
            let mut secure = c.clone();
            if secure.scheme() == "http" {
                secure.set_scheme("https").ok()?;
            }
            (secure.scheme() == "https").then_some(secure)
        })
        .find_map(|u| load(&u).and_then(|data| png128(&data)))
        .ok_or_else(|| format!("No icon found for {host}"))
}

/// Re-encodes a PNG or ICO as PNG, shrunk to fit 128x128 (smaller images keep their size).
fn png128(data: &[u8]) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory(data).ok()?;
    if img.width() > SIZE || img.height() > SIZE {
        img = img.resize(SIZE, SIZE, FilterType::Lanczos3);
    }
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// Icon URLs from the `<link>` tags of `html`, best first: the largest `sizes`, then
/// apple-touch-icon, then the rest in document order. Relative and protocol-relative hrefs are
/// resolved against `base`.
fn icon_links(html: &str, base: &Url) -> Vec<Url> {
    let lower = html.to_ascii_lowercase(); // same byte offsets as `html`
    let mut found: Vec<(Url, u32, bool)> = vec![];
    let mut at = 0;
    while let Some(i) = lower[at..].find("<link") {
        let start = at + i + 5;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        at = end;
        let attrs = attributes(&html[start..end]);
        let get = |name: &str| attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        let rel = get("rel").unwrap_or("").to_ascii_lowercase();
        let Some(href) = get("href").map(str::trim).filter(|h| !h.is_empty()) else { continue };
        if !rel.contains("icon") {
            continue;
        }
        let Ok(url) = base.join(href) else { continue };
        let size = get("sizes")
            .unwrap_or("")
            .split_whitespace()
            .filter_map(|s| s.to_ascii_lowercase().split('x').next()?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        found.push((url, size, rel.contains("apple-touch-icon")));
    }
    // stable on ties, so document order is kept
    found.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.cmp(&a.2)));
    found.into_iter().map(|f| f.0).collect()
}

/// `name="value"` pairs (quoted or bare) of a tag's inside; names are lowercased.
fn attributes(tag: &str) -> Vec<(String, String)> {
    let b = tag.as_bytes();
    let (mut i, mut out) = (0, vec![]);
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'=' && b[i] != b'/' {
            i += 1;
        }
        let name = tag[s..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let value = if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let v = i + 1;
                i = v;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                let value = &tag[v..i.min(b.len())];
                i += 1;
                value
            } else {
                let v = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                &tag[v..i]
            };
            if !name.is_empty() {
                out.push((name, value.to_string()));
            }
        } else if !name.is_empty() {
            out.push((name, String::new()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://example.com/").unwrap()
    }

    #[test]
    fn links_are_ordered_by_size_then_apple_then_document_order() {
        let html = r#"<head>
            <LINK rel="icon" href="/a.png">
            <link rel='shortcut icon' href='b.ico' sizes='16x16'>
            <link rel="apple-touch-icon" href="//cdn.example.net/c.png" sizes="180x180">
            <link rel="stylesheet" href="/x.css">
            <link rel=icon href=/d.png sizes="32x32 64x64">
            <link rel="icon" sizes="any">"#;
        let got: Vec<String> = icon_links(html, &base()).iter().map(Url::to_string).collect();
        assert_eq!(
            got,
            [
                "https://cdn.example.net/c.png",
                "https://example.com/d.png",
                "https://example.com/b.ico",
                "https://example.com/a.png",
            ]
        );
    }

    #[test]
    fn the_start_page_is_https_and_bare() {
        let p = start_page("http://user:pw@Example.com:80/login?x=1#y").unwrap();
        assert_eq!(p.as_str(), "https://example.com/");
        assert!(start_page("ftp://example.com").is_none());
        assert!(start_page("not a url").is_none());
    }

    #[test]
    fn big_images_shrink_to_128_and_small_ones_stay() {
        let png = |w, h| {
            let mut out = Cursor::new(Vec::new());
            image::DynamicImage::new_rgba8(w, h).write_to(&mut out, ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let dims = |d: Vec<u8>| {
            let i = image::load_from_memory(&d).unwrap();
            (i.width(), i.height())
        };
        assert_eq!(dims(png128(&png(512, 256)).unwrap()), (128, 64));
        assert_eq!(dims(png128(&png(16, 16)).unwrap()), (16, 16));
        assert!(png128(b"<svg></svg>").is_none());
    }

    /// Needs the network: `cargo test -p oxkey-desktop -- --ignored favicon`.
    #[test]
    #[ignore]
    fn fetches_a_real_icon() {
        let png = fetch("http://github.com/login").unwrap();
        let img = image::load_from_memory(&png).unwrap();
        assert!(img.width() <= SIZE && img.width() > 0);
    }
}
