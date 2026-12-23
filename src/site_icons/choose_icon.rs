//! Which of a page's icons is used, and which addresses may be. A website writes all of
//! this, so nothing in it is trusted.

use serde::Deserialize;
use url::{Host, Url};

/// An icon is at most 20 points in our own mods, which is 40 pixels on a sharp screen. One of
/// 32 is exactly right for a tab.
const LARGE_ENOUGH: u32 = 32;

/// One `<link>` of a page that names an icon, as the page wrote it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct IconLink {
    /// A full address.
    pub address: String,
    /// Such as `shortcut icon`.
    pub rel: String,
    /// Such as `16x16 32x32`, or `any`.
    pub sizes: String,
    /// Such as `image/svg+xml`.
    #[serde(rename = "type")]
    pub kind: String,
}

/// The address of the best icon, or of `/favicon.ico` if the page names none that can be
/// used. `None` if there is nowhere to look.
pub fn choose_icon(page: &str, links: &[IconLink]) -> Option<String> {
    let page = Url::parse(page).ok()?;
    let is_allowed = |address: &Url| {
        is_allowed_address(address) && (address.scheme() != "http" || is_on_this_mac(&page))
    };
    let usable = links.iter().filter_map(|link| {
        let address = Url::parse(&link.address).ok().filter(is_allowed)?;
        Some((rank(link, &address)?, address))
    });
    let best = usable.min_by_key(|(rank, _)| *rank);
    let usual_place = || {
        let is_website = matches!(page.scheme(), "http" | "https");
        let address = page.join("/favicon.ico").ok().filter(|_| is_website)?;
        Some(address).filter(is_allowed)
    };
    best.map(|(_, address)| address)
        .or_else(usual_place)
        .map(Into::into)
}

/// Whether an icon may come from here, also after a redirect.
pub fn is_allowed_address(address: &Url) -> bool {
    match address.scheme() {
        "https" | "data" => true,
        "http" => is_on_this_mac(address),
        _ => false,
    }
}

fn is_on_this_mac(address: &Url) -> bool {
    match address.host() {
        Some(Host::Domain(name)) => name == "localhost" || name.ends_with(".localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// The lowest is best. `None` if it isn't an icon for a tab.
fn rank(link: &IconLink, address: &Url) -> Option<(u8, u32)> {
    let rel = link.rel.to_ascii_lowercase();
    let mut words = rel.split_ascii_whitespace();
    if !words.clone().any(|word| word == "icon") {
        // These are large and have a background, for the screen of a phone.
        let is_for_phones = words.any(|word| word.starts_with("apple-touch-icon"));
        return is_for_phones.then_some((3, 0));
    }
    let is_svg = link.kind.starts_with("image/svg") || address.path().ends_with(".svg");
    if is_svg {
        return Some((1, 0));
    }
    let sizes = link.sizes.to_ascii_lowercase();
    let sizes = sizes.split_ascii_whitespace();
    let sizes = sizes.filter_map(|size| size.split_once('x')?.0.parse::<u32>().ok());
    let sizes: Vec<_> = sizes.collect();
    let large_enough = sizes.iter().filter(|size| **size >= LARGE_ENOUGH).min();
    Some(match (large_enough, sizes.iter().max()) {
        (Some(size), _) => (0, *size),
        (None, None) => (2, 0),
        (None, Some(size)) => (4, u32::MAX - size),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(rel: &str, sizes: &str, address: &str) -> IconLink {
        IconLink {
            address: address.into(),
            rel: rel.into(),
            sizes: sizes.into(),
            kind: String::new(),
        }
    }

    #[test]
    fn the_best_link_is_chosen() {
        let in_order = [
            link("icon", "16x16 32x32", "https://a.example/32.ico"),
            link("SHORTCUT ICON", "192x192", "https://a.example/192.png"),
            link("icon", "any", "https://a.example/icon.svg"),
            link("shortcut icon", "", "https://a.example/unknown.ico"),
            link("apple-touch-icon", "180x180", "https://a.example/phone"),
            link("icon", "24x24", "https://a.example/24.png"),
            link("icon", "16x16", "https://a.example/16.png"),
        ];
        for first in 0..in_order.len() {
            let mut links = in_order[first..].to_vec();
            for _ in 0..2 {
                let chosen = choose_icon("https://a.example/page", &links);
                assert_eq!(chosen.as_ref(), Some(&in_order[first].address));
                links.reverse();
            }
        }
    }

    #[test]
    fn without_a_link_it_is_in_the_usual_place() {
        let only_for_safari = link("mask-icon", "", "https://a.example/mask.svg");
        for links in [vec![], vec![only_for_safari]] {
            let chosen = choose_icon("https://a.example:81/b/c?d#e", &links);
            assert_eq!(chosen.unwrap(), "https://a.example:81/favicon.ico");
        }
        for page in ["data:text/html,hello", "about:blank", "nonsense", ""] {
            assert_eq!(choose_icon(page, &[]), None, "{page}");
        }
    }

    #[test]
    fn an_unencrypted_icon_is_only_for_websites_on_this_mac() {
        let choose = |page, icon| choose_icon(page, &[link("icon", "32x32", icon)]);
        let (local, public) = ("http://localhost:3000/i.png", "http://a.example/i.png");
        assert_eq!(choose(local, local).unwrap(), local);
        assert_eq!(choose("http://127.0.0.1/", local).unwrap(), local);
        assert_eq!(choose("http://[::1]/", local).unwrap(), local);
        assert_eq!(choose("http://a.example/", public), None);
        for icon in [local, public, "file:///etc/passwd", "ftp://a.example/i.png"] {
            let chosen = choose("https://a.example/", icon);
            assert_eq!(chosen.unwrap(), "https://a.example/favicon.ico", "{icon}");
        }
        // An unencrypted page may name an encrypted icon.
        let encrypted = "https://b.example/i.png";
        assert_eq!(choose("http://a.example/", encrypted).unwrap(), encrypted);
        let in_the_page = "data:image/png;base64,AAAA";
        assert_eq!(
            choose("data:text/html,a", in_the_page).unwrap(),
            in_the_page
        );
        // It only looks like this Mac.
        assert_eq!(choose("http://localhost.a.example/", local), None);
    }
}
