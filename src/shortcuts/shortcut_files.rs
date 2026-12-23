//! Understands the text of `shortcuts.json`. The format is in plans/15-shortcuts-plan.md.

use crate::actions::ActionToRun;
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::Value;
use std::{collections::BTreeMap, fmt};

/// What one line says about a key.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    /// As it was written, for problems.
    pub written_key: String,
    /// `None` turns the key off.
    pub runs: Option<ActionToRun>,
}

/// One file that is JSON, though some of its lines may be wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct UnderstoodFile {
    /// By the key, in the one way that GPUI and we write it.
    pub lines: BTreeMap<String, Line>,
    /// About the lines that aren't in `lines`.
    pub errors: Vec<String>,
}

/// Those that macOS, text fields and pages need. They are in the menu bar.
const KEYS_THAT_STAY: [&str; 5] = ["cmd-q", "cmd-x", "cmd-c", "cmd-v", "cmd-a"];
/// In the order that we write them.
const MODIFIERS: [&str; 4] = ["cmd", "ctrl", "alt", "shift"];
/// What GPUI calls the keys that don't give a character. It accepts any other name too,
/// and then nothing happens.
const NAMED_KEYS: [&str; 16] = [
    "backspace",
    "delete",
    "down",
    "end",
    "enter",
    "escape",
    "home",
    "insert",
    "left",
    "pagedown",
    "pageup",
    "right",
    "space",
    "tab",
    "up",
    "f1 to f35",
];
const LAST_FUNCTION_KEY: u8 = 35;
/// The buttons on the side of a mouse. They are written like a key, but they aren't one
/// for GPUI.
pub(super) const MOUSE_BACK: &str = "mouse-back";
pub(super) const MOUSE_FORWARD: &str = "mouse-forward";

/// Fails only if the text isn't one JSON object.
pub(super) fn understand_shortcuts(text: &str) -> Result<UnderstoodFile, String> {
    let InOrder(entries) = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut understood = UnderstoodFile::default();
    let mut written: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (written_key, value) in entries {
        // For editors and agents.
        if written_key == "$schema" {
            continue;
        }
        let key = match understand_key(&written_key) {
            Ok(key) => key,
            Err(error) => {
                understood.errors.push(format!("{written_key:?}: {error}"));
                continue;
            }
        };
        let same_key = written.entry(key.clone()).or_default();
        same_key.push(written_key.clone());
        match understand_what_it_runs(value) {
            Ok(runs) => {
                understood.lines.insert(key, Line { written_key, runs });
            }
            Err(error) => understood.errors.push(format!("{written_key:?}: {error}")),
        }
    }
    for (key, written) in written.into_iter().filter(|(_, written)| written.len() > 1) {
        // Nobody can tell which of them was meant.
        understood.lines.remove(&key);
        let written: Vec<_> = written.iter().map(|key| format!("{key:?}")).collect();
        let error = format!(
            "{} are the same key, so all of them are off. Keep one",
            written.join(" and ")
        );
        understood.errors.push(error);
    }
    Ok(understood)
}

