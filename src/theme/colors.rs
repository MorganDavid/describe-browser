//! The 18 colours that every theme has, and how the ones a theme leaves out follow
//! from the others. See docs/14-themes-plan.md#how-the-rest-is-worked-out.

use gpui::{Fill, Hsla};
use serde::{Deserialize, Deserializer, de};
use std::fmt;

/// Solid, because gpui-shell drops transparency when a mod reads a colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    red: u8,
    green: u8,
    blue: u8,
}

const BLACK: Color = Color::from_hex_number(0x000000);
const WHITE: Color = Color::from_hex_number(0xffffff);
/// For errors, in light and in dark themes.
const RED_ON_LIGHT: Color = Color::from_hex_number(0xb3261e);
const RED_ON_DARK: Color = Color::from_hex_number(0xf28b82);

/// Less than this is hard to read. It is what WCAG asks for normal text.
pub const LEAST_CONTRAST_OF_TEXT: f64 = 4.5;

impl Color {
    const fn from_hex_number(hex: u32) -> Self {
        Self {
            red: (hex >> 16) as u8,
            green: (hex >> 8) as u8,
            blue: hex as u8,
        }
    }

    fn understand(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        let is_hex = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        let number = u32::from_str_radix(digits, 16).ok()?;
        is_hex.then(|| Self::from_hex_number(number))
    }

    /// `share` is from 0, which changes nothing, to 1, which gives `target`.
    pub fn mix_towards(self, target: Self, share: f64) -> Self {
        let mix = |from: u8, to: u8| {
            let (from, to) = (f64::from(from), f64::from(to));
            (from + (to - from) * share).round() as u8
        };
        Self {
            red: mix(self.red, target.red),
            green: mix(self.green, target.green),
            blue: mix(self.blue, target.blue),
        }
    }

    /// From 1, which can't be seen, to 21, which is black on white.
    pub fn contrast_with(self, other: Self) -> f64 {
        let (one, other) = (self.luminance(), other.luminance());
        (one.max(other) + 0.05) / (one.min(other) + 0.05)
    }

    fn luminance(self) -> f64 {
        let linear = |part: u8| {
            let part = f64::from(part) / 255.;
            match part <= 0.04045 {
                true => part / 12.92,
                false => ((part + 0.055) / 1.055).powf(2.4),
            }
        };
        0.2126 * linear(self.red) + 0.7152 * linear(self.green) + 0.0722 * linear(self.blue)
    }

    fn is_dark(self) -> bool {
        self.contrast_with(WHITE) > self.contrast_with(BLACK)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { red, green, blue } = self;
        write!(formatter, "#{red:02x}{green:02x}{blue:02x}")
    }
}

impl From<Color> for Hsla {
    fn from(Color { red, green, blue }: Color) -> Self {
        gpui::rgb(u32::from_be_bytes([0, red, green, blue])).into()
    }
}

impl From<Color> for Fill {
    fn from(color: Color) -> Self {
        Hsla::from(color).into()
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::understand(&text).ok_or_else(|| {
            de::Error::custom(format!(
                "{text:?} isn't a solid colour, such as \"#17191d\""
            ))
        })
    }
}

macro_rules! define_colors {
    ($($name:ident),* $(,)?) => {
        /// What each is for is in the types of `core/theme`.
        #[derive(Clone, Debug, PartialEq)]
        pub struct Colors {
            $(pub $name: Color,)*
        }

        impl Colors {
            pub fn list_with_names(&self) -> impl Iterator<Item = (&'static str, Color)> {
                [$((stringify!($name), self.$name)),*].into_iter()
            }
        }

        /// The colours in a theme file. Any other name is probably misspelled.
        #[derive(Debug, Default, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct GivenColors {
            $($name: Option<Color>,)*
        }
    };
}

define_colors!(
    background,
    foreground,
    surface,
    surface_foreground,
    primary,
    primary_foreground,
    secondary,
    secondary_foreground,
    muted,
    muted_foreground,
    accent,
    accent_foreground,
    destructive,
    destructive_foreground,
    border,
    input,
    ring,
    selection,
);

