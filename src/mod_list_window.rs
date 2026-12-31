//! The window with the list of mods, which Mods → Show All Mods… opens. It says what each mod is
//! and what it can do. It is a window of the browser's own, drawn here and not by a mod, so that
//! no mod can draw in it, cover it or change what it says about mods. It only shows.
//! See plans/45-mod-permissions-fetch-and-mod-list-plan.md.

use crate::{
    installed_mods::InstalledMods,
    layout::{describe_title_bar, render_strip_that_moves_window},
    mod_finder::{
        InstalledMod, ModKind, PermissionOfMod, PermissionsOfMod, WebsiteThatModMayUse,
        WhatModMayDo, WhereSiteModRuns,
    },
    reactivity::{Key, when_something_changes},
    secrets_of_mods::WhereSecretsAreKept,
    shortcuts::keep_shortcuts_out_of_window,
    theme::{Colors, Theme, size_of_one_rem},
};
use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Div, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, WindowBounds, WindowHandle,
    WindowOptions, div, prelude::FluentBuilder as _, px, relative, size, svg,
};
use std::{cell::Cell, collections::BTreeSet, rc::Rc};

const TITLE: &str = "Mods";
const WIDTH: f32 = 480.;
const HEIGHT: f32 = 640.;
const SMALLEST_WIDTH: f32 = 320.;
const SMALLEST_HEIGHT: f32 = 240.;

/// Opens the window, or brings the open one to the front.
pub type ShowModList = Box<dyn Fn(&mut App)>;

struct Group {
    kind: Option<ModKind>,
    icon: &'static str,
    name: &'static str,
    about: &'static str,
}

const GROUPS: [Group; 4] = [
    Group {
        kind: Some(ModKind::View),
        icon: "icons/panel-left.svg",
        name: "View mods",
        about: "Add visual elements, like menus and tab lists",
    },
    Group {
        kind: Some(ModKind::Data),
        icon: "icons/database.svg",
        name: "Data mods",
        about: "Store and manipulate data",
    },
    Group {
        kind: Some(ModKind::Site),
        icon: "icons/globe.svg",
        name: "Site mods",
        about: "Safari extensions. Change how websites behave",
    },
    Group {
        kind: None,
        icon: "icons/triangle-alert.svg",
        name: "Can't be read",
        about: "There is a mistake in mod.json",
    },
];

/// Until the window of the browser closes, which closes this one too.
pub fn make_mod_list_window(
    installed_mods: &Entity<InstalledMods>,
    theme: &Entity<Theme>,
    where_secrets_are_kept: WhereSecretsAreKept,
    window_of_browser: AnyWindowHandle,
    cx: &mut App,
) -> ShowModList {
    let opened: Rc<Cell<Option<WindowHandle<ModListWindow>>>> = Rc::default();
    let redrawn = opened.clone();
    let redraw = move |key, cx: &mut App| {
        if matches!(key, Key::InstalledMods | Key::Theme)
            && let Some(opened) = redrawn.get()
        {
            // What changed is still being changed now. Fails if the user has closed it.
            cx.defer(move |cx| {
                opened.update(cx, |_, _, cx| cx.notify()).ok();
            });
        }
    };
    when_something_changes(redraw, cx);
    let closed = opened.clone();
    let close_with_browser = move |cx: &mut App, closed_window| {
        if closed_window == window_of_browser.window_id()
            && let Some(opened) = closed.take()
        {
            cx.defer(move |cx| {
                opened
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            });
        }
    };
    cx.on_window_closed(close_with_browser).detach();
    let (installed_mods, theme) = (installed_mods.downgrade(), theme.downgrade());
    let is_opening: Rc<Cell<bool>> = Rc::default();
    Box::new(move |cx| {
        let (opened, installed_mods) = (opened.clone(), installed_mods.clone());
        let is_opening = is_opening.clone();
        let theme = theme.clone();
        // The window may be busy while a menu item is chosen.
        cx.defer(move |cx| {
            let bring_to_front =
                |_: &mut ModListWindow, window: &mut Window, _: &mut Context<_>| {
                    window.activate_window();
                };
            let is_open = opened.get();
            let is_open = is_open.is_some_and(|opened| opened.update(cx, bring_to_front).is_ok());
            if is_open || is_opening.get() {
                return;
            }
            let (Some(installed_mods), Some(theme)) = (installed_mods.upgrade(), theme.upgrade())
            else {
                return; // The browser is closing.
            };
            let options = WindowOptions {
                titlebar: Some(describe_title_bar(TITLE)),
                window_bounds: Some(WindowBounds::centered(
                    None,
                    size(px(WIDTH), px(HEIGHT)),
                    cx,
                )),
                window_min_size: Some(size(px(SMALLEST_WIDTH), px(SMALLEST_HEIGHT))),
                ..Default::default()
            };
            let made = cx.open_window(options, move |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    // So that keys come here.
                    focus.focus(window, cx);
                    ModListWindow {
                        installed_mods,
                        theme,
                        where_secrets_are_kept,
                        focus,
                    }
                })
            });
            is_opening.set(true);
            let (is_opening, opened) = (is_opening.clone(), opened.clone());
            cx.spawn(async move |_| {
                match made.await {
                    Ok(made) => opened.set(Some(made)),
                    Err(error) => eprintln!("could not open the list of mods: {error:#}"),
                }
                is_opening.set(false);
            })
            .detach();
        });
    })
}

