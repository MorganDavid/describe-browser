//! Reads the settings for unloading tabs from `settings.json`:
//! `{ "tabs": { "unloadTabsNotShownForMinutes": 60, "maximumLoadedTabs": 25 } }`.

use super::SettingsForUnloadingTabs;
use crate::mod_finder::TextFile;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

#[derive(Default, Deserialize)]
struct SettingsFile {
    #[serde(default)]
    tabs: Settings,
    /// For other boxes.
    #[serde(flatten)]
    _others: BTreeMap<String, serde::de::IgnoredAny>,
}

/// A misspelled name is an error, because the setting would silently be its default.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// `null` turns the timer off. Missing means the default.
    #[serde(
        default = "default_minutes",
        rename = "unloadTabsNotShownForMinutes",
        deserialize_with = "null_or_value"
    )]
    unload_tabs_not_shown_for_minutes: Option<u32>,
    #[serde(
        default = "default_maximum",
        rename = "maximumLoadedTabs",
        deserialize_with = "null_or_value"
    )]
    maximum_loaded_tabs: Option<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            unload_tabs_not_shown_for_minutes: default_minutes(),
            maximum_loaded_tabs: default_maximum(),
        }
    }
}

fn default_minutes() -> Option<u32> {
    SettingsForUnloadingTabs::default().minutes_before_unloading_a_tab_not_shown
}

fn default_maximum() -> Option<usize> {
    SettingsForUnloadingTabs::default().maximum_tabs_with_a_loaded_page
}

/// Otherwise serde would read `null` as missing, which is the default, not off.
fn null_or_value<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(deserializer)
}

/// The defaults without a file, or without `"tabs"` in it.
pub fn read_settings_for_unloading_tabs(
    file: Option<&TextFile>,
) -> Result<SettingsForUnloadingTabs, String> {
    let Some(TextFile { path, text }) = file else {
        return Ok(SettingsForUnloadingTabs::default());
    };
    let read = || -> Result<SettingsForUnloadingTabs, String> {
        let text = text.as_ref().map_err(String::clone)?;
        let settings: SettingsFile =
            serde_json::from_str(text).map_err(|error| error.to_string())?;
        if settings.tabs.maximum_loaded_tabs == Some(0) {
            return Err("\"maximumLoadedTabs\" must be at least 1, or null for no limit".into());
        }
        Ok(SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: settings
                .tabs
                .unload_tabs_not_shown_for_minutes,
            maximum_tabs_with_a_loaded_page: settings.tabs.maximum_loaded_tabs,
        })
    };
    read().map_err(|problem| format!("{}: {problem}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn read(text: &str) -> Result<SettingsForUnloadingTabs, String> {
        read_settings_for_unloading_tabs(Some(&TextFile {
            path: PathBuf::from("settings.json"),
            text: Ok(text.into()),
        }))
    }

    fn settings(minutes: Option<u32>, maximum: Option<usize>) -> SettingsForUnloadingTabs {
        SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: minutes,
            maximum_tabs_with_a_loaded_page: maximum,
        }
    }

    #[test]
    fn without_a_file_or_a_setting_the_defaults_are_used() {
        let defaults = settings(Some(60), Some(25));
        assert_eq!(read_settings_for_unloading_tabs(None), Ok(defaults));
        assert_eq!(read(r#"{ "config": "test" }"#), Ok(defaults));
        assert_eq!(read(r#"{ "tabs": {} }"#), Ok(defaults));
    }

    #[test]
    fn each_setting_is_read() {
        assert_eq!(
            read(r#"{ "tabs": { "unloadTabsNotShownForMinutes": 5, "maximumLoadedTabs": 2 } }"#),
            Ok(settings(Some(5), Some(2)))
        );
        assert_eq!(
            read(r#"{ "tabs": { "maximumLoadedTabs": 2 } }"#),
            Ok(settings(Some(60), Some(2)))
        );
    }

    #[test]
    fn null_turns_a_setting_off() {
        assert_eq!(
            read(
                r#"{ "tabs": { "unloadTabsNotShownForMinutes": null, "maximumLoadedTabs": null } }"#
            ),
            Ok(settings(None, None))
        );
    }

    #[test]
    fn mistakes_are_errors_with_the_file() {
        for text in [
            r#"{ "tabs": { "maximumloadedtabs": 2 } }"#,
            r#"{ "tabs": { "maximumLoadedTabs": -1 } }"#,
            r#"{ "tabs": { "maximumLoadedTabs": 0 } }"#,
            r#"{ "tabs": { "unloadTabsNotShownForMinutes": "an hour" } }"#,
            r#"{ "tabs": 25 }"#,
        ] {
            let problem = read(text).unwrap_err();
            assert!(problem.starts_with("settings.json: "), "{problem}");
        }
    }
}
