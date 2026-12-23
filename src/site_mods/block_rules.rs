//! Checks the files with block rules of a site mod, because the web engine says nothing
//! about mistakes in them. It also adds rules of our own, for the sites that every mod
//! must leave alone. All of it is in the standard for web extensions.

use super::copy_of_site_mod::CopyOfSiteMod;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

const KNOWN_ACTIONS: [&str; 5] = [
    "allow",
    "allowAllRequests",
    "block",
    "redirect",
    "upgradeScheme",
];
/// The first ones usually explain the rest, and lists can have 100,000 rules.
const MOST_MISTAKES: usize = 5;
/// Above every rule of the mod.
const HIGHEST_PRIORITY: i32 = i32::MAX;
/// A list of rules in every mod that can block.
const OUR_RULESET: &str = "describe-browser";
const FILE_WITH_OUR_RULES: &str = "describe-browser-rules.json";

/// A file that a manifest names in `declarative_net_request`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FileWithRules {
    pub path: String,
}

/// Only what we look at. A list can have many megabytes.
#[derive(Deserialize)]
struct Rule {
    id: u32,
    action: Action,
    #[serde(rename = "condition")]
    _condition: IgnoredAny,
}

#[derive(Deserialize)]
struct Action {
    #[serde(rename = "type")]
    kind: String,
}

/// Adds our own rules to the copy: in every file of the mod, because it can turn files on
/// and off, and in one more, for a mod that only adds rules while it runs. Returns the
/// manifest with that one. Each error starts with the file.
pub(super) fn check_rules_and_add_ours(
    files: &[FileWithRules],
    sites_to_leave_alone: &[String],
    manifest: &str,
    copy: &CopyOfSiteMod,
) -> Result<String, Vec<String>> {
    let mut mistakes = Vec::new();
    if copy.find_file(FILE_WITH_OUR_RULES).is_some() {
        let problem = "the browser needs this name for itself";
        mistakes.push(format!("{FILE_WITH_OUR_RULES}: {problem}"));
    }
    let mut seen = BTreeSet::new();
    for FileWithRules { path } in files {
        // One that is missing was reported already.
        let Some(place) = copy.find_file(path) else {
            continue;
        };
        if !seen.insert(place.clone()) {
            continue;
        }
        let checked = fs::read_to_string(&place)
            .map_err(|error| vec![format!("could not be read: {error}")])
            .and_then(|text| {
                let highest_id = check_rules(&text)?;
                add_our_rules(&text, highest_id, sites_to_leave_alone)
                    .ok_or_else(|| vec!["it has too many rules".into()])
            })
            .and_then(|text| write(&place, &text));
        if let Err(problems) = checked {
            let name_file = |problem| format!("{path}: {problem}");
            mistakes.extend(problems.into_iter().map(name_file));
        }
    }
    if !mistakes.is_empty() {
        return Err(mistakes);
    }
    // WebKit doesn't accept a list without any rule.
    let nobody = ["describe-browser.invalid".to_string()];
    let sites = match sites_to_leave_alone {
        [] => &nobody,
        sites => sites,
    };
    let rules = add_our_rules("[]", 0, sites).expect("there are few sites");
    write(&copy.folder().join(FILE_WITH_OUR_RULES), &rules)?;
    Ok(add_our_ruleset(manifest))
}

fn write(place: &Path, text: &str) -> Result<(), Vec<String>> {
    fs::write(place, text).map_err(|error| vec![format!("the copy could not be written: {error}")])
}

/// Returns the highest ID.
fn check_rules(text: &str) -> Result<u32, Vec<String>> {
    let rules: Vec<Rule> = serde_json::from_str(text)
        .map_err(|error| vec![format!("not a list of rules: {error}")])?;
    let mistakes = rules.iter().filter_map(|Rule { id, action, .. }| {
        let kind = &*action.kind;
        if kind == "modifyHeaders" {
            Some(format!(
                "rule {id} changes headers (\"modifyHeaders\"), which is never allowed: websites \
                 protect you with those"
            ))
        } else if !KNOWN_ACTIONS.contains(&kind) {
            Some(format!(
                "rule {id} has an action that isn't known: {kind:?}"
            ))
        } else if *id == 0 {
            Some("a rule has the ID 0. They start at 1".into())
        } else {
            None
        }
    });
    let mistakes: Vec<_> = mistakes.take(MOST_MISTAKES).collect();
    match mistakes.is_empty() {
        true => Ok(rules.iter().map(|rule| rule.id).max().unwrap_or(0)),
        false => Err(mistakes),
    }
}

/// Every request of a page on these sites, and of its frames, is allowed. `text` is a list,
/// so it ends with `]`. Writing all of it again would take long.
fn add_our_rules(text: &str, highest_id: u32, sites: &[String]) -> Option<String> {
    let mut whole = text.trim_end().strip_suffix(']')?.to_string();
    for (index, site) in sites.iter().enumerate() {
        let id = highest_id.checked_add(index as u32 + 1)?;
        if id > i32::MAX as u32 {
            return None;
        }
        let rule = json!({
            "id": id,
            "priority": HIGHEST_PRIORITY,
            "action": { "type": "allowAllRequests" },
            "condition": { "urlFilter": format!("||{site}^"), "resourceTypes": ["main_frame"] },
        });
        if id > 1 {
            whole.push(',');
        }
        whole.push_str(&rule.to_string());
    }
    whole.push(']');
    Some(whole)
}

