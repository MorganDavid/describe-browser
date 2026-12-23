//! `core/theme`: the colours of the window, for what a view mod draws itself.

use super::{Caller, with_app};
use crate::{
    reactivity::{Key, read},
    theme::{Appearance, Theme},
};
use gpui::{Entity, WeakEntity};
use gpui_shell::{HostError, HostModule, HostObject, HostResult, HostValue};

/// The same names as in gpui-base, and a test checks that.
const TYPES_FOR_CORE_THEME: &str = r#"
  type Color = import("gpui-kit").Color;

  /** The colours of the theme. Every theme has them all, except those in `extra`. */
  export interface Theme {
    /** Text fields, menus, popovers and the selected row. */
    readonly background: Color;
    /** Normal text. Inherited, so you rarely need it. */
    readonly foreground: Color;
    /** Panels. The browser draws it, so you rarely need it. */
    readonly surface: Color;
    /** Text on `surface`. */
    readonly surface_foreground: Color;
    /** The one main button in a view. The bright colour. */
    readonly primary: Color;
    /** Text on `primary`. */
    readonly primary_foreground: Color;
    /** Ordinary buttons. */
    readonly secondary: Color;
    /** Text on `secondary`. */
    readonly secondary_foreground: Color;
    /** A quiet area, such as a group or a code block. */
    readonly muted: Color;
    /** Less important text: addresses, dates, hints, icons. */
    readonly muted_foreground: Color;
    /** A row or button under the mouse. Quiet: the bright colour is `primary`. */
    readonly accent: Color;
    /** Text on `accent`. */
    readonly accent_foreground: Color;
    /** Error text, and buttons that delete. */
    readonly destructive: Color;
    /** Text on `destructive`. */
    readonly destructive_foreground: Color;
    /** Lines between things, and around menus. */
    readonly border: Color;
    /** The edge of a text field. */
    readonly input: Color;
    /** Keyboard focus, and the line where something will be dropped. */
    readonly ring: Color;
    /** Behind selected text. Text fields use it by themselves. */
    readonly selection: Color;
    /** Colours that only some themes have: `theme.extra.recording ?? theme.destructive`. */
    readonly extra: { readonly [name: string]: Color | undefined };
  }

  /** Call it in `render()`, so that the colours follow the theme. */
  export function getTheme(): Theme;
  /** Is the window light or dark now? */
  export function getAppearance(): "light" | "dark";
  /**
   * Makes the window light or dark. Works in clicks and other events, but not while drawing.
   * The change happens just after the event.
   */
  export function setAppearance(appearance: "light" | "dark"): void;
"#;

pub(super) fn make_core_theme(caller: Caller) -> HostModule {
    HostModule::new("core/theme")
        .declarations(TYPES_FOR_CORE_THEME)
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
        .function("setAppearance", move |arguments| {
            let appearance = match arguments.value(0)?.as_str() {
                Some("light") => Appearance::Light,
                Some("dark") => Appearance::Dark,
                _ => {
                    return Err(HostError::new(
                        "setAppearance() needs \"light\" or \"dark\"",
                    ));
                }
            };
            caller.refuse_while_only_reading("setAppearance")?;
            let theme = caller.theme.clone();
            with_app(|cx| {
                // Every mod is drawn again, which can't happen while one runs.
                cx.defer(move |cx| {
                    theme
                        .update(cx, |theme, cx| theme.set_appearance(appearance, cx))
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
    let mut extra = HostObject::new();
    for (name, color) in theme.extra_colors() {
        extra = extra.field(name, color.to_string());
    }
    let mut described = HostObject::new();
    for (name, color) in theme.colors().list_with_names() {
        described = described.field(name, color.to_string());
    }
    described.field("extra", extra).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_types_name_the_colours_of_gpui_base() {
        let colors = serde_json::to_value(gpui_base::ColorTokens::light()).unwrap();
        let mut expected: Vec<_> = colors.as_object().unwrap().keys().cloned().collect();
        expected.push("extra".into());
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