/// Returns the only way to write this key that GPUI and we use.
fn understand_key(written: &str) -> Result<String, String> {
    if written.split_whitespace().count() != 1 || written.trim() != written {
        return Err("write one key, without spaces, such as \"cmd-shift-t\"".into());
    }
    if [MOUSE_BACK, MOUSE_FORWARD].contains(&written) {
        return Ok(written.into());
    }
    if written.to_ascii_lowercase().contains("mouse") {
        return Err(format!(
            "of a mouse, only \"{MOUSE_BACK}\" and \"{MOUSE_FORWARD}\" work, the buttons on its \
             side, without a key to hold down"
        ));
    }
    // The key can be a minus itself.
    let (modifiers, key) = match written.strip_suffix("--") {
        Some(modifiers) => (modifiers, "-"),
        None => written.rsplit_once('-').unwrap_or(("", written)),
    };
    let mut has = [false; MODIFIERS.len()];
    for modifier in modifiers.split('-').filter(|_| !modifiers.is_empty()) {
        let Some(index) = MODIFIERS.iter().position(|known| *known == modifier) else {
            let is_option = matches!(modifier, "option" | "opt");
            let hint = if is_option { " Option is \"alt\"." } else { "" };
            return Err(format!(
                "there is no \"{modifier}\" to hold down.{hint} Use {}, with \"-\" in between",
                MODIFIERS.join(", ")
            ));
        };
        if std::mem::replace(&mut has[index], true) {
            return Err(format!("it has \"{modifier}\" twice"));
        }
    }
    let [cmd, ctrl, _, shift] = has;
    let mut characters = key.chars();
    let only_character = characters.next().filter(|_| characters.next().is_none());
    let is_function_key = key.strip_prefix('f').is_some_and(|number| {
        let is_plain = !number.starts_with(['0', '+']);
        let number = number.parse::<u8>().ok().filter(|_| is_plain);
        number.is_some_and(|number| (1..=LAST_FUNCTION_KEY).contains(&number))
    });
    if key.chars().any(|character| character.is_ascii_uppercase()) {
        let hint = match only_character {
            Some(_) => ", and add \"shift\" if you mean that",
            None => "",
        };
        return Err(format!("write \"{}\"{hint}", key.to_ascii_lowercase()));
    }
    if only_character.is_none() && !is_function_key && !NAMED_KEYS.contains(&key) {
        return Err(format!(
            "there is no key \"{key}\". Write the character on it, or one of: {}",
            NAMED_KEYS.join(", ")
        ));
    }
    // macOS gives the character that Shift makes, and then leaves Shift out. So such a
    // shortcut would never work.
    if shift && only_character.is_some_and(|character| !character.is_ascii_lowercase()) {
        return Err(
            "with Shift, only a letter or a key with a name works. For any other, write the \
             character that Shift gives and leave \"shift\" out, such as \"cmd-{\" for Cmd+Shift+["
                .into(),
        );
    }
    if !cmd && !ctrl && !is_function_key {
        return Err(
            "a shortcut needs \"cmd\" or \"ctrl\", or a key from f1 up. Others are for typing"
                .into(),
        );
    }
    let held = MODIFIERS.iter().zip(has).filter(|(_, is_held)| *is_held);
    let mut parts: Vec<_> = held.map(|(modifier, _)| *modifier).collect();
    parts.push(key);
    let key = parts.join("-");
    if KEYS_THAT_STAY.contains(&key.as_str()) {
        return Err(format!(
            "this key can't be changed. Neither can the others of {}",
            KEYS_THAT_STAY.join(", ")
        ));
    }
    Ok(key)
}

/// `None` turns the key off.
fn understand_what_it_runs(value: Value) -> Result<Option<ActionToRun>, String> {
    let wrong = || {
        "write an action such as \"history.reopenLastClosedTab\", or { \"action\": …, \
         \"arguments\": { … } }, or null to turn the key off"
            .to_string()
    };
    let mut fields = match value {
        Value::Null => return Ok(None),
        Value::String(action) => {
            return Ok(Some(ActionToRun {
                action,
                arguments: Value::Null,
            }));
        }
        Value::Object(fields) => fields,
        _ => return Err(wrong()),
    };
    let Some(Value::String(action)) = fields.remove("action") else {
        return Err(wrong());
    };
    let arguments = fields.remove("arguments").unwrap_or_default();
    if !matches!(arguments, Value::Null | Value::Object(_)) {
        return Err("\"arguments\" is an object, such as { \"text\": \"github.com\" }".into());
    }
    if let Some(unknown) = fields.keys().next() {
        return Err(format!(
            "there is no \"{unknown}\" here, only \"action\" and \"arguments\""
        ));
    }
    Ok(Some(ActionToRun { action, arguments }))
}

/// A JSON object with everything in it. Otherwise the same key twice would silently be
/// the last one.
struct InOrder(Vec<(String, Value)>);

