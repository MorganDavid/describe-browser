//! `core/theme`: the colours of the window, for what a view mod draws itself.

use super::{Caller, read_types_inside_module, with_app};
use crate::{
    reactivity::{Key, read},
    theme::{Appearance, AppearanceChoice, Theme},
};
use gpui::{Entity, WeakEntity};
use gpui_shell::{HostError, HostModule, HostObject, HostResult, HostValue};

/// The same names as in gpui-base and two of our own, and a test checks that.
const TYPES_FOR_CORE_THEME: &str = include_str!("../../types/core-theme.d.ts");

pub(super) fn make_core_theme(caller: Caller) -> HostModule {
    HostModule::new("core/theme")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_THEME))
        .function("getTheme", {
            let theme = caller.theme.clone();
            move |_| read_theme(&theme, describe_theme)
        })
        .function("getAppearance", {
            let theme = caller.theme.clone();
            move |_| {
                read_theme(&theme, |theme| match theme.appearance() {
                    Appearance::Light => "light".into(),
                    Appearance::Dark => "dark".into(),
                })
            }
        })
        .function("getAppearanceChoice", {
            let theme = caller.theme.clone();
            move |_| {
                read_theme(&theme, |theme| match theme.appearance_choice() {
                    AppearanceChoice::System => "system".into(),
                    AppearanceChoice::Light => "light".into(),
                    AppearanceChoice::Dark => "dark".into(),
                })
            }
        })
        .function("setAppearance", move |arguments| {
            let appearance_choice = match arguments.value(0)?.as_str() {
                Some("system") => AppearanceChoice::System,
                Some("light") => AppearanceChoice::Light,
                Some("dark") => AppearanceChoice::Dark,
                _ => {
                    return Err(HostError::new(
                        "setAppearance() needs \"system\", \"light\" or \"dark\"",
                    ));
                }
            };
            caller.refuse_while_only_reading("setAppearance")?;
            let theme = caller.theme.clone();
            with_app(|cx| {
                // Every mod is drawn again, which can't happen while one runs.
                cx.defer(move |cx| {
                    theme
                        .update(cx, |theme, cx| {
                            theme.choose_appearance(appearance_choice, cx)
                        })
                        .ok();
                });
                Ok(HostValue::Null)
            })
        })
}

fn read_theme(theme: &WeakEntity<Theme>, describe: impl FnOnce(&Theme) -> HostValue) -> HostResult {
    with_app(|cx| {
        read(Key::Theme);
        let theme: Option<Entity<Theme>> = theme.upgrade();
        let theme = theme.ok_or_else(|| HostError::new("the browser is closing"))?;
        Ok(describe(theme.read(cx)))
    })
}

fn describe_theme(theme: &Theme) -> HostValue {
    let mut described = HostObject::new();
    for (name, color) in theme.colors().list_with_names() {
        described = described.field(name, color.to_string());
    }
    described.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_types_name_the_colours_of_gpui_base() {
        let colors = serde_json::to_value(gpui_base::ColorTokens::light()).unwrap();
        let mut expected: Vec<_> = colors.as_object().unwrap().keys().cloned().collect();
        expected.extend(
            [
                "highlight",
                "highlight_strong",
                "behind_page_web_view",
                "dimmed",
            ]
            .map(String::from),
        );
        let terminal = [
            "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
        ];
        expected.extend(terminal.map(|color| format!("terminal_{color}")));
        expected.extend(terminal.map(|color| format!("terminal_bright_{color}")));
        expected.sort();
        let types = TYPES_FOR_CORE_THEME
            .split("export interface Theme {")
            .nth(1);
        let types = types.unwrap().split("\n  }").next().unwrap();
        let lines = types.lines();
        let mut named: Vec<_> = lines
            .filter_map(|line| line.trim().strip_prefix("readonly "))
            .map(|line| line.split(':').next().unwrap().to_string())
            .collect();
        named.sort();
        assert_eq!(named, expected);
    }
}