pub struct ModListWindow {
    installed_mods: Entity<InstalledMods>,
    theme: Entity<Theme>,
    where_secrets_are_kept: WhereSecretsAreKept,
    focus: FocusHandle,
}

impl ModListWindow {
    /// Those that are on, by title.
    fn list_mods_of_kind(&self, kind: Option<ModKind>, cx: &App) -> Vec<InstalledMod> {
        let mods = self.installed_mods.read(cx).list().iter();
        mods.filter(|installed| installed.is_enabled && installed.kind == kind)
            .cloned()
            .collect()
    }

    fn render_group(&self, group: &Group, mods: &[InstalledMod], colors: &Colors) -> Div {
        let icon = div()
            .flex()
            .flex_none()
            .size(px(40.))
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(colors.secondary)
            .child(
                svg()
                    .path(group.icon)
                    .size(px(20.))
                    .text_color(colors.foreground),
            );
        let heading = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(20.))
                    .line_height(relative(1.3))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(group.name),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .line_height(relative(1.45))
                    .text_color(colors.muted_foreground)
                    .child(group.about),
            );
        let rows = mods.iter().enumerate();
        let rows = rows.map(|(place, installed)| {
            render_mod(installed, place == 0, self.where_secrets_are_kept, colors)
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(icon)
                    .child(heading),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(colors.border)
                    .bg(colors.background)
                    .children(rows),
            )
    }
}

fn render_mod(
    installed: &InstalledMod,
    is_first: bool,
    where_secrets_are_kept: WhereSecretsAreKept,
    colors: &Colors,
) -> Div {
    let what_it_can_do = say_what_mod_can_do(installed, where_secrets_are_kept).into_iter();
    let what_it_can_do = what_it_can_do.map(|line| {
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                svg()
                    .path("icons/key-round.svg")
                    .flex_none()
                    .mt(px(3.))
                    .size(px(14.))
                    .text_color(colors.muted_foreground),
            )
            .child(div().flex_1().min_w_0().child(line))
    });
    let what_it_can_do: Vec<_> = what_it_can_do.collect();
    let id = installed.id.clone();
    div()
        .debug_selector(move || format!("mod {id}"))
        .flex()
        .flex_col()
        .flex_none()
        .px(px(16.))
        .py(px(13.))
        .gap(px(3.))
        .when(!is_first, |row| {
            row.border_t_1().border_color(colors.border)
        })
        .child(
            div()
                .text_size(px(16.))
                .line_height(relative(1.35))
                .font_weight(FontWeight::SEMIBOLD)
                .child(installed.title.clone()),
        )
        .when(!installed.description.is_empty(), |row| {
            row.child(
                div()
                    .text_size(px(14.))
                    .line_height(relative(1.45))
                    .text_color(colors.muted_foreground)
                    .child(installed.description.clone()),
            )
        })
        .when(!what_it_can_do.is_empty(), |row| {
            row.child(
                div()
                    .flex()
                    .flex_col()
                    .pt(px(4.))
                    .gap(px(2.))
                    .text_size(px(14.))
                    .line_height(relative(1.45))
                    .children(what_it_can_do),
            )
        })
}

