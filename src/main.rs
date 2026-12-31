mod actions;
mod browser;
mod causes;
mod commands_for_agents;
mod commands_of_site_mods;
mod config_images;
mod connect_boxes;
mod core_api_for_mods;
mod data_mods;
mod deciding_which_tabs_to_unload;
mod default_browser;
mod downloads;
mod drawing_pictures_sharply;
#[cfg(test)]
mod fake_web_engine;
mod first_start_screen;
mod images_from_websites;
mod installed_mods;
mod layout;
mod live_reload;
mod logging;
mod memory_pressure;
mod menu_bar;
mod mod_finder;
mod mod_list_window;
mod mod_runtime;
mod page_questions;
mod page_tools_for_terminals;
mod permissions;
mod problem_list;
mod reactivity;
mod restart;
mod secrets_of_mods;
mod shortcuts;
mod site_icons;
mod site_mods;
mod site_patterns;
mod storage;
mod styled_components_for_mods;
mod tab_saver;
mod tabs;
#[cfg(test)]
mod temporary_folder;
mod terminals;
mod theme;
mod user_agent;
mod web;
mod window_picture;

use anyhow::Result;
use commands_for_agents::{
    COULD_NOT_TELL, Command, listen_for_questions, run_command, understand_arguments,
};
use connect_boxes::{OutsideWorld, fill_window};
use downloads::FoldersForDownloads;
use gpui::{App, QuitMode, WindowOptions};
use memory_pressure::MemoryPressure;
use mod_finder::ModFinder;
use secrets_of_mods::SecretsOfMods;
use site_icons::DownloadWithoutCookies;
use std::{process::ExitCode, rc::Rc};
use storage::{IsInUse, Storage};
use styled_components_for_mods::Icons;
use web::WebKit;

/// Only in a debug build: the browser panics as soon as it has started logging, to try the
/// crash report.
#[cfg(debug_assertions)]
const CRASH_ON_PURPOSE: &str = "--crash-on-purpose";

