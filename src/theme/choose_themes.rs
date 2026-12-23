//! Reads `settings.json`, and chooses the two themes it asks for. See
//! docs/14-themes-plan.md#choosing-one.

use super::theme_file::{LoadedTheme, USUAL_FONT};
use crate::mod_finder::{TextFile, ThemeFiles};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

/// Also in the app itself, so that there is always a theme.
const DEFAULT_LIGHT: (&str, &str) = (
    "default-light",
    include_str!("../../themes/default-light.json"),
);
const DEFAULT_DARK: (&str, &str) = (
    "default-dark",
    include_str!("../../themes/default-dark.json"),
);

/// The theme for a light window, and the one for a dark window.
#[derive(Clone, Debug, PartialEq)]
pub struct ChosenThemes {
    pub light: LoadedTheme,
    pub dark: LoadedTheme,
    /// Why files were refused, with their paths. Something else was chosen for them.
    pub errors: Vec<String>,
    /// Settings that were ignored.
    pub warnings: Vec<String>,
}

#[derive(Default, Deserialize)]
struct SettingsFile {
    /// For editors and agents.
    #[serde(default, rename = "$schema")]
    _schema: serde::de::IgnoredAny,
    #[serde(default)]
    theme: NamesOfThemes,
    /// For the site mods box, which checks it.
    #[serde(default, rename = "siteMods")]
    _site_mods: serde::de::IgnoredAny,
    /// From a newer browser, or misspelled.
    #[serde(flatten)]
    unknown: BTreeMap<String, serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NamesOfThemes {
    light: Option<String>,
    dark: Option<String>,
}

impl ChosenThemes {
    pub fn standard() -> Self {
        Self {
            light: read_standard_theme(DEFAULT_LIGHT),
            dark: read_standard_theme(DEFAULT_DARK),
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Fonts that aren't in `installed_fonts`, in words for people.
    pub fn describe_missing_fonts(&self, installed_fonts: &[String]) -> Vec<String> {
        let themes = [&self.light, &self.dark].into_iter();
        let missing = themes.filter(|theme| {
            let family = &theme.font.family;
            family != USUAL_FONT && !installed_fonts.contains(family)
        });
        let mut warnings: Vec<_> = missing
            .map(|theme| {
                let (name, family) = (&theme.name, &theme.font.family);
                format!("the font {family:?} of the theme \"{name}\" isn't installed")
            })
            .collect();
        // Both may be the same one.
        warnings.dedup();
        warnings
    }
}

/// Whatever can't be used is replaced: your copy of a theme by the shipped one, and
/// anything else by the standard theme.
pub fn choose_themes(files: &ThemeFiles) -> ChosenThemes {
    let mut errors = Vec::new();
    let settings = files.settings.as_ref().map(read_settings);
    let settings = settings.unwrap_or_else(|| Ok(SettingsFile::default()));
    let settings = settings.unwrap_or_else(|error| {
        errors.push(error);
        SettingsFile::default()
    });
    let settings_path = match &files.settings {
        Some(TextFile { path, .. }) => path.display().to_string(),
        None => String::new(),
    };
    let unknown = settings.unknown.keys();
    let warnings = unknown.map(|name| format!("{settings_path}: there is no setting {name:?}"));
    let mut choose = |name: Option<String>, standard: (&str, &str)| {
        let name = name.unwrap_or_else(|| standard.0.into());
        let copies = files.themes.get(&name).map_or(&[][..], Vec::as_slice);
        if copies.is_empty() && name != standard.0 {
            let installed: Vec<_> = files.themes.keys().map(String::as_str).collect();
            errors.push(format!(
                "{settings_path}: there is no theme \"{name}\". There are: {}",
                installed.join(", ")
            ));
        }
        for TextFile { path, text } in copies {
            let text = text.as_ref().map_err(String::clone);
            match text.and_then(|text| LoadedTheme::understand(&name, text)) {
                Ok(theme) => return theme,
                Err(error) => errors.push(format!("{}: {error}", path.display())),
            }
        }
        read_standard_theme(standard)
    };
    let light = choose(settings.theme.light, DEFAULT_LIGHT);
    let dark = choose(settings.theme.dark, DEFAULT_DARK);
    // Both may be the same one, and then everything wrong with it is there twice.
    let mut seen = HashSet::new();
    errors.retain(|error| seen.insert(error.clone()));
    ChosenThemes {
        light,
        dark,
        errors,
        warnings: warnings.collect(),
    }
}

fn read_settings(TextFile { path, text }: &TextFile) -> Result<SettingsFile, String> {
    let settings = text.as_ref().map_err(String::clone);
    let settings =
        settings.and_then(|text| serde_json::from_str(text).map_err(|error| error.to_string()));
    settings.map_err(|error| format!("{}: {error}", path.display()))
}

fn read_standard_theme((name, text): (&str, &str)) -> LoadedTheme {
    LoadedTheme::understand(name, text).expect("a test reads the standard themes")
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: &str = r##"{ "colors": {
        "background": "#ff0000", "foreground": "#ffffff", "primary": "#00ff00"
    } }"##;

