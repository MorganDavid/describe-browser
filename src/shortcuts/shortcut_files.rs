//! Understands the text of `shortcuts.json`. The format is in plans/15-shortcuts-plan.md.

use crate::actions::ActionToRun;
use gpui::Modifiers;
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
    pub runs: Option<WhatAKeyRuns>,
}

/// The actions of one line.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct WhatAKeyRuns {
    /// On every press, also when the key repeats, unless `when_key_is_released` is there.
    pub when_pressed: ActionToRun,
    /// Once, when none of the line's modifiers is held any more.
    pub when_modifiers_are_released: Option<ActionToRun>,
    /// Once, when the key that isn't a modifier comes up.
    pub when_key_is_released: Option<ActionToRun>,
}

impl WhatAKeyRuns {
    pub fn every_action(&self) -> impl Iterator<Item = &ActionToRun> {
        let released = [
            &self.when_modifiers_are_released,
            &self.when_key_is_released,
        ];
        std::iter::once(&self.when_pressed).chain(released.into_iter().flatten())
    }
}

/// One file that is JSON, though some of its lines may be wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct UnderstoodFile {
    /// By the key, in the one way that GPUI and we write it.
    pub lines: BTreeMap<String, Line>,
    /// About the lines that aren't in `lines`.
    pub errors: Vec<String>,
    /// The keys without Cmd that run their shortcut also while you type in a terminal, in
    /// the one way that GPUI and we write them. `None` if the file doesn't say.
    pub shortcuts_that_also_work_inside_terminals: Option<Vec<String>>,
}

