//! Knows how everything in the window is coloured, and with what font. It is the only
//! box that understands theme files and works out colours. What it decides reaches
//! gpui-component, and through that gpui-base, so that their parts follow too. See
//! plans/14-themes-plan.md. It shows the light or the dark theme as macOS does, unless a
//! mod chose one.

mod choose_themes;
mod colors;
mod theme_file;

pub use choose_themes::{ChosenThemes, choose_themes};
pub use colors::{Color, Colors};
pub use theme_file::{Font, LoadedTheme};

use crate::reactivity::{Key, publish};
use gpui::{App, Context, SharedString, Window, WindowAppearance};
use gpui_component::{ThemeConfig, ThemeMode};
use std::rc::Rc;

/// What is shown: the light theme or the dark one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Light,
    Dark,
}

/// What a mod chose. `System` shows what macOS shows, and follows it when it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceChoice {
    System,
    Light,
    Dark,
}

/// The one copy of the theme. Everything that draws reads it each time, and is drawn
/// again when [`Key::Theme`] is published.
pub struct Theme {
    themes: ChosenThemes,
    appearance_choice: AppearanceChoice,
    system_appearance: Appearance,
}

impl Theme {
    /// Starts with the standard themes, following macOS in `window`, also when it
    /// changes. Needs `gpui_component::init` first.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_window_appearance(window, |theme, window, cx| {
            let system_appearance = understand_window_appearance(window.appearance());
            theme.follow_system_appearance(system_appearance, cx);
        })
        .detach();
        let this = Self {
            themes: ChosenThemes::standard(),
            appearance_choice: AppearanceChoice::System,
            system_appearance: understand_window_appearance(window.appearance()),
        };
        color_components(this.shown(), cx);
        this
    }

    fn shown(&self) -> &LoadedTheme {
        match self.appearance() {
            Appearance::Light => &self.themes.light,
            Appearance::Dark => &self.themes.dark,
        }
    }

    pub fn colors(&self) -> &Colors {
        &self.shown().colors
    }

    pub fn font(&self) -> &Font {
        &self.shown().font
    }

    /// What is shown: the choice, or what macOS shows if the choice is `System`.
    pub fn appearance(&self) -> Appearance {
        decide_shown_appearance(self.appearance_choice, self.system_appearance)
    }

    pub fn appearance_choice(&self) -> AppearanceChoice {
        self.appearance_choice
    }

    /// Publishes whenever the choice changed, even if the colours stay, so that whatever
    /// shows the choice is drawn again.
    pub fn choose_appearance(
        &mut self,
        appearance_choice: AppearanceChoice,
        cx: &mut Context<Self>,
    ) {
        if self.appearance_choice != appearance_choice {
            self.appearance_choice = appearance_choice;
            self.show_change(cx);
        }
    }

    /// When macOS changed. It only shows if the choice is `System`.
    fn follow_system_appearance(&mut self, system_appearance: Appearance, cx: &mut Context<Self>) {
        let shown_before = self.appearance();
        self.system_appearance = system_appearance;
        if self.appearance() != shown_before {
            self.show_change(cx);
        }
    }

    pub fn set_themes(&mut self, themes: ChosenThemes, cx: &mut Context<Self>) {
        if self.themes != themes {
            self.themes = themes;
            self.show_change(cx);
        }
    }

    fn show_change(&self, cx: &mut Context<Self>) {
        color_components(self.shown(), cx);
        publish(Key::Theme, cx);
    }
}

fn decide_shown_appearance(
    appearance_choice: AppearanceChoice,
    system_appearance: Appearance,
) -> Appearance {
    match appearance_choice {
        AppearanceChoice::System => system_appearance,
        AppearanceChoice::Light => Appearance::Light,
        AppearanceChoice::Dark => Appearance::Dark,
    }
}

