//! Reads `themes/<name>.json`. See docs/14-themes-plan.md#a-theme-file.

use super::colors::{Color, Colors, GivenColors};
use serde::Deserialize;
use std::{collections::BTreeMap, ops::RangeInclusive};

/// Ships with the app.
pub const USUAL_FONT: &str = "Inter";
const USUAL_FONT_SIZE: f32 = 13.;
/// Rows with a fixed height would cut off larger text.
const FONT_SIZES: RangeInclusive<f32> = 11. ..=18.;

/// Everything that a theme says, with what it left out filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedTheme {
    /// The name of its file, without `.json`.
    pub name: String,
    pub colors: Colors,
    /// Colours that only this theme may have.
    pub extra_colors: BTreeMap<String, Color>,
    pub font: Font,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    /// Of normal text, in pixels.
    pub size: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    colors: GivenColors,
    #[serde(default)]
    extra_colors: BTreeMap<String, Color>,
    #[serde(default)]
    font: GivenFont,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct GivenFont {
    family: Option<String>,
    size: Option<f32>,
}

impl LoadedTheme {
    /// The error is for people, and doesn't name the file.
    pub fn understand(name: &str, text: &str) -> Result<Self, String> {
        let file: ThemeFile = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let colors = Colors::work_out_from(file.colors)
            .ok_or("\"colors\" needs `background`, `foreground` and `primary`")?;
        let size = file.font.size.unwrap_or(USUAL_FONT_SIZE);
        if !FONT_SIZES.contains(&size) {
            return Err(format!(
                "the font's size is {size}, and should be from {} to {}",
                FONT_SIZES.start(),
                FONT_SIZES.end()
            ));
        }
        Ok(Self {
            name: name.into(),
            colors,
            extra_colors: file.extra_colors,
            font: Font {
                family: file.font.family.unwrap_or_else(|| USUAL_FONT.into()),
                size,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::colors::LEAST_CONTRAST_OF_TEXT;

    const SMALLEST: &str = r##"{ "colors": {
        "background": "#17191d", "foreground": "#eeeeef", "primary": "#96b2d7"
    } }"##;

    #[test]
    fn three_colours_are_enough() {
        let theme = LoadedTheme::understand("small", SMALLEST).unwrap();
        assert_eq!(theme.colors.list_with_names().count(), 18);
        assert_eq!(theme.colors.surface.to_string(), "#101214");
        assert_eq!(theme.colors.ring, theme.colors.primary);
        assert_eq!(theme.font.family, "Inter");
        assert_eq!(theme.font.size, 13.);
        assert!(theme.extra_colors.is_empty());
    }

    #[test]
    fn a_given_colour_replaces_the_one_worked_out() {
        let text = SMALLEST.replace("\"primary\"", "\"border\": \"#FF0000\", \"primary\"");
        let theme = LoadedTheme::understand("red", &text).unwrap();
        assert_eq!(theme.colors.border.to_string(), "#ff0000");
    }

    #[test]
    fn mistakes_are_errors_that_say_where() {
        for (written, instead, expected) in [
            ("\"primary\"", "\"primry\"", "unknown field `primry`"),
            ("#96b2d7", "#96b2d", "\"#96b2d\" isn't a solid colour"),
            ("#96b2d7", "#96b2d780", "isn't a solid colour"),
            ("#96b2d7", "blue", "isn't a solid colour"),
            (", \"primary\": \"#96b2d7\"", "", "needs `background`"),
            ("} }", "}, \"font\": { \"size\": 30 } }", "from 11 to 18"),
            ("} }", "}, \"radius\": 4 }", "unknown field `radius`"),
        ] {
            let text = SMALLEST.replace(written, instead);
            assert_ne!(text, SMALLEST);
            let error = LoadedTheme::understand("wrong", &text).unwrap_err();
            assert!(error.contains(expected), "{error}");
        }
        let text = SMALLEST.replace("#eeeeef", "white");
        let error = LoadedTheme::understand("wrong", &text).unwrap_err();
        assert!(error.contains("line 2"), "{error}");
    }

    #[test]
    fn text_that_is_hard_to_read_is_found() {
        let text = SMALLEST.replace("#eeeeef", "#444444");
        let theme = LoadedTheme::understand("grey", &text).unwrap();
        let warnings = theme.colors.describe_text_that_is_hard_to_read();
        let expected = "`foreground` is hard to read on `background`";
        assert!(warnings[0].starts_with(expected), "{warnings:?}");
    }

    #[test]
    fn text_in_every_preset_is_easy_to_read() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
        let mut presets = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let name = path.file_stem().unwrap().to_string_lossy();
            let theme = LoadedTheme::understand(&name, &text).unwrap();
            let warnings = theme.colors.describe_text_that_is_hard_to_read();
            assert!(warnings.is_empty(), "{name}: {warnings:?}");
            // `muted_foreground` is also used on ordinary buttons.
            let colors = &theme.colors;
            let contrast = colors.muted_foreground.contrast_with(colors.secondary);
            assert!(contrast >= LEAST_CONTRAST_OF_TEXT, "{name}: {contrast}");
            presets += 1;
        }
        assert!(presets >= 2);
    }
}
