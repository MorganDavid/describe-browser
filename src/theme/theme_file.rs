//! Reads `themes/<name>.json`. See plans/14-themes-plan.md#a-theme-file.

use super::colors::{Colors, GivenColors};
use serde::{Deserialize, de::IgnoredAny};
use std::ops::RangeInclusive;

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
    /// For editors and agents.
    #[serde(default, rename = "$schema")]
    _schema: IgnoredAny,
    colors: GivenColors,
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

    const SMALLEST: &str = r##"{ "colors": {
        "background": "#17191d", "foreground": "#eeeeef", "primary": "#96b2d7"
    } }"##;

    #[test]
    fn three_colours_are_enough() {
        let theme = LoadedTheme::understand("small", SMALLEST).unwrap();
        assert_eq!(theme.colors.list_with_names().count(), 38);
        assert_eq!(theme.colors.surface.to_string(), "#0c0d0f");
        assert_eq!(theme.colors.ring, theme.colors.primary);
        assert_eq!(theme.font.family, "Inter");
        assert_eq!(theme.font.size, 13.);
    }

    #[test]
    fn a_given_colour_replaces_the_one_worked_out() {
        let text = SMALLEST.replace("\"primary\"", "\"border\": \"#FF0000\", \"primary\"");
        let theme = LoadedTheme::understand("red", &text).unwrap();
        assert_eq!(theme.colors.border.to_string(), "#ff0000");
    }

    #[test]
    fn terminals_get_colours_for_dark_or_light_unless_the_theme_gives_them() {
        let dark = LoadedTheme::understand("dark", SMALLEST).unwrap();
        assert_eq!(dark.colors.terminal_red.to_string(), "#f28b82");
        assert_eq!(dark.colors.terminal_bright_white.to_string(), "#ffffff");
        let light = SMALLEST
            .replace("#17191d", "#ffffff")
            .replace("#eeeeef", "#1f1d1a");
        let light = LoadedTheme::understand("light", &light).unwrap();
        assert_eq!(light.colors.terminal_red.to_string(), "#b3261e");
        assert_eq!(light.colors.terminal_bright_white.to_string(), "#8a867f");
        let given = SMALLEST.replace("\"primary\"", "\"terminal_cyan\": \"#00ffff\", \"primary\"");
        let given = LoadedTheme::understand("given", &given).unwrap();
        let colors = given.colors.list_terminal_colors();
        assert_eq!(colors[6].to_string(), "#00ffff");
        assert_eq!(colors[1], dark.colors.terminal_red);
    }

    #[test]
    fn terminal_text_can_be_read_in_the_themes_we_ship() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let theme = LoadedTheme::understand("shipped", &text).unwrap();
            let colors = theme.colors.list_terminal_colors().into_iter().enumerate();
            // Black in dark themes is for behind text, and grey "bright white" in light ones
            // reads only as large text.
            let meant_for_text = colors.filter(|(number, _)| match theme.colors.is_dark() {
                true => *number != 0,
                false => *number != 15,
            });
            for (number, color) in meant_for_text {
                let contrast = color.contrast_with(theme.colors.background);
                assert!(
                    contrast >= LEAST_CONTRAST_OF_TEXT,
                    "{}: terminal colour {number}: {contrast:.1}",
                    path.display()
                );
            }
        }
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

    /// Less is hard to read. It is what WCAG asks for normal text.
    const LEAST_CONTRAST_OF_TEXT: f64 = 4.5;

    /// Each text colour, and what it is meant to be on.
    const TEXT_AND_WHAT_IS_BEHIND: [(&str, &[&str]); 8] = [
        (
            "foreground",
            &["background", "surface", "muted", "selection"],
        ),
        (
            "muted_foreground",
            &["background", "surface", "muted", "accent", "secondary"],
        ),
        ("destructive", &["background", "surface"]),
        ("surface_foreground", &["surface"]),
        ("primary_foreground", &["primary"]),
        ("secondary_foreground", &["secondary"]),
        ("accent_foreground", &["accent"]),
        ("destructive_foreground", &["destructive"]),
    ];

    #[test]
    fn text_in_the_themes_we_ship_is_easy_to_read() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let theme = LoadedTheme::understand("shipped", &text).unwrap();
            let find = |wanted: &str| {
                let mut colors = theme.colors.list_with_names();
                colors.find(|(name, _)| *name == wanted).unwrap().1
            };
            for (text, all_behind) in TEXT_AND_WHAT_IS_BEHIND {
                for behind in all_behind {
                    let contrast = find(text).contrast_with(find(behind));
                    assert!(
                        contrast >= LEAST_CONTRAST_OF_TEXT,
                        "{}: `{text}` on `{behind}`: {contrast:.1}",
                        path.display()
                    );
                }
            }
        }
    }
}
