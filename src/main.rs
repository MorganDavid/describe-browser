mod browser;
mod connect_boxes;
mod core_api_for_mods;
#[cfg(test)]
mod fake_web_engine;
mod layout;
mod live_reload;
mod mod_finder;
mod mod_runtime;
mod problem_list;
mod reactivity;
mod tabs;
#[cfg(test)]
mod temporary_folder;
mod web;

use connect_boxes::connect_boxes;
use gpui::{
    App, KeyBinding, Menu, MenuItem, OsAction, QuitMode, TitlebarOptions, WindowOptions, actions,
};
use gpui_base::input::{Copy, Cut, Paste, SelectAll};
use mod_finder::ModFinder;
use web::WebKit;

actions!(change_browse, [Quit]);

fn main() {
    let mod_finder = match ModFinder::from_command_line() {
        Ok(mod_finder) => mod_finder,
        Err(error) => {
            eprintln!("{error:#}");
            std::process::exit(2);
        }
    };
    mod_runtime::print_messages_from_mods();
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            gpui_shell::init(cx);
            layout::init(cx);
            set_up_menus(cx);

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("change-browse".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let window = cx.open_window(options, move |window, cx| {
                let (sender, events) = futures::channel::mpsc::unbounded();
                let engine = Box::new(WebKit::new(sender));
                let report_problem = |problem: &str| eprintln!("{problem}");
                connect_boxes(engine, events, mod_finder, report_problem, window, cx)
            });
            cx.spawn(async move |cx| {
                if let Err(error) = window.await {
                    eprintln!("could not open the window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
}

fn set_up_menus(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("cmd-a", SelectAll, None),
    ]);
    cx.set_menus([
        Menu::new("change-browse").items([MenuItem::action("Quit change-browse", Quit)]),
        // macOS sends these to whatever has focus, including the page.
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
    ]);
}