impl Colors {
    /// `None` if one of the three that can't be worked out is missing.
    pub fn work_out_from(given: GivenColors) -> Option<Self> {
        let background = given.background?;
        let foreground = given.foreground?;
        let primary = given.primary?;
        let is_dark = background.is_dark();
        let surface = given.surface.unwrap_or_else(|| match is_dark {
            true => background.mix_towards(BLACK, 0.3),
            false => background.mix_towards(foreground, 0.045),
        });
        // From the colour of panels, so that each can be seen on one.
        let on_surface = |share| surface.mix_towards(foreground, share);
        let destructive = given.destructive.unwrap_or(match is_dark {
            true => RED_ON_DARK,
            false => RED_ON_LIGHT,
        });
        let easiest_to_read_on = |behind: Color| {
            let contrast = |text: &Color| text.contrast_with(behind);
            let texts = [foreground, background, WHITE, BLACK].into_iter();
            texts
                .max_by(|one, other| contrast(one).total_cmp(&contrast(other)))
                .expect("there are four")
        };
        Some(Self {
            background,
            foreground,
            surface,
            surface_foreground: given.surface_foreground.unwrap_or(foreground),
            primary,
            primary_foreground: given
                .primary_foreground
                .unwrap_or_else(|| easiest_to_read_on(primary)),
            secondary: given.secondary.unwrap_or_else(|| on_surface(0.14)),
            secondary_foreground: given.secondary_foreground.unwrap_or(foreground),
            muted: given.muted.unwrap_or_else(|| on_surface(0.04)),
            muted_foreground: given.muted_foreground.unwrap_or_else(|| on_surface(0.72)),
            accent: given
                .accent
                .unwrap_or_else(|| surface.mix_towards(background, 0.55)),
            accent_foreground: given.accent_foreground.unwrap_or(foreground),
            destructive,
            destructive_foreground: given
                .destructive_foreground
                .unwrap_or_else(|| easiest_to_read_on(destructive)),
            border: given.border.unwrap_or_else(|| on_surface(0.18)),
            input: given.input.unwrap_or_else(|| on_surface(0.28)),
            ring: given.ring.unwrap_or(primary),
            selection: given
                .selection
                .unwrap_or_else(|| background.mix_towards(primary, 0.3)),
        })
    }

    pub fn is_dark(&self) -> bool {
        self.background.is_dark()
    }

    /// Text that is hard to read on what it is meant to be on, in words for people.
    pub fn describe_text_that_is_hard_to_read(&self) -> Vec<String> {
        let on = |text, behind: &[&'static str]| -> Vec<(&'static str, &'static str)> {
            behind.iter().map(|behind| (text, *behind)).collect()
        };
        let pairs = [
            on(
                "foreground",
                &["background", "surface", "muted", "selection"],
            ),
            on(
                "muted_foreground",
                &["background", "surface", "muted", "accent"],
            ),
            on("destructive", &["background", "surface"]),
            on("surface_foreground", &["surface"]),
            on("primary_foreground", &["primary"]),
            on("secondary_foreground", &["secondary"]),
            on("accent_foreground", &["accent"]),
            on("destructive_foreground", &["destructive"]),
        ];
        let find = |wanted: &str| {
            let mut colors = self.list_with_names();
            colors.find(|(name, _)| *name == wanted).expect("a name").1
        };
        let pairs = pairs.into_iter().flatten();
        pairs
            .filter_map(|(text, behind)| {
                let contrast = find(text).contrast_with(find(behind));
                (contrast < LEAST_CONTRAST_OF_TEXT).then(|| {
                    format!(
                        "`{text}` is hard to read on `{behind}`: the contrast is {contrast:.1}, \
                         and should be at least {LEAST_CONTRAST_OF_TEXT}"
                    )
                })
            })
            .collect()
    }
}