fn add_our_ruleset(manifest: &str) -> String {
    let mut manifest: Value = serde_json::from_str(manifest).expect("we wrote it ourselves");
    let files = &mut manifest["declarative_net_request"]["rule_resources"];
    if !files.is_array() {
        *files = json!([]);
    }
    let files = files.as_array_mut().expect("it was just made one");
    files.push(json!({ "id": OUR_RULESET, "enabled": true, "path": FILE_WITH_OUR_RULES }));
    manifest.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const BLOCK: &str = r#"[ { "id": 7, "action": { "type": "block" }, "condition": {} } ]
"#;

    /// Returns the manifest, and how the file with rules looks afterwards.
    fn check(text: &str, sites: &[&str]) -> (Result<String, Vec<String>>, String) {
        let folder = TemporaryFolder::new();
        folder.write("mod/rules/ads.json", text);
        let copies = folder.path().join("copies");
        let copy = CopyOfSiteMod::make(&folder.path().join("mod"), &copies).unwrap();
        let file = FileWithRules {
            path: "/rules/ads.json".into(),
        };
        let sites: Vec<_> = sites.iter().map(|site| site.to_string()).collect();
        let result = check_rules_and_add_ours(&[file.clone(), file], &sites, "{}", &copy);
        assert_eq!(folder.read("mod/rules/ads.json"), text);
        if result.is_ok() {
            let ours = fs::read_to_string(copy.folder().join(FILE_WITH_OUR_RULES)).unwrap();
            let ours: Vec<Value> = serde_json::from_str(&ours).unwrap();
            assert_eq!(ours.len(), sites.len().max(1));
        }
        let text = fs::read_to_string(copy.folder().join("rules/ads.json")).unwrap();
        (result, text)
    }

    #[test]
    fn our_rules_come_last_and_win() {
        let sites = ["mybank.com", "10.0.0.1"];
        for (text, before) in [(BLOCK, 1), ("[]", 0)] {
            let (manifest, text) = check(text, &sites);
            let manifest: Value = serde_json::from_str(&manifest.unwrap()).unwrap();
            let files = &manifest["declarative_net_request"]["rule_resources"];
            assert_eq!(files[0]["id"], OUR_RULESET);
            let rules: Vec<Value> = serde_json::from_str(&text).unwrap();
            assert_eq!(rules.len(), before + 2);
            for (index, site) in sites.into_iter().enumerate() {
                let rule = &rules[before + index];
                assert_eq!(rule["id"], before * 7 + index + 1);
                assert_eq!(rule["action"]["type"], "allowAllRequests");
                assert_eq!(rule["condition"]["urlFilter"], format!("||{site}^"));
            }
        }
        // WebKit keeps what it made of the rules while they stay the same.
        assert_eq!(check(BLOCK, &[]).1.trim(), BLOCK.trim());
        assert_eq!(check(BLOCK, &sites), check(BLOCK, &sites));
    }

    #[test]
    fn a_mod_keeps_its_own_files_with_rules() {
        let files = json!([{ "id": "ads", "enabled": false, "path": "ads.json" }]);
        let manifest = json!({ "declarative_net_request": { "rule_resources": files } });
        let with_ours: Value =
            serde_json::from_str(&add_our_ruleset(&manifest.to_string())).unwrap();
        let files = &with_ours["declarative_net_request"]["rule_resources"];
        assert_eq!(files.as_array().unwrap().len(), 2);
        assert_eq!(files[0]["id"], "ads");
    }

    #[test]
    fn mistakes_name_the_file_and_the_rule() {
        let changes_headers = BLOCK.replace("block", "modifyHeaders");
        for (text, expected) in [
            (&*changes_headers, "rule 7 changes headers"),
            (&BLOCK.replace("block", "explode"), "\"explode\""),
            (&BLOCK.replace('7', "0"), "start at 1"),
            (&BLOCK.replace('7', "4294967295"), "too many"),
            (&BLOCK.replace("\"condition\"", "\"if\""), "condition"),
            ("{}", "not a list of rules"),
            ("[", "line 1"),
        ] {
            let mistakes = check(text, &["mybank.com"]).0.unwrap_err();
            assert!(mistakes[0].starts_with("/rules/ads.json: "), "{mistakes:?}");
            assert!(mistakes[0].contains(expected), "{mistakes:?}");
        }
        let many = format!(
            "[{}]",
            [&changes_headers[1..changes_headers.len() - 2]; 99].join(",")
        );
        assert_eq!(check(&many, &[]).0.unwrap_err().len(), MOST_MISTAKES);
    }
}
