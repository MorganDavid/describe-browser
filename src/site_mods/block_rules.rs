//! Checks the files with block rules of a site mod, because the web engine says nothing
//! about mistakes in them. It also adds a rule of our own, which tells when they work.

use super::copy_of_site_mod::CopyOfSiteMod;
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs};
use uuid::Uuid;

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

/// A file that a manifest names in `declarative_net_request`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FileWithRules {
    pub path: String,
    /// Whether it is used from the start. A mod can turn the others on while it runs.
    pub is_enabled: bool,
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

/// Returns an address that is only blocked once the rules of this mod work, if any are
/// used from the start. Nothing is at that address. Each error starts with the file.
pub(super) fn check_rules_and_add_ours(
    files: &[FileWithRules],
    copy: &CopyOfSiteMod,
) -> Result<Option<String>, Vec<String>> {
    let mut mistakes = Vec::new();
    let name = Uuid::now_v7().to_string();
    let mut seen = BTreeSet::new();
    let mut is_any_enabled = false;
    for file in files {
        // One that is missing was reported already.
        let Some(place) = copy.find_file(&file.path) else {
            continue;
        };
        if !seen.insert((place.clone(), file.is_enabled)) {
            continue;
        }
        let describe = |problem: String| format!("{}: {problem}", file.path);
        let text = match fs::read_to_string(&place) {
            Ok(text) => text,
            Err(error) => {
                mistakes.push(describe(format!("could not be read: {error}")));
                continue;
            }
        };
        let highest_id = match check_rules(&text) {
            Ok(highest_id) => highest_id,
            Err(problems) => {
                mistakes.extend(problems.into_iter().map(describe));
                continue;
            }
        };
        if !file.is_enabled {
            continue;
        }
        is_any_enabled = true;
        match add_our_rule(&text, highest_id, &name) {
            Some(text) => {
                if let Err(error) = fs::write(&place, text) {
                    mistakes.push(describe(format!("the copy could not be written: {error}")));
                }
            }
            None => mistakes.push(describe("it has too many rules".into())),
        }
    }
    if !mistakes.is_empty() {
        return Err(mistakes);
    }
    // Nobody listens there, so until it is blocked it fails at once, without the network.
    Ok(is_any_enabled.then(|| format!("http://127.0.0.1:49151/change-browse/{name}")))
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

/// `text` is a list, so it ends with `]`. Writing all of it again would take long.
fn add_our_rule(text: &str, highest_id: u32, name: &str) -> Option<String> {
    let id = highest_id
        .checked_add(1)
        .filter(|id| *id <= i32::MAX as u32)?;
    let rule: Value = json!({
        "id": id,
        "priority": HIGHEST_PRIORITY,
        "action": { "type": "block" },
        "condition": { "urlFilter": name, "resourceTypes": ["main_frame"] },
    });
    let others = text.trim_end().strip_suffix(']')?;
    let comma = if highest_id == 0 { "" } else { "," };
    Some(format!("{others}{comma}{rule}]"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temporary_folder::TemporaryFolder;

    const BLOCK: &str = r#"[ { "id": 7, "action": { "type": "block" }, "condition": {} } ]
"#;

    fn check(text: &str, is_enabled: bool) -> (Result<Option<String>, Vec<String>>, String) {
        let folder = TemporaryFolder::new();
        folder.write("mod/rules/ads.json", text);
        let copy =
            CopyOfSiteMod::make(&folder.path().join("mod"), &folder.path().join("copies")).unwrap();
        let file = FileWithRules {
            path: "/rules/ads.json".into(),
            is_enabled,
        };
        let result = check_rules_and_add_ours(&[file.clone(), file], &copy);
        let text = fs::read_to_string(copy.folder().join("rules/ads.json")).unwrap();
        (result, text)
    }

    #[test]
    fn a_rule_of_ours_tells_when_the_others_work() {
        for (text, rules, id) in [(BLOCK, 2, 8), ("[]", 1, 1)] {
            let (address, text) = check(text, true);
            let address = address.unwrap().unwrap();
            let written: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(written.as_array().unwrap().len(), rules);
            let ours = &written[rules - 1];
            assert_eq!(ours["id"], id);
            let name = ours["condition"]["urlFilter"].as_str().unwrap();
            assert!(address.ends_with(name) && name.len() == 36, "{address}");
        }
        let (address, text) = check(BLOCK, false);
        assert_eq!((address, &*text), (Ok(None), BLOCK));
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
            let mistakes = check(text, true).0.unwrap_err();
            assert!(mistakes[0].starts_with("/rules/ads.json: "), "{mistakes:?}");
            assert!(mistakes[0].contains(expected), "{mistakes:?}");
        }
        // A mod could turn it on later.
        assert!(check(&changes_headers, false).0.is_err());
        let many = format!(
            "[{}]",
            [&changes_headers[1..changes_headers.len() - 2]; 99].join(",")
        );
        assert_eq!(check(&many, true).0.unwrap_err().len(), MOST_MISTAKES);
    }
}
