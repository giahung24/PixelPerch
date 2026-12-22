//! The icons of the websites added to the AI tab (this fork): asked of the
//! site itself the first time its tile shows, kept in `data\site-icons` and
//! read from there afterwards. Until one is ready, or when a site has none
//! that can be read, the tile shows its globe.
//!
//! Where a site's icon is: its page names it (`<link rel="icon">` and the
//! like), the biggest one first; else `/favicon.ico`. SVG icons are passed
//! over: Windows' picture reader can't draw them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::render::device::RenderDevice;
use crate::render::image::{decode_pixels, upload_pbgra};

/// Icons are read at this size (px) and drawn smaller.
const PX: u32 = 64;
/// Neither a page nor an icon is read past this.
const MOST_PAGE: u32 = 768 * 1024;
const MOST_ICON: u32 = 512 * 1024;

thread_local! {
    /// None: asked for, or the site has none that can be read.
    static ICONS: RefCell<HashMap<String, Option<ID2D1Bitmap1>>> = RefCell::new(HashMap::new());
    static TX: RefCell<Option<EventSender>> = const { RefCell::new(None) };
}

/// Answers come to `tx`, as `AppEvent::SiteIcon`.
pub fn start(tx: EventSender) {
    TX.with_borrow_mut(|t| *t = Some(tx));
}

/// The icon of the site `host` if it is ready; the first time, it is read
/// from the folder or asked of the site, on a thread of its own.
pub fn get(host: &str) -> Option<ID2D1Bitmap1> {
    ICONS.with_borrow_mut(|icons| {
        if let Some(found) = icons.get(host) {
            return found.clone();
        }
        let tx = TX.with_borrow(Clone::clone)?;
        icons.insert(host.to_string(), None);
        let host = host.to_string();
        crate::net::spawn("site-icon", move || {
            if let Some((size, pixels)) = icon_of(&host) {
                tx.send(AppEvent::SiteIcon { host, size, pixels });
            }
        });
        None
    })
}

/// An icon read on the thread, made ready to draw.
pub fn add(dev: &RenderDevice, host: String, size: (u32, u32), pixels: &[u8]) {
    match upload_pbgra(dev, size.0, size.1, pixels) {
        Ok(bmp) => {
            ICONS.with_borrow_mut(|icons| icons.insert(host, Some(bmp)));
        }
        Err(e) => log::debug(&format!("site icon failed: {e}")),
    }
}

/// Where the icon of `host` is kept.
fn kept_file(host: &str) -> PathBuf {
    crate::config::data_dir().join("site-icons").join(format!("{host}.icon"))
}

/// The icon of `host`: the one kept, else the site's, then kept.
fn icon_of(host: &str) -> Option<((u32, u32), Vec<u8>)> {
    let file = kept_file(host);
    if let Ok(bytes) = std::fs::read(&file)
        && let Ok((w, h, pixels)) = decode_pixels(&bytes, PX)
    {
        return Some(((w, h), pixels));
    }
    let net = crate::net::Net::new().ok()?;
    let page = format!("https://{host}/");
    let html = net.bytes_up_to(&page, MOST_PAGE).ok().flatten().unwrap_or_default();
    let mut wanted = icon_links(&String::from_utf8_lossy(&html), host);
    wanted.push(format!("https://{host}/favicon.ico"));
    for url in wanted {
        let Ok(Some(bytes)) = net.bytes_up_to(&url, MOST_ICON) else { continue };
        let Ok((w, h, pixels)) = decode_pixels(&bytes, PX) else { continue };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        if let Err(e) = crate::kept::write(&file, bytes) {
            log::debug(&format!("site icon not kept: {e}"));
        }
        return Some(((w, h), pixels));
    }
    None
}

