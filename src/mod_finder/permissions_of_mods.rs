//! What a view or data mod says in its `mod.json` that it does, beyond drawing and keeping data:
//! `permissions`, `websitesThisModMayFetchFrom` and, for a view mod,
//! `websitesThisModMayShowImagesFrom`. They take effect at once, and are for people to see, not a
//! defence against a mod that means harm.
//! See plans/45-mod-permissions-fetch-and-mod-list-plan.md.

use anyhow::{Context as _, Result, anyhow, bail};
use serde::Deserialize as _;
use serde_json::Value;
use std::{collections::BTreeSet, sync::Arc};
use url::{Host, Url};

/// One of `permissions` of a view or data mod.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PermissionOfMod {
    /// To read the text of the pages in open tabs.
    ReadTextOfPages,
    /// To open or show any address in a tab. Mods in a tab, at `mod://`, need nothing.
    OpenAnyPage,
    /// To keep secrets, such as a token, in the Keychain.
    KeepSecrets,
}

impl PermissionOfMod {
    const ALL: [Self; 3] = [Self::OpenAnyPage, Self::ReadTextOfPages, Self::KeepSecrets];

    /// As it is in `mod.json`.
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAnyPage => "tabs:open-any-page",
            Self::ReadTextOfPages => "pages:read-text",
            Self::KeepSecrets => "secrets",
        }
    }
}

/// One of `websitesThisModMayFetchFrom` or `websitesThisModMayShowImagesFrom`. Always `https`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebsiteThatModMayUse {
    /// Exactly this one, without its subdomains.
    pub host: String,
    /// `None` for the usual one.
    pub port: Option<u16>,
    /// Starts with `/`. Everything below it is allowed too.
    pub path: String,
}

/// `websitesThisModMayShowImagesFrom`. Clones share it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebsitesToShowImagesFrom(Arc<[WebsiteThatModMayUse]>);

impl WebsitesToShowImagesFrom {
    pub fn list(&self) -> &[WebsiteThatModMayUse] {
        &self.0
    }

    /// Whether an image may come from here, or what to tell whoever wrote the mod. Ask it for
    /// what the mod shows, and for every place where a redirect leads.
    pub fn check_address(&self, address: &Url) -> Result<(), String> {
        if address.scheme() != "https" {
            return Err(
                "an image from a website needs an address that starts with https://".into(),
            );
        }
        if !address.username().is_empty() || address.password().is_some() {
            return Err("the address of an image can't have a name or password".into());
        }
        refuse_this_mac_and_numbers(address)
            .map_err(|error| format!("an image can't come from this address, because {error}"))?;
        if self.0.iter().any(|website| website.has(address)) {
            return Ok(());
        }
        let website = address.origin().ascii_serialization();
        Err(format!(
            "an image from {website} needs \"{website}/\" in \
             \"websitesThisModMayShowImagesFrom\" of this mod's mod.json"
        ))
    }
}

impl From<Vec<WebsiteThatModMayUse>> for WebsitesToShowImagesFrom {
    fn from(websites: Vec<WebsiteThatModMayUse>) -> Self {
        Self(websites.into())
    }
}

impl WebsiteThatModMayUse {
    /// The same rule as `fetch` has in gpui-shell: `/a` has `/a` and `/a/b`, but not `/ab`.
    fn has(&self, address: &Url) -> bool {
        let is_below = address.path().strip_prefix(&self.path).is_some_and(|rest| {
            rest.is_empty() || self.path.ends_with('/') || rest.starts_with('/')
        });
        address.scheme() == "https"
            && address.host_str() == Some(&self.host)
            && address.port() == self.port
            && is_below
            && (self.path == "/" || !may_lead_out_of_folder(address.path()))
    }
}

/// `Url` has already followed every `..` that it understands. A website may understand more, such
/// as `..%2F`.
fn may_lead_out_of_folder(path: &str) -> bool {
    let path = path.to_ascii_lowercase().replace("%2e", ".");
    let path = path.replace("%2f", "/").replace("%5c", "/");
    path.split('/').any(|part| part == "..")
}

/// An image could otherwise reach a router or a program on this Mac, without a name that anyone
/// can check.
fn refuse_this_mac_and_numbers(address: &Url) -> Result<()> {
    match address.host() {
        Some(Host::Domain(name)) if name == "localhost" || name.ends_with(".localhost") => {
            bail!("it is on this Mac")
        }
        Some(Host::Domain(_)) => Ok(()),
        Some(Host::Ipv4(_) | Host::Ipv6(_)) => {
            bail!("it has a number instead of the name of a website")
        }
        None => bail!("it doesn't name a website"),
    }
}

