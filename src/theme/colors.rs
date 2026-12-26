//! The 38 colours that every theme has, and how the ones a theme leaves out follow
//! from the others. See plans/14-themes-plan.md#how-the-rest-is-worked-out. The last 16 are
//! for programs in terminals: see plans/39-terminals-plan.md.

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
/// Behind text in pages. Those have colours of their own, so the theme says little about what
/// is easy to see there. These two are, on white and on black.
const YELLOW: Color = Color::from_hex_number(0xffe066);
const ORANGE: Color = Color::from_hex_number(0xff9632);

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

    /// Red, green and blue, from 0 to 255.
    pub fn red_green_and_blue(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }

    /// Black or white, whichever is easier to read on this.
    pub fn text_on_it(self) -> Self {
        match self.is_dark() {
            true => WHITE,
            false => BLACK,
        }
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
    highlight,
    highlight_strong,
    behind_page_web_view,
    dimmed,
    terminal_black,
    terminal_red,
    terminal_green,
    terminal_yellow,
    terminal_blue,
    terminal_magenta,
    terminal_cyan,
    terminal_white,
    terminal_bright_black,
    terminal_bright_red,
    terminal_bright_green,
    terminal_bright_yellow,
    terminal_bright_blue,
    terminal_bright_magenta,
    terminal_bright_cyan,
    terminal_bright_white,
);

/// The sixteen colours that programs in a terminal ask for by number, from black to bright
/// white, for a theme that gives none of its own. Each can be read on `#17191d`, except black,
/// which is for behind text. Measured in plans/39-terminals-experiment-results.md.
const TERMINAL_COLORS_FOR_DARK_THEMES: [Color; 16] = [
    Color::from_hex_number(0x3b3f47),
    RED_ON_DARK,
    Color::from_hex_number(0x8cc98a),
    Color::from_hex_number(0xe2c06e),
    Color::from_hex_number(0x82aaf0),
    Color::from_hex_number(0xd39ae8),
    Color::from_hex_number(0x6cc9d4),
    Color::from_hex_number(0xc5c9d1),
    Color::from_hex_number(0x8b919c),
    Color::from_hex_number(0xffa59e),
    Color::from_hex_number(0xa6e3a1),
    Color::from_hex_number(0xf5d88f),
    Color::from_hex_number(0xa3c2ff),
    Color::from_hex_number(0xe6b8ff),
    Color::from_hex_number(0x93e0e8),
    WHITE,
];

/// The same for light themes. Each can be read as text on white, "white" too.
const TERMINAL_COLORS_FOR_LIGHT_THEMES: [Color; 16] = [
    Color::from_hex_number(0x1f1d1a),
    RED_ON_LIGHT,
    Color::from_hex_number(0x1a7431),
    Color::from_hex_number(0x7d5800),
    Color::from_hex_number(0x2f5bea),
    Color::from_hex_number(0x8a3fb0),
    Color::from_hex_number(0x0b6b75),
    Color::from_hex_number(0x6e6a64),
    Color::from_hex_number(0x5e5a54),
    Color::from_hex_number(0xc4302b),
    Color::from_hex_number(0x22803b),
    Color::from_hex_number(0x8f6600),
    Color::from_hex_number(0x2052cc),
    Color::from_hex_number(0x9b47c2),
    Color::from_hex_number(0x0d7c87),
    Color::from_hex_number(0x8a867f),
];

impl Colors {
    /// `None` if one of the three that can't be worked out is missing.
    pub fn work_out_from(given: GivenColors) -> Option<Self> {
        let background = given.background?;
        let foreground = given.foreground?;
        let primary = given.primary?;
        let is_dark = background.is_dark();
        let surface = given.surface.unwrap_or_else(|| match is_dark {
            true => background.mix_towards(BLACK, 0.5),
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
        let terminal = match is_dark {
            true => TERMINAL_COLORS_FOR_DARK_THEMES,
            false => TERMINAL_COLORS_FOR_LIGHT_THEMES,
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
            highlight: given.highlight.unwrap_or(YELLOW),
            highlight_strong: given.highlight_strong.unwrap_or(ORANGE),
            // Like the panels, which are usually around the page.
            behind_page_web_view: given.behind_page_web_view.unwrap_or(surface),
            // In dark themes too, so that what is behind goes back instead of being tinted.
            dimmed: given.dimmed.unwrap_or(BLACK),
            terminal_black: given.terminal_black.unwrap_or(terminal[0]),
            terminal_red: given.terminal_red.unwrap_or(terminal[1]),
            terminal_green: given.terminal_green.unwrap_or(terminal[2]),
            terminal_yellow: given.terminal_yellow.unwrap_or(terminal[3]),
            terminal_blue: given.terminal_blue.unwrap_or(terminal[4]),
            terminal_magenta: given.terminal_magenta.unwrap_or(terminal[5]),
            terminal_cyan: given.terminal_cyan.unwrap_or(terminal[6]),
            terminal_white: given.terminal_white.unwrap_or(terminal[7]),
            terminal_bright_black: given.terminal_bright_black.unwrap_or(terminal[8]),
            terminal_bright_red: given.terminal_bright_red.unwrap_or(terminal[9]),
            terminal_bright_green: given.terminal_bright_green.unwrap_or(terminal[10]),
            terminal_bright_yellow: given.terminal_bright_yellow.unwrap_or(terminal[11]),
            terminal_bright_blue: given.terminal_bright_blue.unwrap_or(terminal[12]),
            terminal_bright_magenta: given.terminal_bright_magenta.unwrap_or(terminal[13]),
            terminal_bright_cyan: given.terminal_bright_cyan.unwrap_or(terminal[14]),
            terminal_bright_white: given.terminal_bright_white.unwrap_or(terminal[15]),
        })
    }

    pub fn is_dark(&self) -> bool {
        self.background.is_dark()
    }

    /// For programs in a terminal, from black to bright white.
    pub fn list_terminal_colors(&self) -> [Color; 16] {
        [
            self.terminal_black,
            self.terminal_red,
            self.terminal_green,
            self.terminal_yellow,
            self.terminal_blue,
            self.terminal_magenta,
            self.terminal_cyan,
            self.terminal_white,
            self.terminal_bright_black,
            self.terminal_bright_red,
            self.terminal_bright_green,
            self.terminal_bright_yellow,
            self.terminal_bright_blue,
            self.terminal_bright_magenta,
            self.terminal_bright_cyan,
            self.terminal_bright_white,
        ]
    }
}