fn main() -> ExitCode {
    let mut arguments: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(debug_assertions)]
    let crashes_on_purpose = {
        let count = arguments.len();
        arguments.retain(|argument| argument != CRASH_ON_PURPOSE);
        arguments.len() < count
    };
    let (command, mod_finder) = match understand_command_line(arguments) {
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
    let log_folder = logging::find_log_folder();
    let started_logging = log_folder.as_deref().map(logging::start_logging);
    let notice_about_last_run = match started_logging {
        Some(Ok(started)) => started.notice_about_crash,
        Some(Err(error)) => {
            eprintln!("the browser can't write its log: {error}");
            None
        }
        None => None,
    };
    #[cfg(debug_assertions)]
    if crashes_on_purpose {
        panic!("crashed on purpose, with {CRASH_ON_PURPOSE}");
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
    let id_of_setup = match mod_finder.id_of_setup() {
        Ok(id) => id,
        Err(error) => {
            eprintln!("{error:#}");
            return ExitCode::from(COULD_NOT_TELL);
        }
    };
    let folder_of_terminal_start_scripts = data_folder.join("terminal-start-scripts");
    let folders_for_downloads = FoldersForDownloads {
        // `data_folder` has checked that there is one.
        home: std::env::home_dir().unwrap_or_default(),
        unfinished: data_folder.join("unfinished-downloads"),
        never: vec![
            mod_finder.setup_folder().into(),
            mod_finder.shipped_folder().into(),
            data_folder.clone(),
        ],
    };
    let questions = listen_for_questions(mod_finder.setup_folder()).unwrap_or_else(|error| {
        eprintln!("commands such as `config-problems` can't reach this browser: {error:#}");
        // Lines that never have a question.
        commands_for_agents::QuestionsFromAgents {
            about_the_browser: futures::channel::mpsc::unbounded().1,
            about_pages: futures::channel::mpsc::unbounded().1,
        }
    });
    let application = gpui_platform::application()
        .with_assets(Icons)
        .with_quit_mode(QuitMode::LastWindowClosed);
    // Before it runs, because macOS sends the link that opened the app while it starts.
    let (link_sender, links_from_other_apps) = futures::channel::mpsc::unbounded();
    application.on_open_urls(move |links| {
        for link in links {
            // Fails only once the window has closed, and then nobody would see it.
            link_sender.unbounded_send(link).ok();
        }
    });
    application.run(move |cx: &mut App| {
        styled_components_for_mods::init(cx);
        layout::init(cx);

        let options = WindowOptions {
            titlebar: Some(layout::describe_title_bar("Describe")),
            // Otherwise macOS moves the window when you drag something at the top, such as
            // to select text in the address bar.
            app_owns_titlebar_drag: true,
            ..Default::default()
        };
        let window = cx.open_window(options, move |window, cx| {
            let (sender, page_events) = futures::channel::mpsc::unbounded();
            let (site_mod_sender, site_mod_events) = futures::channel::mpsc::unbounded();
            let (icon_sender, icon_events) = futures::channel::mpsc::unbounded();
            let (question_sender, page_questions) = futures::channel::mpsc::unbounded();
            let (file_sender, file_events) = futures::channel::mpsc::unbounded();
            let (memory_level_sender, memory_levels) = futures::channel::mpsc::unbounded();
            // For as long as the browser runs.
            std::mem::forget(MemoryPressure::listen(memory_level_sender));
            let engine = WebKit::new(
                sender,
                icon_sender,
                question_sender,
                file_sender,
                site_mod_sender,
                id_of_setup,
            );
            let outside_world = OutsideWorld {
                site_mod_engine: Box::new(engine.site_mod_engine()),
                site_mod_events,
                engine: Box::new(engine),
                page_events,
                icon_events,
                page_questions,
                ask_for_text: Rc::new(page_questions::ask_for_text_with_appkit),
                file_events,
                folders_for_downloads,
                show_file: Box::new(|file, cx| cx.reveal_path(file)),
                picture_downloader: Rc::new(DownloadWithoutCookies),
                questions: questions.about_the_browser,
                questions_about_pages: questions.about_pages,
                ask_about_connection: Rc::new(page_questions::ask_about_connection_with_appkit),
                ask_about_full_page_access: Rc::new(
                    page_questions::ask_about_full_page_access_with_appkit,
                ),
                ask_about_command: Rc::new(page_questions::ask_about_command_with_appkit),
                is_window_in_front: Rc::new(page_questions::is_window_in_front_with_appkit),
                programs_on_this_mac: Rc::new(commands_of_site_mods::ProgramsStartedWithoutAShell::new(
                    terminals::find_login_shell_of_the_user().into(),
                    std::env::home_dir().unwrap_or_default(),
                    commands_of_site_mods::LIMITS_OF_COMMANDS,
                )),
                mod_finder,
                storage,
                storage_news,
                secrets_of_mods: SecretsOfMods::open(&data_folder),
                open_again_after_quitting: Rc::new(restart::open_again_after_quitting),
                memory_levels,
                notice_about_last_run,
                links_from_other_apps,
                make_default_browser: Rc::new(
                    default_browser::ask_macos_to_make_this_app_the_default_browser,
                ),
                terminal_engine: Box::new(terminals::GhosttyEngine),
                folder_of_terminal_start_scripts,
                home_folder: std::env::home_dir().unwrap_or_default(),
                data_folder,
            };
            let report_problem = |problem: &str| eprintln!("{problem}");
            fill_window(outside_world, report_problem, window, cx)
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

fn understand_command_line(
    arguments: Vec<std::ffi::OsString>,
) -> Result<(Option<Command>, ModFinder)> {
    let arguments = understand_arguments(arguments)?;
    let mut mod_finder = ModFinder::for_setup_folder(arguments.setup_folder)?;
    if arguments.in_safe_mode {
        mod_finder = mod_finder.ignoring_your_files();
    }
    Ok((arguments.command, mod_finder))
}
