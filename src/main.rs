mod browser;
mod browser_window;
mod mod_finder;
mod mod_runtime;
mod reactivity;
mod tabs;
#[cfg(test)]
mod temporary_folder;
mod web;

use browser_window::BrowserWindow;
use gpui::{
    App, KeyBinding, Menu, MenuItem, OsAction, QuitMode, TitlebarOptions, WindowOptions, actions,
    prelude::*,
};
use gpui_base::input::{Copy, Cut, Paste, SelectAll};
use web::WebKit;

actions!(change_browse, [Quit]);

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            gpui_shell::init(cx);
            browser_window::init(cx);
            set_up_menus(cx);

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("change-browse".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let window = cx.open_window(options, |window, cx| {
                let (sender, events) = futures::channel::mpsc::unbounded();
                let engine = Box::new(WebKit::new(sender));
                cx.new(|cx| BrowserWindow::new(engine, events, window, cx))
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