/// In plain words, a line for each thing. Empty for a mod that only draws or keeps data.
fn say_what_mod_can_do(
    installed: &InstalledMod,
    where_secrets_are_kept: WhereSecretsAreKept,
) -> Vec<String> {
    match &installed.what_it_may_do {
        None => Vec::new(),
        Some(WhatModMayDo::WithPermissions(permissions)) => {
            say_permissions(permissions, where_secrets_are_kept)
        }
        Some(WhatModMayDo::OnWebsites { runs_on, programs }) => {
            let mut lines = match runs_on {
                Some(runs_on) => say_where_site_mod_runs(runs_on),
                None => vec!["Doesn't run, because of a mistake in its files".into()],
            };
            lines.extend(
                programs
                    .iter()
                    .map(|program| format!("Can run {program} on this Mac, after asking you")),
            );
            lines
        }
    }
}

fn say_permissions(
    permissions: &PermissionsOfMod,
    where_secrets_are_kept: WhereSecretsAreKept,
) -> Vec<String> {
    let granted = permissions
        .granted
        .iter()
        .map(|permission| match permission {
            PermissionOfMod::ReadTextOfPages => "Can read the text of open pages".into(),
            PermissionOfMod::OpenAnyPage => "Can open any web page".into(),
            PermissionOfMod::KeepSecrets => match where_secrets_are_kept {
                WhereSecretsAreKept::InTheKeychain => "Can keep secrets in your Keychain".into(),
                WhereSecretsAreKept::InAFileThatIsNotEncrypted => {
                    "Can keep secrets, in a file that isn't encrypted, because this build of \
                     Describe isn't a release"
                        .into()
                }
            },
        });
    let to_fetch_from = name_websites(&permissions.websites_to_fetch_from)
        .into_iter()
        .map(|website| format!("Can send and receive data from {website}"));
    let to_show_images_from = name_websites(permissions.websites_to_show_images_from.list())
        .into_iter()
        .map(|website| format!("Can show images from {website}"));
    granted
        .chain(to_fetch_from)
        .chain(to_show_images_from)
        .collect()
}

/// Each once, by name.
fn name_websites(websites: &[WebsiteThatModMayUse]) -> BTreeSet<String> {
    let names = websites.iter().map(|website| match website.port {
        Some(port) => format!("{}:{port}", website.host),
        None => website.host.clone(),
    });
    names.collect()
}

fn say_where_site_mod_runs(runs_on: &WhereSiteModRuns) -> Vec<String> {
    let mut lines = Vec::new();
    if runs_on.is_every_website {
        lines.push("Can read and change every website".into());
    } else if !runs_on.websites.is_empty() {
        let websites: Vec<_> = runs_on.websites.iter().map(String::as_str).collect();
        lines.push(format!("Can read and change {}", websites.join(", ")));
    }
    if runs_on.can_block_on_every_website {
        lines.push("Can block what every website loads".into());
    }
    lines
}

impl Render for ModListWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.read(cx);
        let colors = theme.colors();
        window.set_rem_size(px(size_of_one_rem(theme.font())));
        let groups = GROUPS.iter().filter_map(|group| {
            let mods = self.list_mods_of_kind(group.kind, cx);
            (!mods.is_empty()).then(|| self.render_group(group, &mods, colors))
        });
        let title_bar = render_strip_that_moves_window()
            .flex()
            .items_center()
            .justify_center()
            .border_b_1()
            .border_color(colors.border)
            .font_weight(FontWeight::SEMIBOLD)
            .child(TITLE);
        let list = div()
            .id("list of mods")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .px(px(20.))
            .pt(px(20.))
            .pb(px(24.))
            .gap(px(32.))
            .children(groups);
        let all = div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(colors.background)
            .text_sm()
            .text_color(colors.foreground)
            .font_family(SharedString::from(theme.font().family.clone()))
            .child(title_bar)
            .child(list);
        keep_shortcuts_out_of_window(all)
    }
}