    fn file(path: &str, text: &str) -> TextFile {
        TextFile {
            path: path.into(),
            text: Ok(text.into()),
        }
    }

    fn files(settings: &str, themes: &[(&str, &[&str])]) -> ThemeFiles {
        let copies = |name: &str, texts: &[&str]| {
            let files = texts.iter().enumerate();
            files
                .map(|(index, text)| file(&format!("{index}/{name}.json"), text))
                .collect()
        };
        let themes = themes.iter();
        ThemeFiles {
            settings: Some(file("settings.json", settings)),
            themes: themes
                .map(|(name, texts)| (name.to_string(), copies(name, texts)))
                .collect(),
        }
    }

    #[test]
    fn without_files_there_are_the_standard_themes() {
        assert_eq!(
            choose_themes(&ThemeFiles::default()),
            ChosenThemes::standard()
        );
        assert!(!ChosenThemes::standard().light.colors.is_dark());
        assert!(ChosenThemes::standard().dark.colors.is_dark());
    }

    #[test]
    fn settings_choose_one_or_both() {
        let settings = r#"{ "theme": { "dark": "red" } }"#;
        let chosen = choose_themes(&files(settings, &[("red", &[RED])]));
        assert_eq!(chosen.errors, [""; 0]);
        assert_eq!(chosen.light, ChosenThemes::standard().light);
        assert_eq!(chosen.dark.colors.background.to_string(), "#ff0000");
    }

    #[test]
    fn what_can_not_be_used_is_replaced_and_named() {
        let both = r#"{ "theme": { "light": "red", "dark": "red" } }"#;
        let standard = || ChosenThemes::standard().light;
        // The next copy is used.
        let chosen = choose_themes(&files(both, &[("red", &["{", RED])]));
        assert_eq!(chosen.light.colors.background.to_string(), "#ff0000");
        assert_eq!(chosen.errors.len(), 1);
        assert!(
            chosen.errors[0].starts_with("0/red.json: "),
            "{:?}",
            chosen.errors
        );

        for (files, expected) in [
            (files(both, &[("red", &["{"])]), "0/red.json: "),
            (
                files(both, &[("blue", &[RED])]),
                "settings.json: there is no theme \"red\". There are: blue",
            ),
            (files("{", &[]), "settings.json: "),
            (
                files(r#"{ "theme": { "lite": "red" } }"#, &[]),
                "unknown field `lite`",
            ),
        ] {
            let chosen = choose_themes(&files);
            assert_eq!(chosen.light, standard());
            assert_eq!(chosen.errors.len(), 1, "{:?}", chosen.errors);
            assert!(chosen.errors[0].contains(expected), "{:?}", chosen.errors);
        }
    }

    #[test]
    fn unknown_settings_are_only_a_warning() {
        let settings = r#"{ "theme": { "light": "red" }, "shortcuts": {} }"#;
        let chosen = choose_themes(&files(settings, &[("red", &[RED])]));
        assert_eq!(chosen.errors, [""; 0]);
        let expected = "settings.json: there is no setting \"shortcuts\"";
        assert_eq!(chosen.warnings, [expected]);
        assert_eq!(chosen.light.name, "red");
    }

    #[test]
    fn a_font_that_is_not_installed_is_named() {
        let mut chosen = ChosenThemes::standard();
        // It ships with the app.
        assert!(chosen.describe_missing_fonts(&[]).is_empty());
        chosen.dark.font.family = "Nowhere".into();
        let missing = chosen.describe_missing_fonts(&["Menlo".into()]);
        assert_eq!(
            missing,
            ["the font \"Nowhere\" of the theme \"default-dark\" isn't installed"]
        );
        assert!(
            chosen
                .describe_missing_fonts(&["Nowhere".into()])
                .is_empty()
        );
    }
}