/// The icons a page names, the best first: Apple's touch icons (big and
/// square), then the others by their size. Whole addresses on `host`.
fn icon_links(html: &str, host: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let mut found: Vec<(u32, String)> = Vec::new();
    let mut at = 0;
    while let Some(start) = lower[at..].find("<link") {
        let from = at + start;
        let Some(len) = lower[from..].find('>') else { break };
        let (tag, tag_lower) = (&html[from..from + len], &lower[from..from + len]);
        at = from + len;
        let rel = attribute(tag, tag_lower, "rel").unwrap_or_default().to_ascii_lowercase();
        if !rel.split_whitespace().any(|r| r == "icon" || r == "apple-touch-icon" || r == "apple-touch-icon-precomposed") {
            continue;
        }
        let Some(href) = attribute(tag, tag_lower, "href") else { continue };
        let kind = attribute(tag, tag_lower, "type").unwrap_or_default().to_ascii_lowercase();
        let path = href.split(['?', '#']).next().unwrap_or_default().to_ascii_lowercase();
        if kind.contains("svg") || path.ends_with(".svg") || href.starts_with("data:") {
            continue;
        }
        let Some(url) = whole(href, host) else { continue };
        let size = attribute(tag, tag_lower, "sizes").and_then(biggest).unwrap_or(0);
        let score = if rel.contains("apple-touch-icon") { 10_000 + size.max(180) } else { size.max(16) };
        found.push((score, url));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<String> = Vec::new();
    for (_, url) in found {
        if !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

/// The value of attribute `name` in the tag (in its own letter case).
fn attribute<'a>(tag: &'a str, tag_lower: &str, name: &str) -> Option<&'a str> {
    let mut at = 0;
    while let Some(found) = tag_lower[at..].find(name) {
        let start = at + found;
        at = start + name.len();
        // A whole word, followed by "=".
        let before = tag_lower[..start].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        let rest = tag[at..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let value = match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next()?,
            _ => rest.split(|c: char| c.is_whitespace() || c == '>' || c == '/').next()?,
        };
        return Some(value.trim());
    }
    None
}

/// The biggest of "32x32 192x192" (px).
fn biggest(sizes: &str) -> Option<u32> {
    sizes.split_whitespace().filter_map(|s| s.to_ascii_lowercase().split('x').next()?.parse().ok()).max()
}

/// `href` as a whole `https` address on `host`'s site.
fn whole(href: &str, host: &str) -> Option<String> {
    let href = href.trim();
    if href.is_empty() || href.contains(char::is_whitespace) {
        return None;
    }
    let lower = href.to_ascii_lowercase();
    Some(if lower.starts_with("https://") || lower.starts_with("http://") {
        href.to_string()
    } else if let Some(rest) = href.strip_prefix("//") {
        format!("https://{rest}")
    } else if href.starts_with('/') {
        format!("https://{host}{href}")
    } else if lower.contains(':') {
        return None;
    } else {
        format!("https://{host}/{href}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_biggest_icon_a_page_names_is_taken_first_and_svg_is_passed_over() {
        let html = r#"<html><head>
            <link rel="stylesheet" href="/site.css">
            <LINK REL="icon" type="image/png" sizes="32x32" href="/favicon-32x32.png">
            <link rel='icon' sizes="192x192" href='https://cdn.example.net/icon-192.png'>
            <link rel="icon" type="image/svg+xml" href="/icon.svg">
            <link rel="apple-touch-icon" href="apple-touch-icon.png?v=2" />
            <link rel="shortcut icon" href="//muse.ai/favicon.ico">
            <link rel="icon" href="data:image/png;base64,AAAA">
        </head></html>"#;
        assert_eq!(
            icon_links(html, "muse.ai"),
            [
                "https://muse.ai/apple-touch-icon.png?v=2",
                "https://cdn.example.net/icon-192.png",
                "https://muse.ai/favicon-32x32.png",
                "https://muse.ai/favicon.ico",
            ]
        );
    }

    #[test]
    fn a_page_without_icons_names_none() {
        assert!(icon_links("<html><title>Hi</title></html>", "example.com").is_empty());
        assert!(icon_links("", "example.com").is_empty());
        // A cut-off tag is not read.
        assert!(icon_links(r#"<link rel="icon" href="/a.png""#, "example.com").is_empty());
    }

    #[test]
    fn attributes_are_read_whole_and_in_their_own_letter_case() {
        let tag = r#"<link data-rel="x" rel=icon HREF="/Icon.PNG" sizes=16x16>"#;
        let lower = tag.to_ascii_lowercase();
        assert_eq!(attribute(tag, &lower, "rel"), Some("icon"));
        assert_eq!(attribute(tag, &lower, "href"), Some("/Icon.PNG"));
        assert_eq!(attribute(tag, &lower, "sizes"), Some("16x16"));
        assert_eq!(attribute(tag, &lower, "type"), None);
        assert_eq!(biggest("16x16 180x180 any"), Some(180));
        assert_eq!(whole("javascript:alert(1)", "a.com"), None);
        assert_eq!(whole("img/i.png", "a.com").as_deref(), Some("https://a.com/img/i.png"));
    }
}