/// What the open window says: the title of each mod, and what it can do.
#[cfg(test)]
pub fn read_open_mod_list(cx: &mut App) -> Option<Vec<(String, Vec<String>)>> {
    let mut windows = cx.windows().into_iter();
    let list = windows.find_map(|window| window.downcast::<ModListWindow>())?;
    let read = |list: &mut ModListWindow, _: &mut Window, cx: &mut Context<ModListWindow>| {
        let mods = GROUPS
            .iter()
            .flat_map(|group| list.list_mods_of_kind(group.kind, cx))
            .collect::<Vec<_>>()
            .into_iter();
        let say = |installed: InstalledMod| {
            let lines = say_what_mod_can_do(&installed, list.where_secrets_are_kept);
            (installed.title, lines)
        };
        mods.map(say).collect()
    };
    list.update(cx, read).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(what_it_may_do: WhatModMayDo) -> Vec<String> {
        say_with_secrets_in(WhereSecretsAreKept::InTheKeychain, what_it_may_do)
    }

    fn say_with_secrets_in(
        where_secrets_are_kept: WhereSecretsAreKept,
        what_it_may_do: WhatModMayDo,
    ) -> Vec<String> {
        let installed = InstalledMod {
            id: "a".into(),
            title: "A".into(),
            description: String::new(),
            kind: None,
            is_enabled: true,
            what_it_may_do: Some(what_it_may_do),
        };
        say_what_mod_can_do(&installed, where_secrets_are_kept)
    }

    #[test]
    fn a_mod_with_secrets_says_where_they_are_kept() {
        let permissions = PermissionsOfMod {
            granted: [PermissionOfMod::KeepSecrets].into(),
            ..PermissionsOfMod::default()
        };
        let keeps_secrets = WhatModMayDo::WithPermissions(permissions);
        assert_eq!(
            say(keeps_secrets.clone()),
            ["Can keep secrets in your Keychain"]
        );
        let said = say_with_secrets_in(
            WhereSecretsAreKept::InAFileThatIsNotEncrypted,
            keeps_secrets,
        );
        assert_eq!(
            said,
            [
                "Can keep secrets, in a file that isn't encrypted, because this build of Describe isn't a release"
            ]
        );
    }

    #[test]
    fn what_a_mod_with_code_can_do_is_said_in_plain_words() {
        assert!(say(WhatModMayDo::WithPermissions(PermissionsOfMod::default())).is_empty());
        let website = |host: &str, port, path: &str| WebsiteThatModMayUse {
            host: host.into(),
            port,
            path: path.into(),
        };
        let permissions = PermissionsOfMod {
            granted: [
                PermissionOfMod::OpenAnyPage,
                PermissionOfMod::ReadTextOfPages,
            ]
            .into(),
            websites_to_fetch_from: vec![
                website("localhost", Some(8443), "/"),
                website("api.github.com", None, "/repos/"),
                website("api.github.com", None, "/users/"),
            ],
            websites_to_show_images_from: vec![website("i.scdn.co", None, "/")].into(),
        };
        assert_eq!(
            say(WhatModMayDo::WithPermissions(permissions)),
            [
                "Can read the text of open pages",
                "Can open any web page",
                "Can send and receive data from api.github.com",
                "Can send and receive data from localhost:8443",
                "Can show images from i.scdn.co",
            ]
        );
    }

    #[test]
    fn where_a_site_mod_runs_and_its_programs_are_said() {
        let on = |runs_on, programs: &[&str]| WhatModMayDo::OnWebsites {
            runs_on,
            programs: programs.iter().map(|program| program.to_string()).collect(),
        };
        let some = WhereSiteModRuns {
            websites: ["b.example".into(), "a.example".into()].into(),
            ..Default::default()
        };
        assert_eq!(
            say(on(Some(some.clone()), &["zed"])),
            [
                "Can read and change a.example, b.example",
                "Can run zed on this Mac, after asking you",
            ]
        );
        let every = WhereSiteModRuns {
            is_every_website: true,
            can_block_on_every_website: true,
            ..some
        };
        assert_eq!(
            say(on(Some(every), &[])),
            [
                "Can read and change every website",
                "Can block what every website loads",
            ]
        );
        assert!(say(on(Some(WhereSiteModRuns::default()), &[])).is_empty());
        assert_eq!(say(on(None, &[])).len(), 1);
    }
}