impl<'de> Deserialize<'de> for InOrder {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = InOrder;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an object with a key on the left and an action on the right")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<InOrder, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(InOrder(entries))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_are_written_in_one_way() {
        for (written, expected) in [
            ("cmd-t", "cmd-t"),
            ("shift-cmd-t", "cmd-shift-t"),
            ("alt-ctrl-cmd-left", "cmd-ctrl-alt-left"),
            ("ctrl-shift-tab", "ctrl-shift-tab"),
            ("cmd-[", "cmd-["),
            ("cmd-{", "cmd-{"),
            ("cmd--", "cmd--"),
            ("cmd-1", "cmd-1"),
            ("cmd-ö", "cmd-ö"),
            ("f5", "f5"),
            ("shift-f12", "shift-f12"),
            ("mouse-back", "mouse-back"),
            ("mouse-forward", "mouse-forward"),
        ] {
            assert_eq!(understand_key(written).as_deref(), Ok(expected));
        }
    }

    #[test]
    fn a_key_that_would_never_work_is_refused() {
        for (written, expected) in [
            ("t", "needs \"cmd\" or \"ctrl\""),
            ("alt-t", "needs \"cmd\" or \"ctrl\""),
            ("shift-enter", "needs \"cmd\" or \"ctrl\""),
            ("cmd-pagedwn", "there is no key \"pagedwn\""),
            ("cmd-f36", "there is no key \"f36\""),
            ("cmd-f05", "there is no key \"f05\""),
            ("cmd+t", "there is no key \"cmd+t\""),
            ("option-cmd-t", "Option is \"alt\""),
            ("cmd-cmd-t", "\"cmd\" twice"),
            ("cmd-T", "write \"t\", and add \"shift\""),
            ("cmd-Enter", "write \"enter\""),
            ("cmd-shift-[", "\"cmd-{\" for Cmd+Shift+["),
            ("cmd-shift-1", "with Shift"),
            ("cmd-k s", "write one key"),
            ("cmd-", "there is no key \"\""),
            ("", "write one key"),
            ("cmd-q", "can't be changed"),
            ("cmd-a", "can't be changed"),
            (
                "cmd-mouse-back",
                "only \"mouse-back\" and \"mouse-forward\" work",
            ),
            (
                "mouse-middle",
                "only \"mouse-back\" and \"mouse-forward\" work",
            ),
        ] {
            let error = understand_key(written).unwrap_err();
            assert!(error.contains(expected), "{written}: {error}");
        }
    }

    #[test]
    fn a_wrong_line_is_skipped_and_the_others_stay() {
        let understood = understand_shortcuts(
            r#"{
                "cmd-1": "a.b",
                "cmd-2": { "action": "a.c", "arguments": { "text": "x" } },
                "cmd-3": null,
                "cmd-4": 4,
                "cmd-5": { "arguments": {} },
                "cmd-6": { "action": "a.b", "arguments": "x" },
                "cmd-7": { "action": "a.b", "argument": {} },
                "seven": "a.b"
            }"#,
        )
        .unwrap();
        let keys: Vec<_> = understood.lines.keys().collect();
        assert_eq!(keys, ["cmd-1", "cmd-2", "cmd-3"]);
        let runs = |key: &str| understood.lines[key].runs.clone();
        assert_eq!(runs("cmd-1").unwrap().arguments, Value::Null);
        assert_eq!(runs("cmd-2").unwrap().arguments, json!({ "text": "x" }));
        assert_eq!(runs("cmd-3"), None);
        assert_eq!(understood.errors.len(), 5, "{:?}", understood.errors);
        for (error, key) in understood.errors.iter().zip(["4", "5", "6", "7"]) {
            assert!(error.starts_with(&format!("\"cmd-{key}\": ")), "{error}");
        }
    }

    #[test]
    fn the_same_key_twice_is_an_error_that_shows_both() {
        for other in ["shift-cmd-t", "cmd-shift-t"] {
            let text = format!(r#"{{ "cmd-shift-t": "a.b", "{other}": "a.c", "cmd-1": "a.b" }}"#);
            let understood = understand_shortcuts(&text).unwrap();
            assert_eq!(understood.lines.len(), 1);
            let expected = format!("\"cmd-shift-t\" and \"{other}\" are the same key");
            assert!(understood.errors[0].contains(&expected));
        }
    }

    #[test]
    fn something_else_than_an_object_is_refused() {
        for text in ["", "{", "[]", "\"cmd-t\"", "{ \"cmd-1\": null, }"] {
            assert!(understand_shortcuts(text).is_err(), "{text}");
        }
    }
}