/// Everything that a view or data mod may do with pages and websites.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionsOfMod {
    pub granted: BTreeSet<PermissionOfMod>,
    pub websites_to_fetch_from: Vec<WebsiteThatModMayUse>,
    /// Says nothing about `fetch`, and `fetch` nothing about this.
    pub websites_to_show_images_from: WebsitesToShowImagesFrom,
}

/// All are what `mod.json` has there, or `Null`.
pub(super) fn read_permissions_of_mod(
    permissions: &Value,
    websites_to_fetch_from: &Value,
    websites_to_show_images_from: &Value,
) -> Result<PermissionsOfMod> {
    Ok(PermissionsOfMod {
        granted: read_list(permissions)
            .context("\"permissions\" must be a list, such as [\"tabs:open-any-page\"]")?
            .iter()
            .map(|name| understand_permission(name))
            .collect::<Result<_>>()?,
        websites_to_fetch_from: read_websites(
            "websitesThisModMayFetchFrom",
            websites_to_fetch_from,
            |_| Ok(()),
        )?,
        websites_to_show_images_from: read_websites(
            "websitesThisModMayShowImagesFrom",
            websites_to_show_images_from,
            refuse_this_mac_and_numbers,
        )?
        .into(),
    })
}

fn read_websites(
    name: &str,
    websites: &Value,
    check: fn(&Url) -> Result<()>,
) -> Result<Vec<WebsiteThatModMayUse>> {
    let websites = read_list(websites).with_context(|| {
        format!("{name:?} must be a list, such as [\"https://api.github.com/repos/\"]")
    })?;
    let websites = websites.iter().map(|address| {
        understand_website(address, check)
            .with_context(|| format!("{address:?} in {name:?} isn't allowed"))
    });
    websites.collect()
}

fn read_list(list: &Value) -> Result<Vec<String>, serde_json::Error> {
    match list {
        Value::Null => Ok(Vec::new()),
        list => Vec::deserialize(list),
    }
}

fn understand_permission(name: &str) -> Result<PermissionOfMod> {
    let mut all = PermissionOfMod::ALL.into_iter();
    all.find(|permission| permission.name() == name)
        .ok_or_else(|| {
            let names = PermissionOfMod::ALL.map(|permission| format!("{:?}", permission.name()));
            anyhow!(
                "\"permissions\" has {name:?}, and a view or data mod has no such permission. It \
                 can have: {}",
                names.join(", ")
            )
        })
}

