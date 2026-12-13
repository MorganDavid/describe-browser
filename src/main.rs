mod browser;
mod commands_for_agents;
mod connect_boxes;
mod core_api_for_mods;
mod data_mods;
#[cfg(test)]
mod fake_web_engine;
mod layout;
mod live_reload;
mod mod_finder;
mod mod_runtime;
mod problem_list;
mod reactivity;
mod storage;
mod tabs;
#[cfg(test)]
mod temporary_folder;
mod web;
mod window_picture;

use anyhow::Result;
use commands_for_agents::{
    COULD_NOT_TELL, Command, listen_for_questions, run_command, understand_arguments,
};
use connect_boxes::{OutsideWorld, connect_boxes};
use gpui::{
    App, KeyBinding, Menu, MenuItem, OsAction, QuitMode, TitlebarOptions, WindowOptions, actions,
};
use gpui_base::input::{Copy, Cut, Paste, SelectAll};
use mod_finder::ModFinder;
use std::{process::ExitCode, time::Duration};
use storage::{IsInUse, Storage};
use web::WebKit;

actions!(change_browse, [Quit]);

const LONGEST_WAIT_BEFORE_QUITTING: Duration = Duration::from_secs(5);

fn main() -> ExitCode {
    let (command, mod_finder) = match understand_command_line() {
        Ok(understood) => understood,
        Err(error) => {
            eprintln!("{error:#}");
            return ExitCode::from(COULD_NOT_TELL);
        }
    };
    if let Some(command) = command {
        return ExitCode::from(run_command(
            command,
            mod_finder.setup_folder(),
            &mod_finder.typescript_folder(),
        ));
    }
    let data_folder = match mod_finder.data_folder() {
        Ok(folder) => folder,
        Err(error) => {
            eprintln!("{error:#}");
            return ExitCode::from(COULD_NOT_TELL);
        }
    };
    let (storage, storage_news) = match Storage::open(&data_folder) {
        Ok(opened) => opened,
        Err(IsInUse) => {
            eprintln!(
                "a browser with this setup is already open: {}",
                mod_finder.setup_folder().display()
            );
            return ExitCode::from(COULD_NOT_TELL);
        }
    };
    let questions = listen_for_questions(mod_finder.setup_folder()).unwrap_or_else(|error| {
        eprintln!("commands such as `config-problems` can't reach this browser: {error:#}");
        // One that never has a question.
        futures::channel::mpsc::unbounded().1
    });
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            gpui_shell::init(cx);
            layout::init(cx);
            set_up_menus(cx);
            save_everything_before_quitting(storage.clone(), cx);

            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("change-browse".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let window = cx.open_window(options, move |window, cx| {
                let (sender, page_events) = futures::channel::mpsc::unbounded();
                let outside_world = OutsideWorld {
                    engine: Box::new(WebKit::new(sender)),
                    page_events,
                    questions,
                    mod_finder,
                    storage,
                    storage_news,
                };
                let report_problem = |problem: &str| eprintln!("{problem}");
                connect_boxes(outside_world, report_problem, window, cx)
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
    ExitCode::SUCCESS
}

/// GPUI gives us very little time afterwards, so this waits here.
fn save_everything_before_quitting(storage: Storage, cx: &mut App) {
    cx.on_app_quit(move |_| {
        if !storage.finish(LONGEST_WAIT_BEFORE_QUITTING) {
            eprintln!("the disk is too slow, so the last changes may not have been saved");
        }
        async {}
    })
    .detach();
}

fn understand_command_line() -> Result<(Option<Command>, ModFinder)> {
    let arguments = understand_arguments(std::env::args_os().skip(1))?;
    let mod_finder = ModFinder::for_setup_folder(arguments.setup_folder)?;
    Ok((arguments.command, mod_finder))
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