/// Not a key, but which shortcuts a terminal doesn't get. See plans/39-terminals-plan.md.
pub(super) const SHORTCUTS_THAT_ALSO_WORK_INSIDE_TERMINALS: &str =
    "shortcutsThatAlsoWorkInsideTerminals";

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
        if written_key == SHORTCUTS_THAT_ALSO_WORK_INSIDE_TERMINALS {
            let (keys, errors) = understand_shortcuts_inside_terminals(value);
            understood.shortcuts_that_also_work_inside_terminals = keys;
            understood.errors.extend(errors);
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
        match understand_what_it_runs(value, &key) {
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

/// The keys in the list, and what is wrong with the others.
fn understand_shortcuts_inside_terminals(value: Value) -> (Option<Vec<String>>, Vec<String>) {
    let name = SHORTCUTS_THAT_ALSO_WORK_INSIDE_TERMINALS;
    let Value::Array(written_keys) = value else {
        let error =
            format!("{name:?}: write a list of keys, such as [\"ctrl-tab\", \"ctrl-shift-tab\"]");
        return (None, vec![error]);
    };
    let (mut keys, mut errors) = (Vec::new(), Vec::new());
    for written_key in written_keys {
        let Value::String(written_key) = written_key else {
            errors.push(format!(
                "{name:?}: {written_key} isn't a key, such as \"ctrl-tab\""
            ));
            continue;
        };
        if [MOUSE_BACK, MOUSE_FORWARD].contains(&written_key.as_str()) {
            errors.push(format!(
                "{name:?}: {written_key:?} isn't needed: the buttons of a mouse always work"
            ));
            continue;
        }
        match understand_key(&written_key) {
            Ok(key) if split_into_modifiers_and_key(&key).0.platform => errors.push(format!(
                "{name:?}: {written_key:?} isn't needed: keys with Cmd always work"
            )),
            Ok(key) => keys.push(key),
            Err(error) => errors.push(format!("{name:?}: {written_key:?}: {error}")),
        }
    }
    (Some(keys), errors)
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

/// The modifiers of a key as [`understand_key`] writes it, and the key that isn't one, as
/// GPUI names it when it comes up.
pub(super) fn split_into_modifiers_and_key(key: &str) -> (Modifiers, &str) {
    if [MOUSE_BACK, MOUSE_FORWARD].contains(&key) {
        return (Modifiers::default(), key);
    }
    let (modifiers, key) = match key.strip_suffix("--") {
        Some(modifiers) => (modifiers, "-"),
        None => key.rsplit_once('-').unwrap_or(("", key)),
    };
    let mut held = Modifiers::default();
    for modifier in modifiers.split('-') {
        match modifier {
            "cmd" => held.platform = true,
            "ctrl" => held.control = true,
            "alt" => held.alt = true,
            "shift" => held.shift = true,
            _ => {}
        }
    }
    (held, key)
}

const WHEN_MODIFIERS_ARE_RELEASED: &str = "whenModifiersAreReleased";
const WHEN_KEY_IS_RELEASED: &str = "whenKeyIsReleased";

/// `None` turns the key off. `key` is as [`understand_key`] writes it.
fn understand_what_it_runs(value: Value, key: &str) -> Result<Option<WhatAKeyRuns>, String> {
    let wrong = || {
        "write an action such as \"history.reopenLastClosedTab\", or { \"action\": …, \
         \"arguments\": { … } }, or null to turn the key off"
            .to_string()
    };
    let mut fields = match value {
        Value::Null => return Ok(None),
        Value::String(action) => {
            return Ok(Some(WhatAKeyRuns {
                when_pressed: ActionToRun {
                    action,
                    arguments: Value::Null,
                },
                when_modifiers_are_released: None,
                when_key_is_released: None,
            }));
        }
        Value::Object(fields) => fields,
        _ => return Err(wrong()),
    };
    let Some(Value::String(action)) = fields.remove("action") else {
        return Err(wrong());
    };
    let arguments = understand_arguments(fields.remove("arguments"))?;
    let mut understand_release = |name: &str| {
        let value = fields.remove(name);
        value
            .map(|value| understand_release(name, value))
            .transpose()
    };
    let when_modifiers_are_released = understand_release(WHEN_MODIFIERS_ARE_RELEASED)?;
    let when_key_is_released = understand_release(WHEN_KEY_IS_RELEASED)?;
    if let Some(unknown) = fields.keys().next() {
        return Err(format!(
            "there is no \"{unknown}\" here, only \"action\", \"arguments\", \
             \"{WHEN_MODIFIERS_ARE_RELEASED}\" and \"{WHEN_KEY_IS_RELEASED}\""
        ));
    }
    let has_release = when_modifiers_are_released.is_some() || when_key_is_released.is_some();
    if has_release && [MOUSE_BACK, MOUSE_FORWARD].contains(&key) {
        return Err(format!(
            "a button of the mouse can't have \"{WHEN_MODIFIERS_ARE_RELEASED}\" or \
             \"{WHEN_KEY_IS_RELEASED}\""
        ));
    }
    let (modifiers, _) = split_into_modifiers_and_key(key);
    if when_modifiers_are_released.is_some() && !modifiers.modified() {
        return Err(format!(
            "\"{WHEN_MODIFIERS_ARE_RELEASED}\" needs a key with a modifier, such as \"ctrl-tab\""
        ));
    }
    Ok(Some(WhatAKeyRuns {
        when_pressed: ActionToRun { action, arguments },
        when_modifiers_are_released,
        when_key_is_released,
    }))
}

fn understand_arguments(arguments: Option<Value>) -> Result<Value, String> {
    let arguments = arguments.unwrap_or_default();
    if !matches!(arguments, Value::Null | Value::Object(_)) {
        return Err("\"arguments\" is an object, such as { \"text\": \"github.com\" }".into());
    }
    Ok(arguments)
}

/// An action, written as `"action"` is, or with its arguments as `{ "action", "arguments" }`.
fn understand_release(name: &str, value: Value) -> Result<ActionToRun, String> {
    let wrong = || {
        format!(
            "\"{name}\" is an action such as \"tab-organizer.stopGoingThroughRecentlyViewedTabs\", or \
             {{ \"action\": …, \"arguments\": {{ … }} }}"
        )
    };
    let mut fields = match value {
        Value::String(action) => {
            return Ok(ActionToRun {
                action,
                arguments: Value::Null,
            });
        }
        Value::Object(fields) => fields,
        _ => return Err(wrong()),
    };
    let Some(Value::String(action)) = fields.remove("action") else {
        return Err(wrong());
    };
    let arguments = understand_arguments(fields.remove("arguments"))?;
    if let Some(unknown) = fields.keys().next() {
        return Err(format!(
            "there is no \"{unknown}\" in \"{name}\", only \"action\" and \"arguments\""
        ));
    }
    Ok(ActionToRun { action, arguments })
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
        assert_eq!(runs("cmd-1").unwrap().when_pressed.arguments, Value::Null);
        let arguments = runs("cmd-2").unwrap().when_pressed.arguments;
        assert_eq!(arguments, json!({ "text": "x" }));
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
    fn a_file_can_list_the_shortcuts_that_also_work_inside_terminals() {
        let understood = understand_shortcuts(
            r#"{ "shortcutsThatAlsoWorkInsideTerminals": ["ctrl-tab", "shift-ctrl-tab", "f5",
                 "cmd-w", "mouse-back", "ctrl-T", 5], "ctrl-tab": null }"#,
        )
        .unwrap();
        assert_eq!(
            understood.shortcuts_that_also_work_inside_terminals,
            Some(vec![
                "ctrl-tab".into(),
                "ctrl-shift-tab".into(),
                "f5".into()
            ])
        );
        assert_eq!(understood.lines.len(), 1, "it isn't a key");
        assert_eq!(
            understood.errors,
            [
                r#""shortcutsThatAlsoWorkInsideTerminals": "cmd-w" isn't needed: keys with Cmd always work"#,
                r#""shortcutsThatAlsoWorkInsideTerminals": "mouse-back" isn't needed: the buttons of a mouse always work"#,
                r#""shortcutsThatAlsoWorkInsideTerminals": "ctrl-T": write "t", and add "shift" if you mean that"#,
                r#""shortcutsThatAlsoWorkInsideTerminals": 5 isn't a key, such as "ctrl-tab""#,
            ]
        );
        let without = understand_shortcuts(r#"{ "ctrl-tab": null }"#).unwrap();
        assert_eq!(without.shortcuts_that_also_work_inside_terminals, None);
        let wrong =
            understand_shortcuts(r#"{ "shortcutsThatAlsoWorkInsideTerminals": "ctrl-tab" }"#)
                .unwrap();
        assert_eq!(wrong.shortcuts_that_also_work_inside_terminals, None);
        assert_eq!(wrong.errors.len(), 1);
    }

    #[test]
    fn something_else_than_an_object_is_refused() {
        for text in ["", "{", "[]", "\"cmd-t\"", "{ \"cmd-1\": null, }"] {
            assert!(understand_shortcuts(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_line_can_run_actions_when_its_keys_are_released() {
        let understood = understand_shortcuts(
            r#"{
                "ctrl-tab": { "action": "a.b", "whenModifiersAreReleased": "a.c" },
                "ctrl-shift-tab": {
                    "action": "a.b",
                    "arguments": { "steps": -1 },
                    "whenModifiersAreReleased": { "action": "a.c", "arguments": { "x": 1 } },
                    "whenKeyIsReleased": "a.d"
                },
                "f5": { "action": "a.b", "whenKeyIsReleased": "a.d" },
                "f6": { "action": "a.b", "whenModifiersAreReleased": "a.c" },
                "mouse-back": { "action": "a.b", "whenKeyIsReleased": "a.d" },
                "cmd-1": { "action": "a.b", "whenKeyIsReleased": 5 },
                "cmd-2": { "action": "a.b", "whenKeyIsReleased": { "arguments": {} } },
                "cmd-3": { "action": "a.b", "whenKeyIsReleased": { "action": "a.d", "argument": {} } },
                "cmd-4": { "action": "a.b", "whenKeyIsReleased": { "action": "a.d", "arguments": 1 } },
                "cmd-5": { "action": "a.b", "whenKeysAreReleased": "a.d" }
            }"#,
        )
        .unwrap();
        let keys: Vec<_> = understood.lines.keys().collect();
        assert_eq!(keys, ["ctrl-shift-tab", "ctrl-tab", "f5"]);
        let runs = |key: &str| understood.lines[key].runs.clone().unwrap();
        let action = |action: &str, arguments| ActionToRun {
            action: action.into(),
            arguments,
        };
        assert_eq!(
            runs("ctrl-tab"),
            WhatAKeyRuns {
                when_pressed: action("a.b", Value::Null),
                when_modifiers_are_released: Some(action("a.c", Value::Null)),
                when_key_is_released: None,
            }
        );
        assert_eq!(
            runs("ctrl-shift-tab"),
            WhatAKeyRuns {
                when_pressed: action("a.b", json!({ "steps": -1 })),
                when_modifiers_are_released: Some(action("a.c", json!({ "x": 1 }))),
                when_key_is_released: Some(action("a.d", Value::Null)),
            }
        );
        let errors = understood.errors.join("\n");
        for expected in [
            "\"f6\": \"whenModifiersAreReleased\" needs a key with a modifier",
            "\"mouse-back\": a button of the mouse can't have",
            "\"cmd-1\": \"whenKeyIsReleased\" is an action such as",
            "\"cmd-2\": \"whenKeyIsReleased\" is an action such as",
            "\"cmd-3\": there is no \"argument\" in \"whenKeyIsReleased\"",
            "\"cmd-4\": \"arguments\" is an object",
            "\"cmd-5\": there is no \"whenKeysAreReleased\" here, only \"action\", \"arguments\", \
             \"whenModifiersAreReleased\" and \"whenKeyIsReleased\"",
        ] {
            assert!(errors.contains(expected), "{expected}: {errors}");
        }
        assert_eq!(understood.errors.len(), 7, "{errors}");
    }

    #[test]
    fn a_key_is_split_into_its_modifiers_and_the_rest() {
        for (key, platform, control, shift, rest) in [
            ("ctrl-tab", false, true, false, "tab"),
            ("cmd-shift-t", true, false, true, "t"),
            ("cmd--", true, false, false, "-"),
            ("f5", false, false, false, "f5"),
            ("mouse-back", false, false, false, "mouse-back"),
        ] {
            let (modifiers, found) = split_into_modifiers_and_key(key);
            let expected = (platform, control, shift, rest);
            let found = (
                modifiers.platform,
                modifiers.control,
                modifiers.shift,
                found,
            );
            assert_eq!(found, expected, "{key}");
        }
    }
}
