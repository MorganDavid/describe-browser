//! Knows how everything in the window is coloured, and with what font. It is the only
//! box that understands theme files and works out colours. What it decides reaches
//! gpui-component, and through that gpui-base, so that their parts follow too. See
//! docs/14-themes-plan.md.

mod colors;
mod theme_file;

pub use colors::{Color, Colors};
pub use theme_file::{Font, LoadedTheme};

use crate::reactivity::{Key, publish};
use gpui::{App, Context, SharedString};
use gpui_component::{ThemeConfig, ThemeMode};
use std::rc::Rc;

/// Also in the app itself, so that there is always a theme.
const DEFAULT_LIGHT: (&str, &str) = (
    "default-light",
    include_str!("../themes/default-light.json"),
);
const DEFAULT_DARK: (&str, &str) = ("default-dark", include_str!("../themes/default-dark.json"));

/// Of buttons and the like. A theme doesn't set this.
const USUAL_CORNERS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

/// The one copy of the theme. Everything that draws reads it each time, and is drawn
/// again when [`Key::Theme`] is published.
pub struct Theme {
    light: LoadedTheme,
    dark: LoadedTheme,
    appearance: Appearance,
}

impl Theme {
    /// Starts with the standard light theme. Needs `gpui_component::init` first.
    pub fn new(cx: &mut App) -> Self {
        let load = |(name, text)| {
            LoadedTheme::understand(name, text).expect("a test reads the standard themes")
        };
        let this = Self {
            light: load(DEFAULT_LIGHT),
            dark: load(DEFAULT_DARK),
            appearance: Appearance::Light,
        };
        color_components(this.loaded(), cx);
        this
    }

    fn loaded(&self) -> &LoadedTheme {
        match self.appearance {
            Appearance::Light => &self.light,
            Appearance::Dark => &self.dark,
        }
    }

    pub fn colors(&self) -> &Colors {
        &self.loaded().colors
    }

    /// Those that other themes may not have, by name.
    pub fn extra_colors(&self) -> impl Iterator<Item = (&str, Color)> {
        let colors = self.loaded().extra_colors.iter();
        colors.map(|(name, color)| (name.as_str(), *color))
    }

    pub fn font(&self) -> &Font {
        &self.loaded().font
    }

    pub fn appearance(&self) -> Appearance {
        self.appearance
    }

    pub fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        if self.appearance != appearance {
            self.appearance = appearance;
            color_components(self.loaded(), cx);
            publish(Key::Theme, cx);
        }
    }
}

/// Gives gpui-component its 100 colours, all from our 18. It works out those that
/// aren't set here from the others.
fn color_components(theme: &LoadedTheme, cx: &mut App) {
    let colors = &theme.colors;
    let Colors {
        background,
        foreground,
        surface,
        ..
    } = *colors;
    let text = |color: Color| Some(SharedString::from(color.to_string()));
    let pressed =
        |color: Color, foreground: Color, share| text(color.mix_towards(foreground, share));
    let mut config = ThemeConfig::default();
    config.name = theme.name.clone().into();
    config.mode = match colors.is_dark() {
        true => ThemeMode::Dark,
        false => ThemeMode::Light,
    };
    config.font_family = Some(theme.font.family.clone().into());
    config.font_size = Some(size_of_one_rem(&theme.font));
    config.radius = Some(USUAL_CORNERS);
    let set = &mut config.colors;
    set.background = text(background);
    set.foreground = text(foreground);
    set.caret = text(foreground);
    set.muted = text(colors.muted);
    set.muted_foreground = text(colors.muted_foreground);
    set.group_box = text(colors.muted);
    set.accent = text(colors.accent);
    set.accent_foreground = text(colors.accent_foreground);
    set.border = text(colors.border);
    set.input = text(colors.input);
    set.ring = text(colors.ring);
    set.selection = text(colors.selection);
    set.popover = text(background);
    set.popover_foreground = text(foreground);
    set.sidebar = text(surface);
    set.sidebar_foreground = text(colors.surface_foreground);
    set.title_bar = text(surface);
    // Otherwise it can hardly be seen in dark themes.
    set.switch = text(surface.mix_towards(foreground, 0.35));
    set.scrollbar_thumb = text(surface.mix_towards(foreground, 0.28));
    set.scrollbar_thumb_hover = text(surface.mix_towards(foreground, 0.42));

    set.primary = text(colors.primary);
    set.primary_foreground = text(colors.primary_foreground);
    set.primary_hover = pressed(colors.primary, colors.primary_foreground, 0.1);
    set.primary_active = pressed(colors.primary, colors.primary_foreground, 0.2);
    set.secondary = text(colors.secondary);
    set.secondary_foreground = text(colors.secondary_foreground);
    set.secondary_hover = pressed(colors.secondary, colors.secondary_foreground, 0.07);
    set.secondary_active = pressed(colors.secondary, colors.secondary_foreground, 0.14);
    set.danger = text(colors.destructive);
    set.danger_foreground = text(colors.destructive_foreground);
    set.danger_hover = pressed(colors.destructive, colors.destructive_foreground, 0.1);
    set.danger_active = pressed(colors.destructive, colors.destructive_foreground, 0.2);
    // Theirs is red text on a pale red.
    set.button_danger = set.danger.clone();
    set.button_danger_foreground = set.danger_foreground.clone();
    set.button_danger_hover = set.danger_hover.clone();
    set.button_danger_active = set.danger_active.clone();

    let config = Rc::new(config);
    gpui_component::Theme::update(cx, |theme| theme.apply_config(&config));
    // gpui-component passes the colour of popovers on as gpui-base's `surface`.
    let base_colors = &mut cx.global_mut::<gpui_base::Theme>().tokens.colors;
    base_colors.surface = surface.into();
    base_colors.surface_foreground = colors.surface_foreground.into();
}

/// So that `text_sm()`, which is 0.875 of this, is the size of normal text, as in
/// gpui-component's parts. `text_xs()` and `text_lg()` follow.
pub fn size_of_one_rem(font: &Font) -> f32 {
    font.size / 0.875
}
