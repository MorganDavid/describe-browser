//! Reads which sites no site mod may touch, from `settings.json`:
//! `{ "siteMods": { "neverOn": ["mybank.com"] } }`.

use crate::mod_finder::TextFile;
use serde::Deserialize;
use std::collections::BTreeMap;
use url::Host;

#[derive(Default, Deserialize)]
struct SettingsFile {
    #[serde(default, rename = "siteMods")]
    site_mods: Settings,
    /// For other boxes. The theme box says which ones don't exist.
    #[serde(flatten)]
    _others: BTreeMap<String, serde::de::IgnoredAny>,
}

/// A misspelled name is an error, because the list would silently be empty.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(default, rename = "neverOn")]
    never_on: Vec<String>,
}

/// The names of the sites. Each means its subdomains too. Empty without a file.
pub(super) fn read_sites_to_leave_alone(file: Option<&TextFile>) -> Result<Vec<String>, String> {
    let Some(TextFile { path, text }) = file else {
        return Ok(Vec::new());
    };
    let read = || -> Result<Vec<String>, String> {
        let text = text.as_ref().map_err(String::clone)?;
        let settings: SettingsFile =
            serde_json::from_str(text).map_err(|error| error.to_string())?;
        let sites = settings.site_mods.never_on.iter();
        sites.map(|site| understand_site(site)).collect()
    };
    read().map_err(|problem| format!("{}: {problem}", path.display()))
}

fn understand_site(site: &str) -> Result<String, String> {
    let is_name = !site.contains(['/', '*', '?', '#', '@']);
    let host = Host::parse(site).ok().filter(|_| is_name);
    let host = host.map(|host| host.to_string());
    host.map(|host| host.trim_end_matches('.').to_string())
        .filter(|host| !host.is_empty())
        .ok_or_else(|| {
            format!(
                "\"neverOn\" has {site:?}, which isn't the name of a site. Write only the name, \
                 such as \"mybank.com\". Its subdomains are included"
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Vec<String>, String> {
        read_sites_to_leave_alone(Some(&TextFile {
            path: "settings.json".into(),
            text: Ok(text.into()),
        }))
    }

    #[test]
    fn the_list_has_names_of_sites() {
        assert_eq!(read_sites_to_leave_alone(None), Ok(Vec::new()));
        assert_eq!(read(r#"{ "theme": { "light": 5 } }"#), Ok(Vec::new()));
        let list = r#"{ "siteMods": { "neverOn": ["MyBank.com", "münchen.de", "10.0.0.1"] } }"#;
        let sites = ["mybank.com", "xn--mnchen-3ya.de", "10.0.0.1"];
        assert_eq!(read(list).unwrap(), sites);
    }

    #[test]
    fn nothing_in_it_is_skipped() {
        for site in [
            "",
            "https://mybank.com",
            "*.mybank.com",
            "mybank.com/login",
            "my bank",
        ] {
            let list = format!(r#"{{ "siteMods": {{ "neverOn": ["a.example", "{site}"] }} }}"#);
            let problem = read(&list).unwrap_err();
            assert!(problem.contains(&format!("{site:?}")), "{problem}");
        }
        for text in [
            "{",
            r#"{ "siteMods": { "neveron": ["mybank.com"] } }"#,
            r#"{ "siteMods": { "neverOn": "mybank.com" } }"#,
            r#"{ "siteMods": ["mybank.com"] }"#,
        ] {
            assert!(read(text).unwrap_err().starts_with("settings.json: "));
        }
    }
}