/// Vibrant ones are only how macOS draws its own parts.
fn understand_window_appearance(window_appearance: WindowAppearance) -> Appearance {
    match window_appearance {
        WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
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

#[cfg(test)]
impl Theme {
    /// What the window does when macOS changes, which gpui can't do in tests.
    pub fn pretend_that_macos_shows(
        &mut self,
        system_appearance: Appearance,
        cx: &mut Context<Self>,
    ) {
        self.follow_system_appearance(system_appearance, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactivity::when_something_changes;
    use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
    use std::cell::Cell;

    #[test]
    fn the_shown_appearance_is_the_choice_or_else_what_macos_shows() {
        use Appearance as Shown;
        use AppearanceChoice as Chosen;
        for (choice, macos, shown) in [
            (Chosen::System, Shown::Light, Shown::Light),
            (Chosen::System, Shown::Dark, Shown::Dark),
            (Chosen::Light, Shown::Light, Shown::Light),
            (Chosen::Light, Shown::Dark, Shown::Light),
            (Chosen::Dark, Shown::Light, Shown::Dark),
            (Chosen::Dark, Shown::Dark, Shown::Dark),
        ] {
            assert_eq!(decide_shown_appearance(choice, macos), shown);
        }
    }

    #[test]
    fn vibrant_appearances_of_macos_are_light_or_dark() {
        use WindowAppearance as Window;
        assert_eq!(
            understand_window_appearance(Window::Light),
            Appearance::Light
        );
        assert_eq!(
            understand_window_appearance(Window::VibrantLight),
            Appearance::Light
        );
        assert_eq!(understand_window_appearance(Window::Dark), Appearance::Dark);
        assert_eq!(
            understand_window_appearance(Window::VibrantDark),
            Appearance::Dark
        );
    }

    /// A theme in a window of tests, which macOS shows light, and how often it published.
    fn start_theme(
        cx: &mut TestAppContext,
    ) -> (Entity<Theme>, Rc<Cell<usize>>, &mut VisualTestContext) {
        cx.update(gpui_component::init);
        let times_published = Rc::new(Cell::new(0));
        let counted = times_published.clone();
        cx.update(|cx| {
            when_something_changes(
                move |key, _| {
                    if key == Key::Theme {
                        counted.set(counted.get() + 1);
                    }
                },
                cx,
            )
        });
        let cx = cx.add_empty_window();
        let theme = cx.update(|window, cx| cx.new(|cx| Theme::new(window, cx)));
        (theme, times_published, cx)
    }

    fn show_what_macos_shows(
        theme: &Entity<Theme>,
        appearance: Appearance,
        cx: &mut VisualTestContext,
    ) {
        theme.update(cx, |theme, cx| {
            theme.pretend_that_macos_shows(appearance, cx)
        });
    }

    fn choose(theme: &Entity<Theme>, choice: AppearanceChoice, cx: &mut VisualTestContext) {
        theme.update(cx, |theme, cx| theme.choose_appearance(choice, cx));
    }

    fn shown(theme: &Entity<Theme>, cx: &mut VisualTestContext) -> (Appearance, bool) {
        theme.read_with(cx, |theme, _| {
            (theme.appearance(), theme.colors().is_dark())
        })
    }

    #[gpui::test]
    fn it_follows_macos_until_a_mod_chooses_light_or_dark(cx: &mut TestAppContext) {
        let (theme, times_published, cx) = start_theme(cx);
        let choice =
            |cx: &mut VisualTestContext| theme.read_with(cx, |theme, _| theme.appearance_choice());
        assert_eq!(choice(cx), AppearanceChoice::System);
        assert_eq!(shown(&theme, cx), (Appearance::Light, false));

        show_what_macos_shows(&theme, Appearance::Dark, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Dark, true));
        assert_eq!(times_published.get(), 1);
        // The same again changes nothing.
        show_what_macos_shows(&theme, Appearance::Dark, cx);
        assert_eq!(times_published.get(), 1);

        // Light stays light, whatever macOS shows, and macOS publishes nothing.
        choose(&theme, AppearanceChoice::Light, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Light, false));
        assert_eq!(times_published.get(), 2);
        show_what_macos_shows(&theme, Appearance::Light, cx);
        show_what_macos_shows(&theme, Appearance::Dark, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Light, false));
        assert_eq!(times_published.get(), 2);

        // System shows what macOS shows now, and follows it again.
        choose(&theme, AppearanceChoice::System, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Dark, true));
        assert_eq!(times_published.get(), 3);
        show_what_macos_shows(&theme, Appearance::Light, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Light, false));
        assert_eq!(times_published.get(), 4);
    }

    #[gpui::test]
    fn a_new_choice_is_published_even_if_the_colours_stay(cx: &mut TestAppContext) {
        let (theme, times_published, cx) = start_theme(cx);
        // macOS is light, so the colours stay, but a toggle shows the new choice.
        choose(&theme, AppearanceChoice::Light, cx);
        assert_eq!(times_published.get(), 1);
        choose(&theme, AppearanceChoice::Light, cx);
        assert_eq!(times_published.get(), 1);
        choose(&theme, AppearanceChoice::System, cx);
        assert_eq!(times_published.get(), 2);
        assert_eq!(shown(&theme, cx), (Appearance::Light, false));

        choose(&theme, AppearanceChoice::Dark, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Dark, true));
        // Dark stays dark, whatever macOS shows.
        show_what_macos_shows(&theme, Appearance::Dark, cx);
        show_what_macos_shows(&theme, Appearance::Light, cx);
        assert_eq!(shown(&theme, cx), (Appearance::Dark, true));
        assert_eq!(times_published.get(), 3);
    }
}