fn understand_website(
    address: &str,
    check: fn(&Url) -> Result<()>,
) -> Result<WebsiteThatModMayUse> {
    const EXAMPLE: &str = "It should look like \"https://api.github.com/repos/\"";
    if address.contains('*') {
        bail!("it can't have a *. Name each website, and the start of the path. {EXAMPLE}");
    }
    let url = Url::parse(address).map_err(|_| anyhow!("it isn't a whole address. {EXAMPLE}"))?;
    if url.scheme() != "https" {
        bail!("only https is allowed. {EXAMPLE}");
    }
    let has_more = url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some();
    if has_more {
        bail!("it can only have a website and the start of a path. {EXAMPLE}");
    }
    check(&url)?;
    Ok(WebsiteThatModMayUse {
        host: url.host_str().context("it doesn't name a website")?.into(),
        port: url.port(),
        path: url.path().into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_website_is_one_host_and_the_start_of_a_path() {
        let read =
            |address: &str| read_permissions_of_mod(&Value::Null, &json!([address]), &Value::Null);
        for (address, host, port, path) in [
            (
                "https://api.github.com/repos/",
                "api.github.com",
                None,
                "/repos/",
            ),
            ("https://API.github.com", "api.github.com", None, "/"),
            ("https://localhost:8443/a", "localhost", Some(8443), "/a"),
            ("https://example.com:443/", "example.com", None, "/"),
        ] {
            let expected = WebsiteThatModMayUse {
                host: host.into(),
                port,
                path: path.into(),
            };
            assert_eq!(read(address).unwrap().websites_to_fetch_from, [expected]);
        }
        for (address, expected) in [
            ("https://*.github.com/", "can't have a *"),
            ("https://github.com/*", "can't have a *"),
            ("http://example.com/", "only https"),
            ("example.com", "whole address"),
            ("https://example.com/?a=b", "only have a website"),
            ("https://me:secret@example.com/", "only have a website"),
        ] {
            let error = format!("{:#}", read(address).unwrap_err());
            assert!(
                error.contains(address) && error.contains(expected),
                "{error}"
            );
        }
    }

    fn read_websites_of_images(addresses: &[&str]) -> Result<WebsitesToShowImagesFrom> {
        let addresses = json!(addresses);
        let permissions = read_permissions_of_mod(&Value::Null, &Value::Null, &addresses)?;
        assert!(permissions.websites_to_fetch_from.is_empty());
        Ok(permissions.websites_to_show_images_from)
    }

    #[test]
    fn websites_of_images_have_a_name() {
        let websites = read_websites_of_images(&["https://i.scdn.co/image/"]).unwrap();
        let expected = WebsiteThatModMayUse {
            host: "i.scdn.co".into(),
            port: None,
            path: "/image/".into(),
        };
        assert_eq!(websites.list(), [expected]);
        for (address, expected) in [
            ("https://*.scdn.co/", "can't have a *"),
            ("http://i.scdn.co/", "only https"),
            ("https://192.168.1.1/", "a number instead of the name"),
            // Another way to write 127.0.0.1.
            ("https://2130706433/", "a number instead of the name"),
            ("https://[::1]/", "a number instead of the name"),
            ("https://localhost:8443/", "on this Mac"),
            ("https://a.localhost/", "on this Mac"),
        ] {
            let error = format!("{:#}", read_websites_of_images(&[address]).unwrap_err());
            assert!(
                error.contains(address)
                    && error.contains(expected)
                    && error.contains("websitesThisModMayShowImagesFrom"),
                "{error}"
            );
        }
    }

    #[test]
    fn an_image_comes_only_from_a_website_in_the_list() {
        let websites = read_websites_of_images(&[
            "https://i.scdn.co/image/",
            "https://a.example/covers",
            "https://b.example:8443/",
        ])
        .unwrap();
        let check = |address: &str| websites.check_address(&Url::parse(address).unwrap());
        for address in [
            "https://i.scdn.co/image/abc",
            "https://I.SCDN.CO:443/image/a/b.png?size=2",
            "https://a.example/covers",
            "https://a.example/covers/1.png",
            "https://b.example:8443/a%2Fb",
        ] {
            assert_eq!(check(address), Ok(()), "{address}");
        }
        let needs = |website: &str| {
            format!(
                r#"an image from {website} needs "{website}/" in "websitesThisModMayShowImagesFrom" of this mod's mod.json"#
            )
        };
        let scdn = needs("https://i.scdn.co");
        for (address, expected) in [
            ("https://scdn.co/image/abc", &*needs("https://scdn.co")),
            (
                "https://a.i.scdn.co/image/abc",
                &*needs("https://a.i.scdn.co"),
            ),
            (
                "https://i.scdn.co.evil.example/image/a",
                "i.scdn.co.evil.example/",
            ),
            (
                "https://i.scdn.co./image/abc",
                &*needs("https://i.scdn.co."),
            ),
            (
                "https://i.scdn.co:8443/image/abc",
                &*needs("https://i.scdn.co:8443"),
            ),
            ("https://b.example/a", &*needs("https://b.example")),
            ("https://i.scdn.co/other/abc", &*scdn),
            ("https://i.scdn.co/image", &*scdn),
            ("https://i.scdn.co/image/../other", &*scdn),
            ("https://i.scdn.co/image/%2e%2E/other", &*scdn),
            ("https://i.scdn.co/image/..%2Fother", &*scdn),
            ("https://i.scdn.co/image/..%5cother", &*scdn),
            (
                "https://a.example/covers-of-others/1",
                &*needs("https://a.example"),
            ),
            ("https://i.scdn.co@evil.example/image/a", "name or password"),
            ("https://me:secret@i.scdn.co/image/a", "name or password"),
            ("http://i.scdn.co/image/abc", "starts with https://"),
            ("data:image/png;base64,AAAA", "starts with https://"),
            ("file:///etc/hosts", "starts with https://"),
            ("https://127.0.0.1/", "a number instead"),
            ("https://[::1]/", "a number instead"),
            ("https://localhost/", "on this Mac"),
        ] {
            let problem = check(address).unwrap_err();
            assert!(problem.contains(expected), "{address}: {problem}");
        }
        let nothing = WebsitesToShowImagesFrom::default();
        let address = Url::parse("https://i.scdn.co/image/abc").unwrap();
        assert_eq!(nothing.check_address(&address), Err(scdn));
    }

    #[test]
    fn unknown_permissions_and_other_things_are_refused() {
        let read =
            |permissions: Value| read_permissions_of_mod(&permissions, &Value::Null, &Value::Null);
        assert_eq!(read(Value::Null).unwrap(), PermissionsOfMod::default());
        let all = read(json!(["pages:read-text", "secrets", "tabs:open-any-page"])).unwrap();
        assert_eq!(all.granted, PermissionOfMod::ALL.into());
        for (permissions, expected) in [
            (
                json!(["site:access:all"]),
                "no such permission. It can have: \"tabs:open-any-page\", \"pages:read-text\"",
            ),
            (json!("pages:read-text"), "must be a list"),
            (json!([5]), "must be a list"),
        ] {
            let error = format!("{:#}", read(permissions).unwrap_err());
            assert!(error.contains(expected), "{error}");
        }
    }
}
