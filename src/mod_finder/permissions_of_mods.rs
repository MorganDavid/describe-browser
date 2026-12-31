//! What a view or data mod says in its `mod.json` that it does, beyond drawing and keeping data:
//! `permissions` and `websitesThisModMayFetchFrom`. They take effect at once, and are for people
//! to see, not a defence against a mod that means harm.
//! See plans/45-mod-permissions-fetch-and-mod-list-plan.md.

use anyhow::{Context as _, Result, anyhow, bail};
use serde::Deserialize as _;
use serde_json::Value;
use std::collections::BTreeSet;
use url::Url;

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

/// One of `websitesThisModMayFetchFrom`. Always `https`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebsiteToFetchFrom {
    /// Exactly this one, without its subdomains.
    pub host: String,
    /// `None` for the usual one.
    pub port: Option<u16>,
    /// Starts with `/`. Everything below it is allowed too.
    pub path: String,
}

/// Everything that a view or data mod may do with pages and websites.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PermissionsOfMod {
    pub granted: BTreeSet<PermissionOfMod>,
    pub websites_to_fetch_from: Vec<WebsiteToFetchFrom>,
}

/// Both are what `mod.json` has there, or `Null`.
pub(super) fn read_permissions_of_mod(
    permissions: &Value,
    websites: &Value,
) -> Result<PermissionsOfMod> {
    Ok(PermissionsOfMod {
        granted: read_list(permissions)
            .context("\"permissions\" must be a list, such as [\"tabs:open-any-page\"]")?
            .iter()
            .map(|name| understand_permission(name))
            .collect::<Result<_>>()?,
        websites_to_fetch_from: read_list(websites)
            .context(
                "\"websitesThisModMayFetchFrom\" must be a list, such as \
                 [\"https://api.github.com/repos/\"]",
            )?
            .iter()
            .map(|address| {
                understand_website(address).with_context(|| {
                    format!("{address:?} in \"websitesThisModMayFetchFrom\" isn't allowed")
                })
            })
            .collect::<Result<_>>()?,
    })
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

fn understand_website(address: &str) -> Result<WebsiteToFetchFrom> {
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
    Ok(WebsiteToFetchFrom {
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
        let read = |address: &str| read_permissions_of_mod(&Value::Null, &json!([address]));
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
            let expected = WebsiteToFetchFrom {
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

    #[test]
    fn unknown_permissions_and_other_things_are_refused() {
        let read = |permissions: Value| read_permissions_of_mod(&permissions, &Value::Null);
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
