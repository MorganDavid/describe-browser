//! Makes the black boxes and connects them. The boxes don't look for each
//! other, so this is the place to see who talks to whom. The whole map is in
//! docs/architecture.html.

use crate::{
    actions::{ActionToRun, Actions, MakeDefaultBrowser, WhyItDidNotRun},
    browser::{Browser, BrowserEvent, NewTab, PageEvent, WebEngine},
    causes::Cause,
    commands_for_agents::{
        ALL_IS_WELL, Answer, COULD_NOT_TELL, Question, Request, SOMETHING_IS_WRONG,
    },
    commands_of_site_mods::{CommandsOfSiteMods, ProgramsOnThisMac, WhatCommandsOfSiteModsNeed},
    config_images::ConfigImages,
    core_api_for_mods::{
        WhatModsActOn, core_api_for_mods, let_data_mods_decide, list_highlight_colors,
        tell_data_mods, tell_data_mods_about_download, tell_data_mods_that_the_browser_started,
    },
    data_mods::{DataModNews, DataMods},
    deciding_which_tabs_to_unload::HowShortMemoryIs,
    downloads::{DownloadEvent, Downloads, FileEvent, FoldersForDownloads, ShowFile},
    first_start_screen::FirstStartScreen,
    images_from_websites::ImagesFromWebsites,
    installed_mods::InstalledMods,
    layout::{KeysLetGo, WindowLayout},
    live_reload::{FrozenMod, LiveReload},
    menu_bar::{
        MenuBar, OpenAgainAfterQuitting, OpenPageToCheckForUpdates, ShowModifyYourBrowserPage,
        WhatFixedItemsCall, show_only_quit,
    },
    mod_finder::ModFinder,
    mod_list_window::make_mod_list_window,
    mod_runtime::{ModEvent, ModNews, ModRuntime},
    page_questions::{
        AskAboutCommand, AskAboutConnection, AskAboutFullPageAccess, AskForText, IsWindowInFront, LineOfSheets, PageQuestion,
        ask_questions_of_pages,
    },
    page_tools_for_terminals::{
        ListErrorsOfSiteMods, ListSkillsOfSiteMods, PageToolRequest, PageToolsForTerminals, WantedConnection,
        WhatPageToolsNeed,
    },
    permissions::Permissions,
    problem_list::{About, LoadResult, ProblemList},
    reactivity::{Key, when_something_changes},
    secrets_of_mods::SecretsOfMods,
    shortcuts::{Shortcuts, reserve_shortcuts},
    site_icons::{PictureDownloader, PageIconEvent, SiteIcons},
    site_mods::{SiteModEngine, SiteModEvent, SiteMods},
    storage::Storage,
    styled_components_for_mods::make_components_for_mods,
    tab_saver::TabSaver,
    terminals::{SetupOfTerminals, TerminalEngine, Terminals},
    theme::Theme,
    window_picture::take_picture_of_window,
};
use anyhow::Result;
use futures::{
    StreamExt,
    channel::mpsc::{UnboundedReceiver, unbounded},
    stream::select,
};
use gpui::{
    AnyView, AnyWindowHandle, App, AsyncApp, Context, Entity, Render, Task, Window, prelude::*,
};
use std::{
    cell::{Cell, OnceCell},
    path::PathBuf,
    rc::{Rc, Weak},
    time::Duration,
};

/// The built-in mod that explains how to modify the browser.
const HOW_TO_MODIFY_BROWSER: &str = "mod://how-to-modify-browser";
/// Where a newer version of the browser can be downloaded. Describe → Check for Updates…
/// opens it.
pub(crate) const PAGE_TO_CHECK_FOR_UPDATES: &str = "https://describebrowser.com";
const LONGEST_WAIT_BEFORE_QUITTING: Duration = Duration::from_secs(5);

/// What a browser needs from outside. Tests have their own.
pub struct OutsideWorld {
    pub engine: Box<dyn WebEngine>,
    pub page_events: UnboundedReceiver<PageEvent>,
    /// From the same web engine.
    pub icon_events: UnboundedReceiver<PageIconEvent>,
    pub picture_downloader: Rc<dyn PictureDownloader>,
    /// From the same web engine, for you.
    pub page_questions: UnboundedReceiver<PageQuestion>,
    /// For those of them with a text field.
    pub ask_for_text: AskForText,
    /// From the same web engine.
    pub file_events: UnboundedReceiver<FileEvent>,
    pub folders_for_downloads: FoldersForDownloads,
    pub show_file: ShowFile,
    /// The same web engine, for mods that run in pages.
    pub site_mod_engine: Box<dyn SiteModEngine>,
    pub site_mod_events: UnboundedReceiver<SiteModEvent>,
    /// From agents, one at a time.
    pub questions: UnboundedReceiver<Question>,
    /// From agents in terminals, about pages. Each is answered by itself.
    pub questions_about_pages: UnboundedReceiver<Question>,
    /// Whether a terminal may use page tools on a site.
    pub ask_about_connection: AskAboutConnection,
    /// Whether an agent in a terminal may do anything in one tab for 15 minutes.
    pub ask_about_full_page_access: AskAboutFullPageAccess,
    /// Whether a site mod may run a program it declared.
    pub ask_about_command: AskAboutCommand,
    /// Whether the window is in front, also while one of those dialogs is on it.
    pub is_window_in_front: IsWindowInFront,
    /// Finds and starts the programs of site mods.
    pub programs_on_this_mac: Rc<dyn ProgramsOnThisMac>,
    pub mod_finder: ModFinder,
    pub storage: Storage,
    pub storage_news: UnboundedReceiver<String>,
    /// Such as tokens, which other programs must not read.
    pub secrets_of_mods: SecretsOfMods,
    /// For the menus.
    pub open_again_after_quitting: OpenAgainAfterQuitting,
    /// How short memory is, from macOS, each time it changes.
    pub memory_levels: UnboundedReceiver<HowShortMemoryIs>,
    /// Such as that the browser crashed last time. For the window, while this run lasts.
    pub notice_about_last_run: Option<String>,
    /// Each link that another app asks the browser to open, such as when you click one in
    /// Mail while it is the default browser. Also those from before the browser had started.
    pub links_from_other_apps: UnboundedReceiver<String>,
    /// For the action `browser.makeDefaultBrowser`.
    pub make_default_browser: MakeDefaultBrowser,
    /// Draws terminals and runs their shells.
    pub terminal_engine: Box<dyn TerminalEngine>,
    /// Where each shell's start script is, until the shell has started. Only you can open it.
    pub folder_of_terminal_start_scripts: PathBuf,
    /// Where shells start if the scratchpad can't be made.
    pub home_folder: PathBuf,
    /// The browser's own, where `permissions.json` and the scratchpad of terminals are.
    pub data_folder: PathBuf,
}

const IN_SAFE_MODE: &str = "Safe Mode: the browser runs a template from the app. Your own files are unchanged. \
     To use them again, choose Mods → Restart With Your Config.";

const NOBODY_HAS_CHOSEN_YET: &str = "The browser is asking how to start, so there is no config yet. Ask the user to choose one \
     of the cards in its window.";

/// What is in the window: a browser, or the first start screen until a template is chosen.
pub struct WindowContents(AnyView);

impl Render for WindowContents {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

/// Fills `window` with a browser. A new user chooses a template first, and then gets the
/// browser in the same window.
pub fn fill_window(
    mut outside_world: OutsideWorld,
    print_problem: impl Fn(&str) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<WindowContents> {
    if !outside_world.mod_finder.has_no_config_yet() {
        let browser = connect_boxes(outside_world, print_problem, FirstTab::Saved, window, cx);
        return cx.new(|_| WindowContents(browser.into()));
    }
    show_only_quit(cx);
    let mod_finder = outside_world.mod_finder.clone();
    let has_chosen = Rc::new(Cell::new(false));
    outside_world.questions =
        answer_until_there_is_a_browser(outside_world.questions, has_chosen.clone(), cx);
    outside_world.questions_about_pages = answer_until_there_is_a_browser(
        outside_world.questions_about_pages,
        has_chosen.clone(),
        cx,
    );
    let waiting = Cell::new(Some((outside_world, print_problem)));
    cx.new(|cx: &mut Context<WindowContents>| {
        let contents = cx.entity().downgrade();
        let templates = mod_finder.list_templates_for_new_users();
        let use_template = move |template: &str, window: &mut Window, cx: &mut App| {
            if has_chosen.get() {
                return Ok(()); // A second click.
            }
            mod_finder.create_config_from_template(template)?;
            has_chosen.set(true);
            let Some((outside_world, print_problem)) = waiting.take() else {
                return Ok(());
            };
            let contents = contents.clone();
            // Later, because the screen is still using the window.
            window.defer(cx, move |window, cx| {
                let first_tab = FirstTab::HowToModifyBrowser;
                let browser = connect_boxes(outside_world, print_problem, first_tab, window, cx);
                let show = |contents: &mut WindowContents, cx: &mut Context<WindowContents>| {
                    contents.0 = browser.into();
                    cx.notify();
                };
                contents.update(cx, show).ok();
            });
            Ok(())
        };
        let theme = cx.new(|cx| Theme::new(window, cx));
        let screen = cx.new(|_| FirstStartScreen::new(templates, Box::new(use_template), theme));
        WindowContents(screen.into())
    })
}

/// Until then, says why there is nothing to check, so that no agent waits. Returns the
/// questions from after that.
fn answer_until_there_is_a_browser(
    mut questions: UnboundedReceiver<Question>,
    is_there: Rc<Cell<bool>>,
    cx: &mut App,
) -> UnboundedReceiver<Question> {
    let (pass_on, for_the_browser) = unbounded();
    cx.spawn(async move |_| {
        while let Some(question) = questions.next().await {
            if !is_there.get() {
                question.answer(Answer {
                    text: NOBODY_HAS_CHOSEN_YET.into(),
                    exit_code: COULD_NOT_TELL,
                    picture: Vec::new(),
                });
            } else if pass_on.unbounded_send(question).is_err() {
                return;
            }
        }
    })
    .detach();
    for_the_browser
}

/// What the browser shows when it starts.
enum FirstTab {
    /// The tabs from last time, if any.
    Saved,
    /// The page about modifying the browser, for a new user who has just chosen a template.
    HowToModifyBrowser,
}

/// Fills `window` with a browser. `print_problem` hears about mods that don't
/// work, mistakes in `layout.json`, and what mods say.
fn connect_boxes(
    outside_world: OutsideWorld,
    print_problem: impl Fn(&str) + 'static,
    first_tab: FirstTab,
    window: &mut Window,
    cx: &mut App,
) -> Entity<WindowLayout> {
    let OutsideWorld {
        engine,
        page_events,
        icon_events,
        picture_downloader,
        page_questions,
        ask_for_text,
        file_events,
        folders_for_downloads,
        show_file,
        site_mod_engine,
        site_mod_events,
        questions,
        questions_about_pages,
        ask_about_connection,
        ask_about_full_page_access,
        ask_about_command,
        is_window_in_front,
        programs_on_this_mac,
        mod_finder,
        storage,
        storage_news,
        secrets_of_mods,
        open_again_after_quitting,
        memory_levels,
        notice_about_last_run,
        links_from_other_apps,
        make_default_browser,
        terminal_engine,
        folder_of_terminal_start_scripts,
        home_folder,
        data_folder,
    } = outside_world;
    let print_problem = Rc::new(print_problem);
    let print = print_problem.clone();
    let problems = cx.new(|_| {
        ProblemList::new(mod_finder.setup_folder().to_path_buf(), move |line| {
            print(line)
        })
    });
    list_storage_news(storage_news, &problems, cx);
    let in_safe_mode = mod_finder.ignores_your_files().then_some(IN_SAFE_MODE);
    let notices: Vec<_> = notice_about_last_run
        .as_deref()
        .into_iter()
        .chain(in_safe_mode)
        .collect();
    if !notices.is_empty() {
        problems.update(cx, |problems, cx| {
            problems.set_notice(notices.join(" "), cx)
        });
    }
    // In one line, so that there is only one dialog at a time.
    let (questions_of_downloads, asked) = unbounded();
    ask_questions_of_pages(select(page_questions, asked), ask_for_text, window, cx);
    let downloads = Downloads::start(
        file_events,
        questions_of_downloads,
        folders_for_downloads,
        show_file,
        cx,
    );
    let browser = cx.new(|cx| Browser::new(engine, page_events, reserve_shortcuts, window, cx));
    tell_browser_how_short_memory_is(memory_levels, &browser, cx);

    let listed = problems.clone();
    let tell_if_not_saved = move |problem: Option<String>, cx: &mut App| {
        listed.update(cx, |problems, cx| {
            let problems_now = problem.into_iter().collect();
            problems.set_current_problems(About::Storage, problems_now, cx);
        });
    };
    // Before data mods, which may open a page if there are no tabs.
    let tab_saver = TabSaver::start(
        browser.clone(),
        storage.clone(),
        tell_if_not_saved,
        window,
        cx,
    );
    if let FirstTab::HowToModifyBrowser = first_tab {
        let show = |browser: &mut Browser, cx: &mut Context<Browser>| {
            browser.show_or_open(HOW_TO_MODIFY_BROWSER, Cause::browser(), window, cx)
        };
        // Fails only if the page can't be put in the window, and then the user still has a browser.
        if let Err(error) = browser.update(cx, show) {
            print_problem(&format!(
                "Could not show how to modify the browser: {error}"
            ));
        }
    }
    let site_icons = SiteIcons::start(picture_downloader.clone(), icon_events, storage.clone(), cx);
    save_everything_before_quitting(
        tab_saver,
        site_icons,
        downloads.clone(),
        storage.clone(),
        cx,
    );

    let listed = problems.clone();
    // Live reload needs the boxes that tell it about freezes, so it is made last.
    let live_reload: Rc<OnceCell<Weak<LiveReload>>> = Rc::default();
    let told = live_reload.clone();
    let tell_freeze = Rc::new(move |frozen_mod: FrozenMod, cx: &mut App| {
        if let Some(live_reload) = told.get().and_then(Weak::upgrade) {
            live_reload.note_freeze(frozen_mod, cx);
        }
    });
    let tell = tell_freeze.clone();
    let data_mods = cx.new(|_| {
        DataMods::new(move |data_mod, news, cx| {
            let about = About::DataMod(data_mod.into());
            match news {
                DataModNews::FailingQueries(failing) => listed.update(cx, |problems, cx| {
                    problems.set_current_problems(about, failing, cx);
                }),
                DataModNews::EventProblem(problem) => listed.update(cx, |problems, cx| {
                    problems.add_problem(about, problem, cx);
                }),
                DataModNews::NeverAnswered { version, problem } => {
                    let frozen_mod = FrozenMod {
                        about,
                        version: version.to_string(),
                        problem,
                        while_loading: false,
                    };
                    tell(frozen_mod, cx);
                }
            }
        })
    });

    let site_mods = cx.new(|cx| {
        SiteMods::new(
            site_mod_engine,
            site_mod_events,
            storage.clone(),
            problems.clone(),
            move |line| print_problem(line),
            cx,
        )
    });
    let_data_mods_decide(&browser, &downloads, &data_mods, cx);
    let theme = cx.new(|cx| Theme::new(window, cx));
    let config_images = ConfigImages::start(cx);
    ImagesFromWebsites::start(picture_downloader, cx);
    let installed_mods = cx.new(|_| InstalledMods::default());
    let window_layout = cx.new(|cx| {
        let (browser, problems) = (browser.clone(), problems.clone());
        let (theme, installed_mods) = (theme.clone(), installed_mods.clone());
        WindowLayout::new(browser, problems, theme, installed_mods, window, cx)
    });
    let permissions = Permissions::open(&data_folder, cx);
    let scratchpad_folder = mod_finder.write_scratchpad_folder(&data_folder);
    let folder_where_shells_start = scratchpad_folder.unwrap_or_else(|error| {
        tracing::warn!("terminals start in your home folder: {error:#}");
        home_folder
    });
    let setup_of_terminals = SetupOfTerminals {
        folder_of_start_scripts: folder_of_terminal_start_scripts,
        folder_where_shells_start,
        setup_folder: mod_finder.setup_folder().to_path_buf(),
        config: mod_finder.choose_config_from_settings().name.clone(),
    };
    let terminals = Terminals::new(
        terminal_engine,
        setup_of_terminals,
        theme.clone(),
        permissions.clone(),
        problems.clone(),
        cx,
    );
    // One sheet at a time, for all of them.
    let line_of_sheets = LineOfSheets::default();
    let skills_of = site_mods.downgrade();
    let list_skills_of_site_mods: ListSkillsOfSiteMods = Rc::new(move |cx: &App| {
        let skills = skills_of.upgrade().map(|site_mods| site_mods.read(cx).list_skills_for_agents());
        skills.unwrap_or_default()
    });
    let errors_of = site_mods.downgrade();
    let list_errors_of_site_mods: ListErrorsOfSiteMods = Rc::new(move |address: &str, cx: &App| {
        let site_mods = errors_of.upgrade();
        let errors = site_mods.map(|it| it.read(cx).list_errors_of_site_mods_on_page_at(address));
        errors.unwrap_or_default()
    });
    let page_tools = PageToolsForTerminals::new(
        WhatPageToolsNeed {
            list_skills_of_site_mods,
            list_errors_of_site_mods,
            permissions: permissions.clone(),
            terminals: terminals.clone(),
            browser: browser.clone(),
            config: mod_finder.choose_config_from_settings().name.clone(),
            ask_about_connection,
            ask_about_full_page_access,
            line_of_sheets: line_of_sheets.clone(),
            window: window.window_handle(),
        },
        cx,
    );
    answer_questions_about_pages(questions_about_pages, page_tools, cx);
    let commands_of_site_mods = CommandsOfSiteMods::new(
        WhatCommandsOfSiteModsNeed {
            permissions: permissions.clone(),
            browser: browser.clone(),
            config: mod_finder.choose_config_from_settings().name.clone(),
            setup_folder: mod_finder.setup_folder().to_path_buf(),
            ask_about_command,
            line_of_sheets,
            window: window.window_handle(),
            is_window_in_front,
            programs: programs_on_this_mac,
        },
        cx,
    );
    site_mods.update(cx, |site_mods, _| {
        site_mods.when_a_site_mod_sends_a_message(move |message, cx| {
            CommandsOfSiteMods::answer(&commands_of_site_mods, message, cx)
        })
    });
    let (started, shown) = (terminals.downgrade(), terminals.downgrade());
    window_layout.update(cx, |layout, _| {
        layout.get_views_of_terminals_from(
            move |ids, window, cx| {
                let start = |terminals: &mut Terminals, cx: &mut Context<Terminals>| {
                    terminals.use_terminals_with_ids(ids, window, cx)
                };
                started.update(cx, start).unwrap_or_default()
            },
            move |ids, cx| {
                shown
                    .update(cx, |terminals, cx| {
                        terminals.note_terminals_on_screen(ids, cx)
                    })
                    .ok();
            },
        );
    });
    // The actions box needs the mods, so it comes later than what they can call.
    let actions_for_mods: Rc<OnceCell<Weak<Actions>>> = Rc::default();
    let run_action = {
        let actions = actions_for_mods.clone();
        Rc::new(move |runs: ActionToRun, cause: Cause, cx: &mut App| {
            match actions.get().and_then(Weak::upgrade) {
                Some(actions) => actions.run_action(runs, cause, cx),
                None => Task::ready(Err(WhyItDidNotRun::Failed(
                    "no action can run, because the browser is closing".into(),
                ))),
            }
        })
    };
    let where_secrets_are_kept = secrets_of_mods.where_they_are_kept();
    let core_api = core_api_for_mods(WhatModsActOn {
        browser: &browser,
        data_mods: &data_mods,
        downloads: &downloads,
        storage,
        secrets: secrets_of_mods,
        theme: &theme,
        window_layout: &window_layout,
        run_action,
        setup_folder: mod_finder.setup_folder(),
        window: window.window_handle(),
    });
    let listed = problems.clone();
    let (told, window_of_layout) = (window_layout.downgrade(), window.window_handle());
    let tell_layout_about_popover = move |cx: &mut App| {
        let told = told.clone();
        // The layout asks the runtime, which is still telling now.
        cx.defer(move |cx| {
            let tell = |_, window: &mut Window, cx: &mut App| {
                told.update(cx, |layout, cx| layout.popover_opened_or_closed(window, cx))
            };
            window_of_layout.update(cx, tell).ok();
        });
    };
    let tell = move |news: ModNews, cx: &mut App| {
        if let ModEvent::PopoverOpenedOrClosed = news.event {
            return tell_layout_about_popover(cx);
        }
        if let ModEvent::Froze {
            version,
            problem,
            while_loading,
        } = news.event
        {
            let frozen_mod = FrozenMod {
                about: who_it_is_about(news.panel_id, news.mod_id),
                version,
                problem,
                while_loading,
            };
            return tell_freeze(frozen_mod, cx);
        }
        listed.update(cx, |problems, cx| list_mod_problems(problems, news, cx));
    };
    let mod_runtime = ModRuntime::new(core_api, make_components_for_mods(), tell, cx)
        .expect("the JavaScript engine should always start");
    let asked = Rc::downgrade(&mod_runtime);
    let asked_for_buttons = asked.clone();
    window_layout.update(cx, |layout, _| {
        layout.ask_for_open_popovers_with(move |panel_id, cx| {
            let runtime = asked.upgrade();
            runtime.is_some_and(|runtime| runtime.has_open_popover(panel_id, cx))
        });
        layout.ask_for_system_traffic_light_buttons_with(move |panel_id, cx| {
            let runtime = asked_for_buttons.upgrade()?;
            runtime.find_system_traffic_light_buttons(panel_id, cx)
        });
    });
    let redrawn = mod_runtime.clone();
    let redraw_mods = move |key, cx: &mut App| match key {
        // Mods mustn't learn whether an image from a website is there, or when it came.
        Key::ImagesFromWebsites => redrawn.redraw_mods_that_read_without_running_them(&key, cx),
        key => redrawn.redraw_mods_that_read(&key, cx),
    };
    when_something_changes(redraw_mods, cx);
    let told = data_mods.downgrade();
    let tell_that_facts_changed = move |key, cx: &mut App| match key {
        // A new result never runs a query again, or that could go on forever.
        // And data mods can't read the theme, the list of mods, icons, images or downloads.
        Key::DataMod(_)
        | Key::DataModResult { .. }
        | Key::Theme
        | Key::InstalledMods
        | Key::SiteIcons
        | Key::ConfigImages
        | Key::ImagesFromWebsites
        | Key::Downloads
        | Key::Layout
        | Key::FullScreen => {}
        Key::Tabs | Key::Tab(_) | Key::ShownTab | Key::TabInFront => {
            told.update(cx, |data_mods, cx| data_mods.facts_have_changed(cx))
                .ok();
        }
    };
    when_something_changes(tell_that_facts_changed, cx);
    let (recolored, theme_of) = (browser.downgrade(), theme.downgrade());
    let tell_pages_the_theme = move |cx: &mut App| {
        let (browser, theme) = (recolored.clone(), theme_of.clone());
        // The theme may still be being changed now.
        cx.defer(move |cx| {
            if let (Some(browser), Some(theme)) = (browser.upgrade(), theme.upgrade()) {
                let theme = theme.read(cx);
                let browser = browser.read(cx);
                browser.recolor_highlights(&list_highlight_colors(theme));
                browser.set_dark_mode(theme.colors().is_dark());
            }
        });
    };
    // Pages start light, and the theme may start dark, with macOS.
    tell_pages_the_theme(cx);
    let let_pages_follow_theme = move |key, cx: &mut App| {
        if key == Key::Theme {
            tell_pages_the_theme(cx);
        }
    };
    when_something_changes(let_pages_follow_theme, cx);
    let (rounded, layout_of) = (browser.downgrade(), window_layout.downgrade());
    let let_pages_follow_layout = move |key, cx: &mut App| {
        if key == Key::Layout {
            let (browser, window_layout) = (rounded.clone(), layout_of.clone());
            // The layout may still be being changed now.
            cx.defer(move |cx| {
                if let (Some(browser), Some(window_layout)) =
                    (browser.upgrade(), window_layout.upgrade())
                {
                    let radius = window_layout.read(cx).corner_radius_of_pages();
                    browser
                        .read(cx)
                        .set_corner_radius_of_pages(f64::from(radius));
                }
            });
        }
    };
    when_something_changes(let_pages_follow_layout, cx);
    let (told, titles_of) = (browser.downgrade(), installed_mods.downgrade());
    let tell_titles_of_mods = move |key, cx: &mut App| {
        if key == Key::InstalledMods {
            let (browser, installed_mods) = (told.clone(), titles_of.clone());
            // The list is still being changed now.
            cx.defer(move |cx| {
                if let (Some(browser), Some(installed)) =
                    (browser.upgrade(), installed_mods.upgrade())
                {
                    let mods = installed.read(cx).list().iter();
                    let titles = mods.map(|it| (it.id.clone(), it.title.clone())).collect();
                    browser.update(cx, |browser, cx| browser.set_titles_of_mods(titles, cx));
                }
            });
        }
    };
    when_something_changes(tell_titles_of_mods, cx);
    let told = data_mods.downgrade();
    let pass_on_event = move |_: Entity<Browser>, event: &BrowserEvent, cx: &mut App| {
        if let Some(data_mods) = told.upgrade() {
            tell_data_mods(event, &data_mods, cx);
        }
    };
    cx.subscribe(&browser, pass_on_event).detach();
    let told = data_mods.downgrade();
    let pass_on_download = move |_: Entity<Downloads>, event: &DownloadEvent, cx: &mut App| {
        if let Some(data_mods) = told.upgrade() {
            tell_data_mods_about_download(event, &data_mods, cx);
        }
    };
    cx.subscribe(&downloads, pass_on_download).detach();

    let show_modify_your_browser_page = show_tab_from_menu(HOW_TO_MODIFY_BROWSER, &browser, window);
    let open_page_to_check_for_updates =
        open_new_tab_from_menu(PAGE_TO_CHECK_FOR_UPDATES, &browser, window);
    let browser_for_live_reload = browser.clone();
    let browser_for_links = browser.clone();
    let actions = Rc::new(Actions::new(
        browser,
        data_mods.clone(),
        mod_runtime.clone(),
        window_layout.clone(),
        terminals,
        mod_finder.clone(),
        window.window_handle(),
        make_default_browser,
    ));
    actions_for_mods.set(Rc::downgrade(&actions)).ok();
    let running_downloads = downloads.clone();
    let count_running_downloads =
        Box::new(move |cx: &App| running_downloads.read(cx).running().count());
    let show_mod_list = make_mod_list_window(
        &installed_mods,
        &theme,
        where_secrets_are_kept,
        window.window_handle(),
        cx,
    );
    let menu_bar = MenuBar::new(
        actions.clone(),
        problems.clone(),
        &mod_finder,
        WhatFixedItemsCall {
            count_running_downloads,
            open_again_after_quitting,
            show_modify_your_browser_page,
            open_page_to_check_for_updates,
            show_mod_list,
            permissions,
        },
        window.window_handle(),
        cx,
    );
    let shortcuts = Shortcuts::new(actions, problems.clone(), cx);
    let told = shortcuts.downgrade();
    window_layout.update(cx, |layout, _| {
        layout.when_side_button_of_mouse_is_pressed(move |button, cx| {
            told.update(cx, |shortcuts, cx| {
                shortcuts.press_side_button_of_mouse(button, cx)
            })
            .unwrap_or(false)
        });
    });
    let told = shortcuts.downgrade();
    window_layout.update(cx, |layout, _| {
        layout.when_keys_are_let_go(move |keys, cx| {
            let tell = |shortcuts: &mut Shortcuts, cx: &mut Context<Shortcuts>| match keys {
                KeysLetGo::ModifiersHeldNow(held) => shortcuts.modifiers_are_held_now(held, cx),
                KeysLetGo::KeyCameUp(key) => shortcuts.key_came_up(&key, cx),
                KeysLetGo::WindowLostTheKeyboard => shortcuts.window_lost_the_keyboard(cx),
            };
            told.update(cx, tell).ok();
        });
    });
    let told = data_mods.clone();
    let started = LiveReload::start(
        mod_finder,
        theme,
        config_images,
        mod_runtime,
        window_layout.clone(),
        data_mods,
        site_mods.clone(),
        browser_for_live_reload,
        installed_mods,
        shortcuts,
        menu_bar,
        problems.clone(),
        move |cx| tell_data_mods_that_the_browser_started(&told, cx),
        window,
        cx,
    );
    live_reload.set(Rc::downgrade(&started)).ok();
    // After the saved tabs, so that the link is the newest tab, and the one on screen.
    open_links_from_other_apps(links_from_other_apps, &browser_for_links, window, cx);
    let window = window.window_handle();
    let asked_layout = window_layout.downgrade();
    cx.spawn(async move |cx| {
        let layout = &asked_layout;
        answer_questions(
            questions, &started, &site_mods, &problems, layout, window, cx,
        )
        .await
    })
    .detach();
    window_layout
}

/// Until the window closes. Each by itself, because one may wait a minute for the user.
fn answer_questions_about_pages(
    mut questions: UnboundedReceiver<Question>,
    page_tools: Entity<PageToolsForTerminals>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        while let Some(question) = questions.next().await {
            let answered = match understand_request_about_pages(&question.request) {
                Ok(request) => {
                    cx.update(|cx| PageToolsForTerminals::answer(&page_tools, request, cx))
                }
                Err(why) => {
                    Task::ready(crate::page_tools_for_terminals::AnswerOfPageTools::failed(why))
                }
            };
            cx.spawn(async move |_| {
                let answer = answered.await;
                question.answer(Answer {
                    text: answer.text,
                    exit_code: match answer.is_error {
                        true => SOMETHING_IS_WRONG,
                        false => ALL_IS_WELL,
                    },
                    picture: answer.picture,
                });
            })
            .detach();
        }
    })
    .detach();
}

fn understand_request_about_pages(request: &Request) -> Result<PageToolRequest, &'static str> {
    Ok(match request.clone() {
        Request::ListTabs { secret } => PageToolRequest::ListTabs { secret },
        Request::RequestConnection {
            secret,
            tab,
            pattern,
        } => {
            let wanted = match (tab, pattern) {
                (Some(tab), None) => WantedConnection::Tab(tab),
                (None, Some(pattern)) => WantedConnection::Pattern(pattern),
                _ => return Err("Give either a tab or a pattern."),
            };
            PageToolRequest::RequestConnection { secret, wanted }
        }
        Request::CallPageTool {
            secret,
            tab,
            tool,
            arguments,
        } => PageToolRequest::CallPageTool {
            secret,
            tab,
            tool,
            arguments,
        },
        Request::ReadSkill {
            secret,
            name,
            with_the_tab_on_screen,
        } => PageToolRequest::ReadSkill {
            secret,
            name,
            with_the_tab_on_screen,
        },
        Request::ListSkills { secret } => PageToolRequest::ListSkills { secret },
        Request::RequestFullPageAccessForDebugging { secret, tab } => {
            PageToolRequest::RequestFullPageAccessForDebugging { secret, tab }
        }
        Request::RunScriptInPage {
            secret,
            tab,
            script,
        } => PageToolRequest::RunScriptInPage {
            secret,
            tab,
            script,
        },
        Request::TakeScreenshotOfPage { secret, tab } => {
            PageToolRequest::TakeScreenshotOfPage { secret, tab }
        }
        Request::ConfigProblems | Request::Picture => return Err("That isn't about pages."),
    })
}

/// Until the window closes.
async fn answer_questions(
    mut questions: UnboundedReceiver<Question>,
    live_reload: &LiveReload,
    site_mods: &Entity<SiteMods>,
    problems: &Entity<ProblemList>,
    window_layout: &gpui::WeakEntity<WindowLayout>,
    window: AnyWindowHandle,
    cx: &mut AsyncApp,
) -> Result<()> {
    while let Some(question) = questions.next().await {
        live_reload.bring_problems_up_to_date(cx)?;
        SiteMods::wait_until_all_started(site_mods, cx).await;
        let answer = match question.request {
            Request::ConfigProblems => {
                let report = problems.read_with(cx, |problems, _| problems.write_report());
                let exit_code = match report.has_errors {
                    true => SOMETHING_IS_WRONG,
                    false => ALL_IS_WELL,
                };
                Answer {
                    text: report.text,
                    exit_code,
                    picture: Vec::new(),
                }
            }
            Request::ListTabs { .. }
            | Request::RequestConnection { .. }
            | Request::CallPageTool { .. }
            | Request::ReadSkill { .. }
            | Request::ListSkills { .. }
            | Request::RequestFullPageAccessForDebugging { .. }
            | Request::RunScriptInPage { .. }
            | Request::TakeScreenshotOfPage { .. } => Answer {
                text: "That question is about pages, and goes another way.".into(),
                exit_code: COULD_NOT_TELL,
                picture: Vec::new(),
            },
            Request::Picture => {
                let picture = window.update(cx, |_, window, cx| {
                    let buttons = window_layout.read_with(cx, |layout, _| {
                        layout.find_system_traffic_light_buttons(window)
                    });
                    take_picture_of_window(window, &buttons.unwrap_or_default())
                })?;
                match picture {
                    Ok(picture) => Answer {
                        text: String::new(),
                        exit_code: ALL_IS_WELL,
                        picture,
                    },
                    Err(error) => Answer {
                        text: format!("could not take a picture: {error:#}"),
                        exit_code: COULD_NOT_TELL,
                        picture: Vec::new(),
                    },
                }
            }
        };
        question.answer(answer);
    }
    Ok(())
}

/// For a menu item that shows what is at `address`, in the tab that has it already, if any.
/// Until the browser has gone.
fn tell_browser_how_short_memory_is(
    mut levels: UnboundedReceiver<HowShortMemoryIs>,
    browser: &Entity<Browser>,
    cx: &mut App,
) {
    let browser = browser.downgrade();
    cx.spawn(async move |cx| {
        while let Some(level) = levels.next().await {
            let heard = browser.update(cx, |browser, cx| {
                browser.hear_how_short_memory_is(level, cx);
            });
            if heard.is_err() {
                break;
            }
        }
    })
    .detach();
}

fn show_tab_from_menu(
    address: &'static str,
    browser: &Entity<Browser>,
    window: &Window,
) -> ShowModifyYourBrowserPage {
    let (browser, window) = (browser.downgrade(), window.window_handle());
    Box::new(move |cx| {
        let browser = browser.clone();
        // The window may be busy while a menu item is chosen.
        cx.defer(move |cx| {
            let show = |_, window: &mut Window, cx: &mut App| {
                let show = |browser: &mut Browser, cx: &mut Context<Browser>| {
                    browser.show_or_open(address, Cause::browser(), window, cx)
                };
                browser.update(cx, show)
            };
            // Fails only if the window has closed, because a mod always opens.
            window.update(cx, show).ok();
        });
    })
}

/// Opens a new tab every time, even if one is at that address already.
fn open_new_tab_from_menu(
    address: &'static str,
    browser: &Entity<Browser>,
    window: &Window,
) -> OpenPageToCheckForUpdates {
    let (browser, window) = (browser.downgrade(), window.window_handle());
    Box::new(move |cx| {
        let browser = browser.clone();
        // The window may be busy while a menu item is chosen.
        cx.defer(move |cx| {
            let open = |_, window: &mut Window, cx: &mut App| {
                let open = |browser: &mut Browser, cx: &mut Context<Browser>| {
                    let new_tab = NewTab::with_url(address);
                    browser.open(new_tab, Cause::browser(), window, cx)
                };
                browser.update(cx, open)
            };
            // Otherwise the window has closed, and with it the browser.
            if let Ok(Ok(Err(error))) = window.update(cx, open) {
                eprintln!("could not open {address}: {error:#}");
            }
        });
    })
}

/// Each in a new tab, which is shown, until the window closes.
fn open_links_from_other_apps(
    mut links: UnboundedReceiver<String>,
    browser: &Entity<Browser>,
    window: &Window,
    cx: &mut App,
) {
    let (browser, window) = (browser.downgrade(), window.window_handle());
    cx.spawn(async move |cx| {
        while let Some(link) = links.next().await {
            let open = |_, window: &mut Window, cx: &mut App| {
                let open = |browser: &mut Browser, cx: &mut Context<Browser>| {
                    browser.open(NewTab::with_url(&link), Cause::browser(), window, cx)
                };
                browser.update(cx, open)
            };
            match window.update(cx, open) {
                Ok(Ok(Ok(_))) => {}
                Ok(Ok(Err(error))) => eprintln!("could not open {link}: {error:#}"),
                // The window has closed, and with it the browser.
                _ => return,
            }
        }
    })
    .detach();
}

fn save_everything_before_quitting(
    tab_saver: Rc<TabSaver>,
    site_icons: Entity<SiteIcons>,
    downloads: Entity<Downloads>,
    storage: Storage,
    cx: &mut App,
) {
    cx.on_app_quit(move |cx| {
        tab_saver.save_before_quitting(cx);
        site_icons.update(cx, |icons, cx| icons.save_before_quitting(cx));
        downloads.update(cx, |downloads, _| downloads.stop_all_before_quitting());
        // GPUI gives a future very little time, so this waits here.
        if !storage.finish(LONGEST_WAIT_BEFORE_QUITTING) {
            eprintln!("the disk is too slow, so the last changes may not have been saved");
        }
        async {}
    })
    .detach();
}

/// What happened to your data stays in the list until the browser closes, because
/// nothing can undo it.
fn list_storage_news(
    mut storage_news: UnboundedReceiver<String>,
    problems: &Entity<ProblemList>,
    cx: &mut App,
) {
    problems.update(cx, |problems, cx| {
        problems.set_load_result(About::Storage, LoadResult::default(), cx);
    });
    let problems = problems.downgrade();
    cx.spawn(async move |cx| {
        while let Some(news) = storage_news.next().await {
            let listed = problems.update(cx, |problems, cx| {
                problems.add_problem(About::Storage, news, cx);
            });
            if listed.is_err() {
                return;
            }
        }
    })
    .detach();
}

fn who_it_is_about(panel_id: Option<&str>, mod_id: &str) -> About {
    match panel_id {
        Some(panel) => About::Panel(panel.into()),
        None => About::DataMod(mod_id.into()),
    }
}

/// Puts what the mod runtime says in the list, which knows nothing about mods.
fn list_mod_problems(problems: &mut ProblemList, news: ModNews, cx: &mut Context<ProblemList>) {
    let about = who_it_is_about(news.panel_id, news.mod_id);
    match news.event {
        ModEvent::Loaded {
            problems: reasons,
            used_instead,
            warnings,
            is_new_version,
            running_from,
        } => {
            let result = LoadResult {
                name: news.mod_id.into(),
                problems: reasons,
                used_instead,
                warnings,
                is_new_version,
                running_from: running_from.map(|folder| folder.display().to_string()),
            };
            problems.set_load_result(about, result, cx);
        }
        ModEvent::Drawn {
            problems: reasons,
            warnings,
        } => {
            problems.set_current_warnings(&about, warnings);
            problems.set_current_problems(about, reasons, cx);
        }
        ModEvent::Failed { problem } => problems.add_problem(about, problem, cx),
        // Live reload decides what happens next, and lists it.
        ModEvent::Froze { .. } => {}
        // Only the layout wants to know.
        ModEvent::PopoverOpenedOrClosed => {}
        ModEvent::Said { level, text } => {
            problems.add_message(format!("{} {level}: {text}", news.mod_id));
        }
    }
}

/// The types that a real browser writes.
#[cfg(test)]
pub fn types_for_mods(cx: &mut gpui::TestAppContext) -> Vec<(String, String)> {
    let (setup, _) = tests::open(None, cx);
    let folder = setup.folder.path().join("setup/reference/api");
    let files = std::fs::read_dir(folder).unwrap().flatten().map(|file| {
        let name = file.file_name().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(file.path()).unwrap();
        (name, text)
    });
    files.collect()
}

#[cfg(test)]
mod tests_of_copying_text;
#[cfg(test)]
mod tests_of_core_actions;
#[cfg(test)]
mod tests_of_core_page;
#[cfg(test)]
mod tests_of_downloads;
#[cfg(test)]
mod tests_of_example_mods;
#[cfg(test)]
mod tests_of_floating_panels;
#[cfg(test)]
mod tests_of_full_page_access;
#[cfg(test)]
mod tests_of_hooks;
#[cfg(test)]
mod tests_of_horizontal_tabs_template;
#[cfg(test)]
mod tests_of_how_to_modify_browser;
#[cfg(test)]
mod tests_of_mods_in_tabs;
#[cfg(test)]
mod tests_of_page_tools;
#[cfg(test)]
mod tests_of_permissions_of_mods;
#[cfg(test)]
mod tests_of_commands_of_site_mods;
#[cfg(test)]
mod tests_of_redrawing;
#[cfg(test)]
mod tests_of_schemas;
#[cfg(test)]
mod tests_of_secrets_of_mods;
#[cfg(test)]
mod tests_of_shortcuts;
#[cfg(test)]
mod tests_of_site_mods;
#[cfg(test)]
mod tests_of_system_traffic_light_buttons;
#[cfg(test)]
mod tests_of_tab_pages;
#[cfg(test)]
mod tests_of_terminals;
#[cfg(test)]
mod tests_of_test_config;
#[cfg(test)]
mod tests_of_unloading_tabs;
#[cfg(test)]
mod tests_of_vertical_tabs_template;
#[cfg(test)]
mod tests_of_windows_98_template;

/// These follow a change all the way round, with only the web engine faked.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fake_web_engine::{FakeWeb, REFUSED_ADDRESS},
        layout,
        page_questions::TextDialog,
        styled_components_for_mods,
        tabs::{Certificate, CertificateProblem, TabId},
        temporary_folder::TemporaryFolder,
        terminals::test_utilities_for_terminals::FakeTerminals,
        theme::Appearance,
    };
    use futures::channel::mpsc::{UnboundedSender, unbounded};
    use gpui::{
        Bounds, Modifiers, MouseButton, NavigationDirection, Pixels, Point, TestAppContext,
        VisualTestContext, point, px,
    };
    use serde_json::json;
    use std::{
        cell::RefCell,
        collections::VecDeque,
        os::unix::fs::symlink,
        path::{Path, PathBuf},
        time::{Duration, UNIX_EPOCH},
    };

    pub(super) struct Setup {
        pub(super) web: FakeWeb,
        /// Has `setup`, the setup folder, in it.
        pub(super) folder: TemporaryFolder,
        questions: UnboundedSender<Question>,
        problems: Rc<RefCell<Vec<String>>>,
        /// What Finder was asked to show.
        pub(super) shown_files: Rc<RefCell<Vec<PathBuf>>>,
        /// For each time that the browser wanted to restart, whether in Safe Mode.
        pub(super) restarts: Rc<RefCell<Vec<bool>>>,
        /// Each dialog with a text field, and what you type in the next ones. With no answer
        /// waiting, you cancel.
        pub(super) text_dialogs: Rc<RefCell<Vec<TextDialog>>>,
        pub(super) typed_texts: Rc<RefCell<VecDeque<Option<String>>>>,
        storage: Storage,
        /// Stands in for the Keychain.
        pub(super) secrets_of_mods: SecretsOfMods,
        /// Stands in for macOS.
        pub(super) memory_levels: UnboundedSender<HowShortMemoryIs>,
        /// Stands in for another app, such as Mail, that opens a link in the default browser.
        pub(super) links_from_other_apps: UnboundedSender<String>,
        /// How many times the browser asked macOS to become the default browser.
        pub(super) asked_to_become_default_browser: Rc<Cell<usize>>,
        /// Stands in for Ghostty and shells.
        pub(super) terminals: FakeTerminals,
        /// What `describe-browser mcp` asks.
        pub(super) questions_about_pages: UnboundedSender<Question>,
        /// Each connection dialog that was shown, in order. A test answers them.
        pub(super) connection_dialogs: Rc<RefCell<Vec<FakeConnectionDialog>>>,
        /// Each dialog about full page access, in order. A test answers them.
        pub(super) full_page_access_dialogs: Rc<RefCell<Vec<FakeFullPageAccessDialog>>>,
        /// Each dialog about a command of a site mod, in order. A test answers them.
        pub(super) command_dialogs: Rc<RefCell<Vec<FakeCommandDialog>>>,
        /// Stands in for the programs on this Mac.
        pub(super) programs: Rc<FakePrograms>,
    }

    /// A dialog about a command of a site mod, until the test answers it.
    pub(super) struct FakeCommandDialog {
        pub(super) dialog: crate::page_questions::CommandDialog,
        /// Closing it answers Don't Allow, as AppKit does.
        pub(super) answer: Rc<RefCell<Option<futures::channel::oneshot::Sender<crate::page_questions::CommandChoice>>>>,
        pub(super) is_closed: Rc<Cell<bool>>,
    }

    /// Programs of a test. A name is found in /usr/local/bin, except `missing`, and a whole
    /// path that exists is followed to its file, unless a test made it a link. Each prints its
    /// arguments, unless a test chose another answer.
    #[derive(Default)]
    pub(super) struct FakePrograms {
        /// Each program that was started, with its arguments, in order.
        pub(super) started: RefCell<Vec<(PathBuf, Vec<String>)>>,
        /// What every program does from now on, instead.
        pub(super) answer: RefCell<Option<Result<crate::commands_of_site_mods::FinishedProgram, String>>>,
        /// What a name or path in `commandsOnThisMac` leads to, as a link would.
        pub(super) links: RefCell<std::collections::HashMap<String, PathBuf>>,
        /// Which file is at each path now. Others are the same file forever.
        pub(super) files: RefCell<std::collections::HashMap<PathBuf, crate::permissions::IdentityOfProgramFile>>,
        /// How many times the browser stopped every program, as it does when it quits.
        pub(super) stopped_every_running_program: Cell<usize>,
    }

    impl FakePrograms {
        fn read_identity(&self, path: &Path) -> crate::permissions::IdentityOfProgramFile {
            self.files.borrow().get(path).copied().unwrap_or_default()
        }
    }

    impl crate::commands_of_site_mods::ProgramsOnThisMac for FakePrograms {
        fn find_program(
            &self,
            program: &str,
        ) -> futures::future::LocalBoxFuture<'static, Result<crate::commands_of_site_mods::FoundProgram, String>> {
            let path = match program {
                "missing" => Err("there is no program called missing".to_string()),
                program if self.links.borrow().contains_key(program) => Ok(self.links.borrow()[program].clone()),
                program if program.starts_with('/') => {
                    let path = PathBuf::from(program);
                    Ok(path.canonicalize().unwrap_or(path))
                }
                program => Ok(PathBuf::from("/usr/local/bin").join(program)),
            };
            let found = path.map(|path| crate::commands_of_site_mods::FoundProgram {
                identity: self.read_identity(&path),
                path,
            });
            Box::pin(futures::future::ready(found))
        }

        fn stop_every_running_program(&self) {
            self.stopped_every_running_program.set(self.stopped_every_running_program.get() + 1);
        }

        fn run_program(
            &self,
            program: &crate::commands_of_site_mods::FoundProgram,
            arguments: Vec<String>,
        ) -> futures::future::LocalBoxFuture<'static, Result<crate::commands_of_site_mods::FinishedProgram, String>> {
            if self.read_identity(&program.path) != program.identity {
                let changed = Err(crate::commands_of_site_mods::PROGRAM_CHANGED.to_string());
                return Box::pin(futures::future::ready(changed));
            }
            let program = &program.path;
            let printed = arguments.join(" ") + "\n";
            self.started.borrow_mut().push((program.into(), arguments));
            let answer = self.answer.borrow().clone().unwrap_or(Ok(
                crate::commands_of_site_mods::FinishedProgram {
                    exit_code: Some(0),
                    stdout: printed,
                    stderr: String::new(),
                },
            ));
            Box::pin(futures::future::ready(answer))
        }
    }

    /// A connection dialog of a test, until it answers it.
    pub(super) struct FakeConnectionDialog {
        pub(super) dialog: crate::page_questions::ConnectionDialog,
        /// Closing it answers Don't Allow, as AppKit does.
        pub(super) answer: Rc<RefCell<Option<futures::channel::oneshot::Sender<crate::page_questions::ConnectionChoice>>>>,
        pub(super) is_closed: Rc<Cell<bool>>,
    }

    /// A dialog about full page access of a test, until it answers it.
    pub(super) struct FakeFullPageAccessDialog {
        pub(super) dialog: crate::page_questions::FullPageAccessDialog,
        /// Closing it answers Don't Allow, as AppKit does.
        pub(super) answer: Rc<RefCell<Option<futures::channel::oneshot::Sender<crate::page_questions::FullPageAccessChoice>>>>,
        pub(super) is_closed: Rc<Cell<bool>>,
    }

    /// Opens a browser with the usual mods and layout of tests and, if there is one, your own
    /// `vertical-tabs`.
    pub(super) fn open<'a>(
        your_vertical_tabs: Option<&str>,
        cx: &'a mut TestAppContext,
    ) -> (Setup, &'a mut VisualTestContext) {
        let mods: Vec<_> = your_vertical_tabs
            .map(|code| ("vertical-tabs", code))
            .into_iter()
            .collect();
        open_with(None, &mods, cx)
    }

    /// Opens a browser with your own layout and mods, instead of the usual ones of tests.
    pub(super) fn open_with<'a>(
        your_layout: Option<&str>,
        your_mods: &[(&str, &str)],
        cx: &'a mut TestAppContext,
    ) -> (Setup, &'a mut VisualTestContext) {
        let folder = TemporaryFolder::new();
        if let Some(layout) = your_layout {
            folder.write("setup/configs/test/layout.json", layout);
        }
        for (name, code) in your_mods {
            write_mod_in(&folder, name, code);
        }
        open_in(folder, cx)
    }

    /// Opens a browser with whatever is in `setup` in this folder.
    /// A browser that opens in a folder with this file uses only the shipped mods.
    pub(super) const IGNORE_YOUR_FILES: &str = "ignore-your-files";
    /// The `shortcuts.json` of a test that has none. Cmd+N opens the start page at once.
    /// Cmd+F is off, because it needs a box that few layouts of tests have.
    pub(super) const CMD_N_OPENS_A_TAB: &str = r#"{ "cmd-n": "tab-opener.openNewTab", "cmd-l": "address-bar.focusAddressField", "cmd-s": "vertical-tabs.showOrHidePanel", "cmd-f": null }"#;
    /// Simple mods that no template has. Their code is in `test-config/`.
    const MODS_OF_TESTS: [&str; 5] = [
        "address-bar",
        "downloads-list",
        "search-box",
        "tab-opener",
        "vertical-tabs",
    ];
    /// Chooses the config `test`, at `setup/configs/test/`.
    pub(super) const SETTINGS_OF_TESTS: &str = r#"{ "config": "test" }"#;
    /// For tests that count pages to know how many tabs there are, which differs once tabs
    /// are unloaded.
    pub(super) const SETTINGS_OF_TESTS_THAT_NEVER_UNLOAD_TABS: &str = r#"{ "config": "test", "tabs": { "unloadTabsNotShownForMinutes": null, "maximumLoadedTabs": null } }"#;
    /// The `layout.json` of a test that has none: the one that the browser had before
    /// there were templates, with an address bar.
    pub(super) const LAYOUT_OF_TESTS: &str = include_str!("../tests/layout-of-tests.json");
    /// A browser that opens in a folder with this file gets no config from the tests, as for
    /// someone who opens it for the first time.
    pub(super) const NEW_USER: &str = "new-user";
    /// A browser that opens in a folder with this file has no permission to run terminals,
    /// as for someone who never gave it.
    pub(super) const TERMINALS_NOT_ALLOWED: &str = "terminals-not-allowed";
    /// In a folder with this file, site mods never say that they are ready.
    pub(super) const NEVER_READY: &str = "never-ready";
    /// A browser that opens in a folder with this file is told what it says, as logging says
    /// that the last run crashed.
    pub(super) const NOTICE_ABOUT_LAST_RUN: &str = "notice-about-last-run";

    pub(super) fn open_in(
        folder: TemporaryFolder,
        cx: &mut TestAppContext,
    ) -> (Setup, &mut VisualTestContext) {
        let (storage, news) = Storage::open_without_thread(&folder.path().join("data"));
        open_with_storage(folder, storage, news, cx)
    }

    /// Opens another browser with the same files, as after a forced quit: the first
    /// one isn't told.
    pub(super) fn open_again(
        setup: Setup,
        cx: &mut TestAppContext,
    ) -> (Setup, &mut VisualTestContext) {
        // Otherwise the storage box would see a second browser.
        open_with_storage(setup.folder, setup.storage, unbounded().1, cx)
    }

    fn open_with_storage(
        folder: TemporaryFolder,
        storage: Storage,
        storage_news: UnboundedReceiver<String>,
        cx: &mut TestAppContext,
    ) -> (Setup, &mut VisualTestContext) {
        let (web, page_events) = FakeWeb::new();
        open_with_web(folder, web, page_events, storage, storage_news, cx)
    }

    fn open_with_web(
        folder: TemporaryFolder,
        web: FakeWeb,
        page_events: UnboundedReceiver<PageEvent>,
        storage: Storage,
        storage_news: UnboundedReceiver<String>,
        cx: &mut TestAppContext,
    ) -> (Setup, &mut VisualTestContext) {
        folder.quit_before_deleting(cx);
        cx.update(|cx| {
            styled_components_for_mods::init(cx);
            layout::init(cx);
        });
        let (sender, questions) = unbounded();
        let (sender_about_pages, questions_about_pages) = unbounded();
        let (memory_level_sender, memory_levels) = unbounded();
        let (link_sender, links_from_other_apps) = unbounded();
        let setup = Setup {
            memory_levels: memory_level_sender,
            links_from_other_apps: link_sender,
            asked_to_become_default_browser: Rc::default(),
            terminals: FakeTerminals::default(),
            questions_about_pages: sender_about_pages,
            connection_dialogs: Rc::default(),
            full_page_access_dialogs: Rc::default(),
            command_dialogs: Rc::default(),
            programs: Rc::default(),
            web,
            questions: sender,
            folder,
            problems: Rc::default(),
            shown_files: Rc::default(),
            restarts: Rc::default(),
            text_dialogs: Rc::default(),
            typed_texts: Rc::default(),
            storage: storage.clone(),
            secrets_of_mods: SecretsOfMods::fake(),
        };
        // Every test has a config of its own, unless it chose another.
        let is_new_user = setup.folder.path().join(NEW_USER).exists();
        if !is_new_user && !setup.folder.path().join("setup/settings.json").exists() {
            setup.folder.write("setup/settings.json", SETTINGS_OF_TESTS);
        }
        if !is_new_user && uses_the_config_of_tests(&setup.folder) {
            give_mods_to_the_config_of_tests(&setup.folder);
        }
        let files = [
            ("shortcuts.json", CMD_N_OPENS_A_TAB),
            ("layout.json", LAYOUT_OF_TESTS),
        ];
        for (file, contents) in files
            .into_iter()
            .filter(|_| !is_new_user && uses_the_config_of_tests(&setup.folder))
        {
            let path = format!("setup/configs/test/{file}");
            if !setup.folder.path().join(&path).exists() {
                setup.folder.write(&path, contents);
            }
        }
        let shipped = make_folder_of_the_app(&setup.folder);
        let mut mod_finder = ModFinder::new(setup.folder.path().join("setup"), shipped.clone());
        if setup.folder.path().join(IGNORE_YOUR_FILES).exists() {
            mod_finder = mod_finder.ignoring_your_files();
        }
        let engine = Box::new(setup.web.clone());
        let is_never_ready = setup.folder.path().join(NEVER_READY).exists();
        setup.web.site_mods.are_never_ready.set(is_never_ready);
        let (site_mod_engine, site_mod_events) = setup.web.site_mod_engine();
        let icon_events = setup.web.icons.listen();
        let picture_downloader = setup.web.icons.clone();
        let page_questions = setup.web.listen_to_questions();
        let file_events = setup.web.files.listen();
        let folder = setup.folder.path();
        let folders_for_downloads = FoldersForDownloads {
            home: folder.join("home"),
            unfinished: folder.join("data/unfinished-downloads"),
            never: vec![folder.join("setup"), folder.join("data"), shipped.clone()],
        };
        let shown = setup.shown_files.clone();
        let show_file = move |file: &Path, _: &App| shown.borrow_mut().push(file.into());
        let restarts = setup.restarts.clone();
        let open_again = move |_: &Path, in_safe_mode: bool| {
            restarts.borrow_mut().push(in_safe_mode);
            Ok(())
        };
        let heard = setup.problems.clone();
        let report = move |problem: &str| heard.borrow_mut().push(problem.into());
        let (dialogs, typed) = (setup.text_dialogs.clone(), setup.typed_texts.clone());
        let ask_for_text = move |dialog: TextDialog, _: &mut Window| {
            dialogs.borrow_mut().push(dialog);
            let (sender, answer) = futures::channel::oneshot::channel();
            sender.send(typed.borrow_mut().pop_front().flatten()).ok();
            answer
        };
        let shown_dialogs = setup.connection_dialogs.clone();
        let ask_about_connection = move |dialog, _: &mut Window| {
            let (sender, choice) = futures::channel::oneshot::channel();
            let is_closed = Rc::new(Cell::new(false));
            let answer = Rc::new(RefCell::new(Some(sender)));
            shown_dialogs.borrow_mut().push(FakeConnectionDialog {
                dialog,
                answer: answer.clone(),
                is_closed: is_closed.clone(),
            });
            let close = Box::new(move || {
                is_closed.set(true);
                if let Some(answer) = answer.borrow_mut().take() {
                    answer
                        .send(crate::page_questions::ConnectionChoice::DontAllow)
                        .ok();
                }
            });
            crate::page_questions::OpenConnectionDialog { choice, close }
        };
        let shown_dialogs = setup.full_page_access_dialogs.clone();
        let ask_about_full_page_access = move |dialog, _: &mut Window| {
            let (sender, choice) = futures::channel::oneshot::channel();
            let is_closed = Rc::new(Cell::new(false));
            let answer = Rc::new(RefCell::new(Some(sender)));
            shown_dialogs.borrow_mut().push(FakeFullPageAccessDialog {
                dialog,
                answer: answer.clone(),
                is_closed: is_closed.clone(),
            });
            let close = Box::new(move || {
                is_closed.set(true);
                if let Some(answer) = answer.borrow_mut().take() {
                    answer
                        .send(crate::page_questions::FullPageAccessChoice::DontAllow)
                        .ok();
                }
            });
            crate::page_questions::OpenFullPageAccessDialog { choice, close }
        };
        let shown_dialogs = setup.command_dialogs.clone();
        let ask_about_command = move |dialog, _: &mut Window| {
            let (sender, choice) = futures::channel::oneshot::channel();
            let is_closed = Rc::new(Cell::new(false));
            let answer = Rc::new(RefCell::new(Some(sender)));
            shown_dialogs.borrow_mut().push(FakeCommandDialog {
                dialog,
                answer: answer.clone(),
                is_closed: is_closed.clone(),
            });
            let close = Box::new(move || {
                is_closed.set(true);
                if let Some(answer) = answer.borrow_mut().take() {
                    answer.send(crate::page_questions::CommandChoice::DontAllow).ok();
                }
            });
            crate::page_questions::OpenCommandDialog { choice, close }
        };
        let programs_on_this_mac: Rc<dyn crate::commands_of_site_mods::ProgramsOnThisMac> =
            setup.programs.clone();
        let notice_about_last_run =
            std::fs::read_to_string(setup.folder.path().join(NOTICE_ABOUT_LAST_RUN)).ok();
        let asked = setup.asked_to_become_default_browser.clone();
        let make_default_browser = move || {
            asked.set(asked.get() + 1);
            futures::FutureExt::boxed_local(futures::future::ready(Ok::<(), String>(())))
        };
        let terminals = setup.terminals.clone();
        let secrets_of_mods = setup.secrets_of_mods.clone();
        let folder_of_start_scripts = setup.folder.path().join("data/terminal-start-scripts");
        let home_folder = setup.folder.path().join("home");
        // Tests have them, unless they are about the permission.
        let data_folder = setup.folder.path().join("data");
        let permissions = data_folder.join("permissions.json");
        // Not where a test put a file instead of the folder.
        let can_have_permissions = data_folder.is_dir() || !data_folder.exists();
        if !setup.folder.path().join(TERMINALS_NOT_ALLOWED).exists()
            && !permissions.exists()
            && can_have_permissions
        {
            setup
                .folder
                .write("data/permissions.json", r#"{ "allowTerminals": true }"#);
        }
        let (_, cx) = cx.add_window_view(|window, cx| {
            let outside_world = OutsideWorld {
                engine,
                page_events,
                icon_events,
                picture_downloader,
                page_questions,
                ask_for_text: Rc::new(ask_for_text),
                file_events,
                folders_for_downloads,
                show_file: Box::new(show_file),
                site_mod_engine: Box::new(site_mod_engine),
                site_mod_events,
                questions,
                questions_about_pages,
                ask_about_connection: Rc::new(ask_about_connection),
                ask_about_full_page_access: Rc::new(ask_about_full_page_access),
                ask_about_command: Rc::new(ask_about_command),
                // The window of a test is in front once it is told, and its dialogs don't change it.
                is_window_in_front: Rc::new(|window: &Window| window.is_window_active()),
                programs_on_this_mac,
                mod_finder,
                storage,
                storage_news,
                secrets_of_mods,
                open_again_after_quitting: Rc::new(open_again),
                memory_levels,
                notice_about_last_run,
                links_from_other_apps,
                make_default_browser: Rc::new(make_default_browser),
                terminal_engine: terminals.engine(),
                folder_of_terminal_start_scripts: folder_of_start_scripts,
                home_folder,
                data_folder,
            };
            OnlyChild(fill_window(outside_world, report, window, cx))
        });
        cx.run_until_parked();
        (setup, cx)
    }

    /// Test windows need a view made on the spot.
    struct OnlyChild(Entity<WindowContents>);

    /// Where the browser put the first of the red, yellow and green buttons in the window.
    /// `None` while they are hidden.
    pub(super) fn find_system_traffic_light_buttons(
        cx: &mut VisualTestContext,
    ) -> Option<Point<Pixels>> {
        cx.update(|window, cx| {
            let only_child = window.root::<OnlyChild>().flatten()?;
            let contents = only_child.read(cx).0.read(cx).0.clone();
            let layout = contents.downcast::<WindowLayout>().ok()?;
            let buttons = layout.read(cx).find_system_traffic_light_buttons(window);
            buttons.first().map(|button| button.origin)
        })
    }

    /// As if macOS turned light or dark, which gpui can't do in tests.
    pub(super) fn pretend_that_macos_shows(appearance: Appearance, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            let only_child = window.root::<OnlyChild>().flatten().unwrap();
            let contents = only_child.read(cx).0.read(cx).0.clone();
            let layout = contents.downcast::<WindowLayout>().unwrap();
            let theme = layout.read(cx).theme();
            theme.update(cx, |theme, cx| {
                theme.pretend_that_macos_shows(appearance, cx)
            });
        });
        cx.run_until_parked();
    }

    impl Render for OnlyChild {
        fn render(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            self.0.clone()
        }
    }

    /// A mod that fills the panel, so that it can be clicked anywhere. `report`
    /// shows a value to the test, as the address given to the first tab.
    pub(super) fn test_mod(render: &str, on_click: &str) -> String {
        format!(
            r#"import {{ View, div }} from "gpui-kit";
import * as core from "core/tabs";
const report = (value) => core.navigateTab(core.getOpenTabs()[0].id, "data:," + JSON.stringify(value));
export default class TestMod extends View {{
  render(cx) {{
    this.renders = (this.renders ?? 0) + 1;
    {render}
    return div().id("area").size_full().on_click(() => {{ {on_click} }});
  }}
}}"#
        )
    }

    pub(super) fn write_mod_in(folder: &TemporaryFolder, name: &str, code: &str) {
        write_mod_of_kind(folder, "view", name, code);
    }

    pub(super) fn write_mod_of_kind(folder: &TemporaryFolder, kind: &str, name: &str, code: &str) {
        let description = format!(r#"{{ "type": "{kind}", "entry": "main.js", "core": "1",
                "permissions": ["tabs:open-any-page", "pages:read-text"] }}"#);
        let config = name_config_in(folder);
        folder.write(
            &format!("setup/configs/{config}/mods/{name}/mod.json"),
            &description,
        );
        folder.write(&format!("setup/configs/{config}/mods/{name}/main.js"), code);
    }

    /// The config that `setup/settings.json` names. Without that file it is `test`, which a
    /// browser of a test uses unless the test says otherwise.
    pub(super) fn name_config_in(folder: &TemporaryFolder) -> String {
        let Ok(settings) = std::fs::read_to_string(folder.path().join("setup/settings.json"))
        else {
            return "test".into();
        };
        let settings: serde_json::Value = serde_json::from_str(&settings).unwrap_or_default();
        settings["config"].as_str().unwrap_or_default().into()
    }

    /// Like the app's own folder, `Resources`. This repository is arranged the same way, except
    /// that `run.sh` adds the ad blocker. Here it is one that does nothing.
    fn make_folder_of_the_app(folder: &TemporaryFolder) -> PathBuf {
        let app = folder.path().join("app");
        if app.exists() {
            return app;
        }
        let ad_blocker = "app/mods/ublock-origin-lite";
        let description = r#"{ "type": "site", "title": "uBlock Origin Lite" }"#;
        folder.write(&format!("{ad_blocker}/mod.json"), description);
        let manifest = r#"{ "manifest_version": 3, "name": "uBlock Origin Lite", "version": "1" }"#;
        folder.write(&format!("{ad_blocker}/manifest.json"), manifest);
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        for name in ["templates", "example-mods", "shortcuts.json", "themes"] {
            symlink(repository.join(name), app.join(name)).unwrap();
        }
        for app_mod in std::fs::read_dir(repository.join("mods"))
            .unwrap()
            .flatten()
        {
            symlink(app_mod.path(), app.join("mods").join(app_mod.file_name())).unwrap();
        }
        app
    }

    /// Chooses a config that is a copy of this template, with its name.
    pub(super) fn write_config_from_template(folder: &TemporaryFolder, template: &str) {
        let settings = format!(r#"{{ "config": "{template}" }}"#);
        folder.write("setup/settings.json", &settings);
        let configs = folder.path().join("setup/configs");
        std::fs::create_dir_all(&configs).unwrap();
        let templates = Path::new(env!("CARGO_MANIFEST_DIR")).join("templates");
        let mut copy = std::process::Command::new("cp");
        copy.arg("-R").arg(templates.join(template)).arg(configs);
        assert!(copy.status().unwrap().success());
    }

    /// Those that its layout and most tests use, unless the test has its own: links to the app
    /// mods without the ad blocker, and what `test-config/` has.
    fn give_mods_to_the_config_of_tests(folder: &TemporaryFolder) {
        let mods = folder.path().join("setup/configs/test/mods");
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        for app_mod in std::fs::read_dir(repository.join("mods"))
            .unwrap()
            .flatten()
        {
            let name = app_mod.file_name().into_string().unwrap();
            if !mods.join(&name).exists() {
                let link = format!(r#"{{ "use": "core/{name}" }}"#);
                folder.write(&format!("setup/configs/test/mods/{name}/mod.json"), &link);
            }
        }
        for name in MODS_OF_TESTS {
            if !mods.join(name).exists() {
                put_back_mod_of_tests(folder, name);
            }
        }
    }

    /// Writes one of [`MODS_OF_TESTS`] in the config of tests, as it is in `test-config/`.
    pub(super) fn put_back_mod_of_tests(folder: &TemporaryFolder, name: &str) {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mods = repository.join("test-config/configs/checklist/mods");
        for file in ["main.js", "mod.json"] {
            let text = std::fs::read_to_string(mods.join(name).join(file)).unwrap();
            folder.write(&format!("setup/configs/test/mods/{name}/{file}"), &text);
        }
    }

    fn uses_the_config_of_tests(folder: &TemporaryFolder) -> bool {
        name_config_in(folder) == "test"
    }

    impl Setup {
        pub(super) fn write_mod(&self, name: &str, code: &str) {
            write_mod_in(&self.folder, name, code);
        }

        /// What `describe-browser config-problems` would print, and its exit code.
        pub(super) fn ask_for_problems(&self, cx: &mut VisualTestContext) -> (String, u8) {
            let (question, answer) = Question::new(Request::ConfigProblems);
            self.questions.unbounded_send(question).unwrap();
            // No time passes, so live reload can't have noticed anything by itself.
            cx.run_until_parked();
            let answer = answer.try_recv().unwrap();
            (answer.text, answer.exit_code)
        }

        /// Returns what was printed since the last time.
        pub(super) fn take_problems(&self) -> Vec<String> {
            self.problems.take()
        }

        /// Reloads the tab on screen, to see which one it is.
        pub(super) fn find_shown_tab(&self, cx: &mut VisualTestContext) -> Option<TabId> {
            let tabs = self.web.open_tabs();
            let reloads = |tab: &TabId| {
                let calls = self.web.calls(*tab);
                calls.iter().filter(|call| *call == "reload").count()
            };
            let before: Vec<_> = tabs.iter().map(reloads).collect();
            press_keys("cmd-r", cx);
            let mut shown = tabs.iter().zip(before);
            shown
                .find(|(tab, before)| reloads(tab) > *before)
                .map(|(tab, _)| *tab)
        }

        /// Clicks a [`test_mod`], and returns what it reported.
        pub(super) fn click_and_get_report(&self, cx: &mut VisualTestContext) -> serde_json::Value {
            self.click_at_and_get_report(100., cx)
        }

        pub(super) fn click_at_and_get_report(
            &self,
            y: f32,
            cx: &mut VisualTestContext,
        ) -> serde_json::Value {
            let calls_before: Vec<_> = (self.web.open_tabs().into_iter())
                .map(|tab| (tab, self.web.calls(tab).len()))
                .collect();
            click_panel(y, cx);
            // The first tab's page, or a new one if that tab was unloaded.
            let is_new = |tab: &TabId| {
                let before = calls_before.iter().find(|(known, _)| known == tab);
                self.web.calls(*tab).len() > before.map_or(0, |(_, count)| *count)
            };
            let tabs = self.web.open_tabs();
            let tab = tabs.into_iter().find(is_new).unwrap();
            let calls = self.web.calls(tab);
            let report = calls.last().unwrap().strip_prefix("load data:,").unwrap();
            serde_json::from_str(report).unwrap()
        }

        fn only_problem(&self) -> String {
            let problems = self.problems.borrow();
            let is_problem = |line: &&String| !line.contains("Using the copy in ");
            let problems: Vec<_> = problems.iter().filter(is_problem).collect();
            assert_eq!(problems.len(), 1, "{problems:?}");
            problems[0].clone()
        }
    }

    /// With the newest tab on screen, and its address drawn somewhere. Only what is unsafe is
    /// shown, and a click on that shows why.
    pub(super) fn assert_says_when_it_is_not_secure(setup: &Setup, cx: &mut VisualTestContext) {
        const SIGN: &str = "still icons/lock.svg";
        const URL: &str = "https://dev.example/";
        let tab = *setup.web.open_tabs().last().unwrap();
        for (url, problem, is_shown) in [
            (URL, None, false),
            (URL, Some(CertificateProblem::Expired), true),
            // Another website, before the new page has begun to arrive.
            ("https://other.example/", None, false),
            ("http://dev.example/", None, true),
            // Nothing leaves the computer.
            ("http://localhost:3000/", None, false),
            ("http://127.0.0.1:3000/", None, false),
            (URL, Some(CertificateProblem::NotTrusted), true),
        ] {
            let certificate = (url == URL).then(|| describe_certificate_with(problem));
            setup.web.show_certificate(tab, url, certificate, cx);
            let sign = cx.debug_bounds(SIGN);
            assert_eq!(sign.is_some(), is_shown, "{url} {problem:?}");
        }
        let sign = bounds_of(SIGN, cx).center();
        let count_quads =
            |cx: &mut VisualTestContext| cx.update(|window, _| window.painted_quads().len());
        let before = count_quads(cx);
        click(sign, cx);
        // The details are open, and the click did nothing else.
        assert!(count_quads(cx) > before);
        assert!(cx.debug_bounds(SIGN).is_some());
        assert_eq!(setup.web.open_tabs().last(), Some(&tab));
        press_keys("escape", cx);
        assert_eq!(count_quads(cx), before);
        let (problems, count) = setup.ask_for_problems(cx);
        assert_eq!(count, 0, "{problems}");
    }

    /// Panels then hide and show at once, for tests that only look at where they end up.
    pub(super) fn stop_motion(cx: &mut VisualTestContext) {
        cx.update(|_, cx| cx.set_reduce_motion(true));
        cx.run_until_parked();
    }

    /// One at a time, because a mod may have to answer before the next.
    pub(super) fn press_keys(keys: &str, cx: &mut VisualTestContext) {
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            cx.run_until_parked();
        }
    }

    /// Presses a button on the side of the mouse, and lets it go.
    pub(super) fn press_side_button(
        button: NavigationDirection,
        at: Point<Pixels>,
        held: Modifiers,
        cx: &mut VisualTestContext,
    ) {
        let button = MouseButton::Navigate(button);
        cx.simulate_mouse_down(at, button, held);
        cx.simulate_mouse_up(at, button, held);
        cx.run_until_parked();
    }

    pub(super) fn click_panel(y: f32, cx: &mut VisualTestContext) {
        cx.simulate_click(point(px(60.), px(y)), Modifiers::default());
        cx.run_until_parked();
    }

    /// In the usual `vertical-tabs`, below its row "New tab", without pinned tabs.
    const FIRST_ROW: f32 = 80.;
    const HEIGHT_OF_ROW: f32 = 38.;

    /// The middle of a row of the usual `vertical-tabs`, for a tab or folder.
    pub(super) fn middle_of_row(number: usize) -> f32 {
        FIRST_ROW + HEIGHT_OF_ROW * (number as f32 + 0.5)
    }

    /// Right-clicks a tab of the usual `vertical-tabs`. Its menu opens below its `bottom`.
    pub(super) fn choose_in_menu(number: usize, x: f32, bottom: f32, cx: &mut VisualTestContext) {
        right_click(point(px(x), px(bottom - 10.)), cx);
        click_panel(bottom + 23. + 36. * number as f32, cx);
        wait_until_saves_are_noticed(cx);
    }

    pub(super) fn right_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        let (none, right) = (Modifiers::default(), MouseButton::Right);
        cx.simulate_mouse_down(at, right, none);
        cx.simulate_mouse_up(at, right, none);
        cx.run_until_parked();
    }

    /// Clicks down the rows, and returns each tab that showed, in order.
    fn click_every_row(setup: &Setup, cx: &mut VisualTestContext) -> Vec<TabId> {
        let mut seen = Vec::new();
        for row in 0..8 {
            click_panel(middle_of_row(row), cx);
            seen.extend(setup.find_shown_tab(cx));
        }
        seen.dedup();
        seen
    }

    #[gpui::test]
    fn clicking_a_title_in_the_shipped_mod_shows_that_tab(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        press_keys("cmd-n cmd-n", cx);
        let tabs = setup.web.open_tabs();
        assert_eq!(tabs.len(), 3);
        // Start from the first, so that each click has something to change.
        press_keys("ctrl-tab", cx);
        assert_eq!(click_every_row(&setup, cx), tabs);

        // Switching never loads a page again.
        for tab in tabs {
            let calls = setup.web.calls(tab);
            let loads = calls.iter().filter(|call| call.starts_with("load "));
            assert_eq!(loads.count(), 1);
        }
        assert!(setup.problems.borrow().is_empty());
    }

    #[gpui::test]
    fn your_copy_hears_of_new_titles_but_not_of_the_same_one(cx: &mut TestAppContext) {
        let code = test_mod(
            "this.titles = core.getOpenTabs().map((tab) => tab.title);",
            "report([this.renders, ...this.titles]);",
        );
        let (setup, cx) = open(Some(&code), cx);
        let tab = setup.web.open_tabs()[0];
        let renders = setup.click_and_get_report(cx)[0].as_u64().unwrap();

        setup.web.set_title(tab, "News", cx);
        let expected = serde_json::json!([renders + 1, "News"]);
        assert_eq!(setup.click_and_get_report(cx), expected);
        setup.web.set_title(tab, "News", cx);
        assert_eq!(setup.click_and_get_report(cx), expected);
    }

    #[gpui::test]
    fn a_hundred_changes_at_once_cause_one_redraw(cx: &mut TestAppContext) {
        let code = test_mod(
            "core.getOpenTabs();",
            r#"if (this.done) return report([this.renders, core.getOpenTabs().length]);
               this.done = true;
               for (let i = 0; i < 100; i++) core.openTab("https://example.com/");
               report([this.renders, core.getOpenTabs().length]);"#,
        );
        let folder = TemporaryFolder::new();
        folder.write(
            "setup/settings.json",
            SETTINGS_OF_TESTS_THAT_NEVER_UNLOAD_TABS,
        );
        write_mod_in(&folder, "vertical-tabs", &code);
        let (setup, cx) = open_in(folder, cx);
        let before = setup.click_and_get_report(cx);
        // Changes happen after the click, so it still saw one tab.
        assert_eq!(before[1], 1);
        let after = setup.click_and_get_report(cx);
        assert_eq!(after[1], 101);
        assert_eq!(after[0].as_u64(), before[0].as_u64().map(|count| count + 1));
    }

    #[gpui::test]
    fn mods_get_plain_facts_about_tabs(cx: &mut TestAppContext) {
        let code = test_mod(
            "",
            "report({ open: core.getOpenTabs(), shown: core.getShownTab(), now: Date.now() });",
        );
        let (setup, cx) = open(Some(&code), cx);
        let tab = setup.web.open_tabs()[0];
        setup.web.set_title(tab, "News", cx);
        let report = setup.click_and_get_report(cx);
        assert_eq!(report["shown"], report["open"][0]);

        let shown = report["shown"].as_object().unwrap();
        let names: Vec<_> = shown.keys().map(String::as_str).collect();
        let expected = [
            "id",
            "title",
            "url",
            "live",
            "canGoBack",
            "canGoForward",
            "openedAt",
            "isLeftOutOfTabLists",
            "lastViewedAt",
        ];
        assert_eq!(names, expected);
        assert!(shown["id"].is_string());
        assert_eq!(shown["title"], "News");
        assert_eq!(shown["url"], "https://example.com/");
        assert_eq!(shown["live"], "ready");
        let now = report["now"].as_f64().unwrap();
        for time in ["openedAt", "lastViewedAt"] {
            let age = now - shown[time].as_f64().unwrap();
            assert!((0. ..60_000.).contains(&age), "{time} is {age} ms ago");
        }
    }

    /// What a website showed, with nothing wrong unless you say so.
    pub(super) fn describe_certificate_with(problem: Option<CertificateProblem>) -> Certificate {
        Certificate {
            problem,
            issued_to: "dev.example".into(),
            issued_by: "Let's Encrypt".into(),
            websites: vec!["dev.example".into(), "*.dev.example".into()],
            valid_from: None,
            valid_until: Some(UNIX_EPOCH + Duration::from_secs(1_706_745_600)),
        }
    }

    #[gpui::test]
    fn mods_get_the_certificate_also_if_nothing_is_wrong(cx: &mut TestAppContext) {
        const URL: &str = "https://dev.example/";
        let code = test_mod("", "report(core.getShownTab().certificate ?? null);");
        let (setup, cx) = open(Some(&code), cx);
        let tab = setup.web.open_tabs()[0];
        assert_eq!(setup.click_and_get_report(cx), json!(null));
        let mut expected = json!({
            "problem": null,
            "issuedTo": "dev.example",
            "issuedBy": "Let's Encrypt",
            "websites": ["dev.example", "*.dev.example"],
            "validFrom": null,
            "validUntil": 1_706_745_600_000_u64,
        });
        for (problem, name) in [
            (None, json!(null)),
            (Some(CertificateProblem::Expired), json!("expired")),
            (Some(CertificateProblem::NotYetValid), json!("notYetValid")),
            (
                Some(CertificateProblem::WrongWebsite),
                json!("wrongWebsite"),
            ),
            (Some(CertificateProblem::NotTrusted), json!("notTrusted")),
            (Some(CertificateProblem::Revoked), json!("revoked")),
            (Some(CertificateProblem::Other), json!("other")),
        ] {
            let certificate = describe_certificate_with(problem);
            setup.web.show_certificate(tab, URL, Some(certificate), cx);
            expected["problem"] = name;
            let report = setup.click_and_get_report(cx);
            assert_eq!(
                report["validUntil"].as_f64(),
                expected["validUntil"].as_f64()
            );
            for field in ["problem", "issuedTo", "issuedBy", "websites", "validFrom"] {
                assert_eq!(report[field], expected[field], "{field}");
            }
        }
    }

    #[gpui::test]
    fn mods_can_ask_for_every_change(cx: &mut TestAppContext) {
        let code = test_mod(
            "",
            r#"const [first, second] = core.getOpenTabs();
               core.goBackInTab(first.id);
               core.goForwardInTab(first.id);
               core.reloadTab(first.id);
               core.navigateTab(first.id, "https://apple.com/");
               core.closeTab(second.id);
               // It has gone by the time these run.
               core.showTab(second.id);
               core.navigateTab(second.id, "https://example.com/");"#,
        );
        let (setup, cx) = open(Some(&code), cx);
        press_keys("cmd-n", cx);
        let tabs = setup.web.open_tabs();
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));

        click_panel(100., cx);
        assert_eq!(setup.web.open_tabs(), [tabs[0]]);
        assert_eq!(
            setup.web.calls(tabs[0])[1..],
            ["back", "forward", "reload", "load https://apple.com/"]
        );
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
        assert!(setup.problems.borrow().is_empty());
    }

    #[gpui::test]
    fn a_request_that_makes_no_sense_is_an_error_with_file_and_line(cx: &mut TestAppContext) {
        for (request, expected) in [
            (
                "core.openTab('example.com');",
                "openTab() needs a full address",
            ),
            (
                "core.openTab('localhost:3000');",
                "openTab() needs a full address",
            ),
            (
                "core.navigateTab(core.getShownTab().id, '');",
                "navigateTab() needs a full address",
            ),
            ("core.closeTab('1');", "closeTab() needs the `id` of a tab"),
        ] {
            let mut cx = cx.new_app();
            let (setup, cx) = open(Some(&test_mod("", request)), &mut cx);
            let tabs = setup.web.open_tabs();
            assert_eq!(setup.ask_for_problems(cx).1, 0);
            click_panel(100., cx);
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 1, "{text}");
            assert!(text.contains(expected), "{text}");
            assert!(text.contains("main.js:8:"), "{text}");
            assert_eq!(setup.web.open_tabs(), tabs);
        }
    }

    #[gpui::test]
    fn a_request_that_fails_after_the_click_is_an_error_until_the_mod_is_saved(
        cx: &mut TestAppContext,
    ) {
        let fails = format!("core.openTab('{REFUSED_ADDRESS}');");
        let (setup, cx) = open(Some(&test_mod("", &fails)), cx);
        click_panel(100., cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1, "{text}");
        assert!(text.contains("vertical-tabs: openTab() failed: "), "{text}");
        assert!(cx.debug_bounds("mod-problems").is_some());

        setup.write_mod("vertical-tabs", &test_mod("", ""));
        assert_eq!(setup.ask_for_problems(cx).1, 0);
    }

    #[gpui::test]
    fn types_that_can_not_be_written_are_an_error(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        // A file is where the folder should be.
        folder.write("setup/reference", "");
        let (setup, cx) = open_in(folder, cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1, "{text}");
        assert!(
            text.contains("could not write the reference folder"),
            "{text}"
        );
        assert!(!text.contains(": nothing"), "{text}");

        // The next save tries again.
        std::fs::remove_file(setup.folder.path().join("setup/reference")).unwrap();
        setup.write_mod("vertical-tabs", &test_mod("", ""));
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(
            setup
                .folder
                .read("setup/reference/api/core-tabs.d.ts")
                .contains("core/tabs")
        );
    }

    #[gpui::test]
    fn the_types_follow_the_installed_data_mods(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        let listed = |setup: &Setup| {
            let types = setup.folder.read("setup/reference/api/data-mods.d.ts");
            types.contains(r#""numbers": "#)
        };
        assert!(!listed(&setup));
        write_numbers(&setup, COUNTER);
        // `check` asks this first, so the types are there when it looks.
        setup.ask_for_problems(cx);
        assert!(listed(&setup));
        std::fs::remove_dir_all(setup.folder.path().join("setup/configs/test/mods/numbers"))
            .unwrap();
        setup.ask_for_problems(cx);
        assert!(!listed(&setup));
    }

    #[gpui::test]
    fn with_no_tab_open_nothing_is_shown(cx: &mut TestAppContext) {
        let code = test_mod(
            "this.shown = core.getShownTab();",
            "core.openTab(`https://shown-was-${this.shown}/`);",
        );
        let (setup, cx) = open(Some(&code), cx);
        press_keys("cmd-w", cx);
        assert!(setup.web.open_tabs().is_empty());
        click_panel(100., cx);
        let tab = setup.web.open_tabs()[0];
        assert_eq!(setup.web.calls(tab), ["load https://shown-was-null/"]);
        assert_eq!(setup.find_shown_tab(cx), Some(tab));
    }

    #[gpui::test]
    fn changing_a_tab_while_drawing_is_an_error_with_file_and_line(cx: &mut TestAppContext) {
        let code = test_mod(
            "if (core.getShownTab()) core.closeTab(core.getShownTab().id);",
            "",
        );
        let (setup, cx) = open(Some(&code), cx);
        let failure = setup.only_problem();
        for expected in [
            "vertical-tabs: ",
            "closeTab() can't be used while drawing",
            "setup/configs/test/mods/vertical-tabs/main.js:7:",
        ] {
            assert!(failure.contains(expected), "{failure}");
        }
        assert!(setup.find_shown_tab(cx).is_some());
    }

    #[gpui::test]
    fn a_row_works_with_the_keyboard(cx: &mut TestAppContext) {
        let code = r#"import { View } from "gpui-kit";
            import { openTab } from "core/tabs";
            import { ListRow } from "core/ui";
            export default class extends View {
                render() {
                    return ListRow.new("row").label("Open").on_click(() => openTab("https://row.test/"));
                }
            }"#;
        let (setup, cx) = open(Some(code), cx);
        let tabs_before = setup.web.open_tabs().len();
        // A click leaves the keyboard where it is.
        click(point(px(100.), px(18.)), cx);
        assert_eq!(setup.web.open_tabs().len(), tabs_before + 1);
        cx.update(|window, cx| {
            window.blur(cx);
            window.focus_next(cx);
        });
        for (key, opened) in [("enter", 2), ("space", 3)] {
            let keystroke = gpui::Keystroke::parse(key).unwrap();
            cx.simulate_event(gpui::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui::KeyUpEvent { keystroke });
            cx.run_until_parked();
            assert_eq!(setup.web.open_tabs().len(), tabs_before + opened, "{key}");
            // The new page took the keyboard.
            cx.update(|window, cx| {
                window.blur(cx);
                window.focus_next(cx);
            });
        }
    }

    #[gpui::test]
    fn a_mod_can_restyle_a_button(cx: &mut TestAppContext) {
        let code = r##"import { View } from "gpui-kit";
            import { v_flex } from "gpui-base";
            import { Button } from "core/ui";
            export default class extends View {
                render() {
                    return v_flex()
                        .child(Button.new("main").primary().w(100).h(40))
                        .child(Button.new("red").w(100).h(40).bg("#ff0000"));
                }
            }"##;
        let (setup, cx) = open(Some(code), cx);
        let colors = |cx: &mut VisualTestContext| {
            [20., 60.].map(|y| {
                super::tests_of_test_config::color_at("panel vertical-tabs", 50., y, cx).to_rgb()
            })
        };
        // It starts in the corner, on the first button, and colours that. It has to move
        // there before it can leave.
        for to in [20., 400.] {
            cx.simulate_mouse_move(point(px(to), px(to)), None, Modifiers::default());
            cx.run_until_parked();
        }
        // Colours are rounded on their way through gpui-component.
        let are_close = |seen: [gpui::Rgba; 2], expected: [gpui::Rgba; 2]| {
            seen.iter().zip(expected).all(|(seen, expected)| {
                let channels = [
                    (seen.r, expected.r),
                    (seen.g, expected.g),
                    (seen.b, expected.b),
                ];
                channels
                    .iter()
                    .all(|(seen, expected)| (seen - expected).abs() < 0.01)
            })
        };
        let red = gpui::rgb(0xff0000);
        assert!(are_close(colors(cx), [gpui::rgb(0x2f5bea), red]));
        let theme = r##"{ "colors": {
            "background": "#ffffff", "foreground": "#000000", "primary": "#00ff00"
        } }"##;
        setup
            .folder
            .write("setup/configs/test/themes/default-light.json", theme);
        wait_until_saves_are_noticed(cx);
        assert!(are_close(colors(cx), [gpui::rgb(0x00ff00), red]));
    }

    /// gpui-shell finds out after the mod's own code has run.
    #[gpui::test]
    fn putting_something_in_a_row_is_an_error_of_that_mod(cx: &mut TestAppContext) {
        let code = r#"import { View, div } from "gpui-kit";
            import { ListRow } from "core/ui";
            export default class extends View {
                render() { return ListRow.new("row").child(div()); }
            }"#;
        let (setup, cx) = open(Some(code), cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1, "{text}");
        let expected =
            "vertical-tabs: failed to materialize `ListRow`: nothing can be put in this component";
        assert!(text.contains(expected), "{text}");
    }

    #[gpui::test]
    fn a_mod_that_does_not_load_says_why_until_it_is_fixed(cx: &mut TestAppContext) {
        for code in [
            "export default class {",
            r#"import { getTabs } from "core/tabs";"#,
            r#"import { x } from "./missing.js";"#,
        ] {
            let mut cx = cx.new_app();
            let (setup, cx) = open(Some(code), &mut cx);
            let failure = setup.only_problem();
            assert!(failure.starts_with("vertical-tabs: "), "{failure}");
            assert!(failure.contains("setup/configs/test/mods/vertical-tabs/main.js"));
            assert!(cx.debug_bounds("mod-problems").is_some());
            let (text, _) = setup.ask_for_problems(cx);
            assert!(text.contains("vertical-tabs: nothing"), "{text}");

            press_keys("cmd-n", cx);
            let tabs = setup.web.open_tabs();
            put_back_mod_of_tests(&setup.folder, "vertical-tabs");
            assert_eq!(setup.ask_for_problems(cx).1, 0);
            click_panel(middle_of_row(0), cx);
            assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
        }
    }

    #[gpui::test]
    fn the_page_is_usable_when_a_mod_can_not_draw(cx: &mut TestAppContext) {
        let code = test_mod(r#"throw new Error("oh no");"#, "");
        let (setup, cx) = open(Some(&code), cx);
        let failure = setup.only_problem();
        assert!(failure.starts_with("vertical-tabs: "), "{failure}");
        assert!(failure.contains("oh no"), "{failure}");

        press_keys("cmd-n", cx);
        let tabs = setup.web.open_tabs();
        assert_eq!(tabs.len(), 2);
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[1]));
        // Failing in the same way again isn't news.
        assert_eq!(setup.problems.borrow().len(), 1);
    }

    #[gpui::test]
    fn starting_writes_types_to_the_setup_folder(cx: &mut TestAppContext) {
        let (setup, _) = open(None, cx);
        for (module, function) in [
            ("tabs", "getOpenTabs(): readonly Tab[];"),
            ("data", "readFromDataMod"),
            ("data", "newId"),
            ("actions", "runAction"),
        ] {
            let types = setup
                .folder
                .read(&format!("setup/reference/api/core-{module}.d.ts"));
            let declared = format!("declare module \"core/{module}\" {{");
            assert!(types.starts_with(&declared), "{types}");
            assert!(types.ends_with("\n}\n"), "{types}");
            assert!(types.contains(&format!("export function {function}")));
            assert_eq!(types.matches("declare module").count(), 1);
        }
        let others = setup.folder.read("setup/reference/api/gpui.d.ts");
        assert!(others.contains("declare module \"gpui-kit\""));
        assert!(!others.contains("declare module \"core/"));
        assert!(!others.contains("core/run-data-mod"));
        assert!(setup.folder.read("setup/jsconfig.json").contains("checkJs"));
    }

    /// Waits as long as a save may take to be noticed: the files must look the same in two
    /// looks in a row, and the first may come just before the save. The clock is pretend,
    /// so this takes no time.
    pub(super) fn wait_until_saves_are_noticed(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.executor()
                .advance_clock(crate::live_reload::TIME_BETWEEN_LOOKS);
            cx.run_until_parked();
        }
    }

    fn count_loads(setup: &Setup) -> usize {
        let tabs = setup.web.open_tabs();
        let calls = tabs.iter().flat_map(|&tab| setup.web.calls(tab));
        calls.filter(|call| call.contains("duckduckgo")).count()
    }

    #[gpui::test]
    fn saving_a_mod_updates_the_window_and_no_page_reloads(cx: &mut TestAppContext) {
        let (setup, cx) = open(Some(&opens("https://one.example/")), cx);
        setup.write_mod("vertical-tabs", &opens("https://two.example/"));
        wait_until_saves_are_noticed(cx);
        click_panel(100., cx);
        assert_eq!(address_of_newest_tab(&setup), "load https://two.example/");
        assert_eq!(count_loads(&setup), 1);
        assert!(setup.take_problems().is_empty());

        // Without its folder it stops, though the browser has shown it before.
        let yours = setup
            .folder
            .path()
            .join("setup/configs/test/mods/vertical-tabs");
        std::fs::remove_dir_all(yours).unwrap();
        wait_until_saves_are_noticed(cx);
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("vertical-tabs: not installed"), "{text}");
        put_back_mod_of_tests(&setup.folder, "vertical-tabs");
        wait_until_saves_are_noticed(cx);
        press_keys("ctrl-tab", cx);
        let tabs = setup.web.open_tabs();
        click_panel(middle_of_row(0), cx);
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));
        assert_eq!(setup.ask_for_problems(cx).1, 0);
    }

    #[gpui::test]
    fn saving_broken_code_only_shows_the_error_until_it_is_fixed(cx: &mut TestAppContext) {
        let (setup, cx) = open(Some(&opens("https://one.example/")), cx);
        for broken in [
            "export default class {".to_string(),
            test_mod(r#"throw new Error("oh no");"#, ""),
        ] {
            setup.write_mod("vertical-tabs", &broken);
            wait_until_saves_are_noticed(cx);
            let problems = setup.take_problems();
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert!(problems[0].contains("setup/configs/test/mods/vertical-tabs/main.js:"));
            assert!(problems[1].contains("previous version"));
            let message = bounds_of("mod-problems", cx);
            click_panel(f32::from(message.bottom()) + 20., cx);
            assert_eq!(address_of_newest_tab(&setup), "load https://one.example/");
        }
        setup.write_mod("vertical-tabs", &opens("https://two.example/"));
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds("mod-problems").is_none());
        assert!(setup.take_problems().is_empty());
        click_panel(100., cx);
        assert_eq!(address_of_newest_tab(&setup), "load https://two.example/");
    }

    #[gpui::test]
    fn saving_the_layout_moves_mods_without_starting_them_again(cx: &mut TestAppContext) {
        let counter = test_mod(
            "",
            "this.clicks = (this.clicks ?? 0) + 1; core.openTab(`https://${this.clicks}/`);",
        );
        let (setup, cx) = open_with(None, &[("vertical-tabs", &counter)], cx);
        click(bounds_of("panel vertical-tabs", cx).center(), cx);

        // It moves, and a mod that is written just after the layout appears.
        let layout = r#"{ "row": [
            { "pages": true },
            { "mod": "notes", "size": 100 },
            { "mod": "vertical-tabs", "size": 200 }
        ] }"#;
        setup.folder.write("setup/configs/test/layout.json", layout);
        wait_until_saves_are_noticed(cx);
        assert!(setup.take_problems()[0].contains("notes: not installed"));
        setup.write_mod("notes", &opens("https://notes.example/"));
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds("mod-problems").is_none());
        click(bounds_of("panel notes", cx).center(), cx);
        assert_eq!(address_of_newest_tab(&setup), "load https://notes.example/");
        assert_eq!(bounds_of("pages", cx).left(), px(0.));
        click(bounds_of("panel vertical-tabs", cx).center(), cx);
        assert_eq!(address_of_newest_tab(&setup), "load https://2/");

        // A broken one changes nothing but says why.
        setup
            .folder
            .write("setup/configs/test/layout.json", "{ \"row\": [\n oops");
        wait_until_saves_are_noticed(cx);
        let problems = setup.take_problems();
        assert!(problems[0].contains("line 2"), "{problems:?}");
        assert!(problems[1].contains("previous layout"));
        assert!(cx.debug_bounds("layout-problems").is_some());
        assert_eq!(bounds_of("panel notes", cx).size.width, px(100.));

        setup
            .folder
            .write("setup/configs/test/layout.json", r#"{ "pages": true }"#);
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds("layout-problems").is_none());
        assert!(cx.debug_bounds("panel notes").is_none());
        assert_eq!(count_loads(&setup), 1);
    }

    #[gpui::test]
    fn errors_are_about_the_files_as_they_are_now(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(text.contains("config.\n\nNo problems.\n"), "{text}");
        assert!(text.contains("/mods/vertical-tabs"), "{text}");

        for (broken, expected) in [
            ("export default class {".to_string(), "main.js:1"),
            (test_mod("missing();", ""), "main.js:7:"),
        ] {
            setup.write_mod("vertical-tabs", &broken);
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 1);
            assert!(text.contains(expected), "{text}");
            assert!(text.contains("previous version"), "{text}");
        }
        // It works until it is clicked.
        setup.write_mod("vertical-tabs", &test_mod("", "missing();"));
        assert_eq!(setup.ask_for_problems(cx).1, 0);
        click_panel(100., cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(text.contains("main.js:8:"), "{text}");
        // The window shows it too.
        assert!(cx.debug_bounds("mod-problems").is_some());

        setup.write_mod("vertical-tabs", &test_mod("", ""));
        assert_eq!(setup.ask_for_problems(cx).1, 0);
        assert!(cx.debug_bounds("mod-problems").is_none());
    }

    #[gpui::test]
    fn errors_include_the_layout(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        let twice = r#"{ "row": [{ "mod": "vertical-tabs" }, { "mod": "vertical-tabs" }] }"#;
        setup.folder.write("setup/configs/test/layout.json", twice);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(text.contains("the id \"vertical-tabs\""), "{text}");

        let odd = r#"{ "row": [{ "mod": "vertical-tabs", "colour": 1 }, { "pages": true }] }"#;
        setup.folder.write("setup/configs/test/layout.json", odd);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0);
        assert!(
            text.contains("Warnings:") && text.contains("\"colour\""),
            "{text}"
        );
    }

    #[gpui::test]
    fn shortcuts_still_work_when_a_mod_with_the_keyboard_is_replaced(cx: &mut TestAppContext) {
        let field = r#"import { View } from "gpui-kit";
import { Input, InputState, v_flex } from "gpui-base";
export default class Field extends View {
  init() { this.field = InputState.new({}); }
  render() { return v_flex().child(Input.new(this.field).h(40)); }
}"#;
        let (setup, cx) = open(Some(field), cx);
        // Beside the buttons of the window.
        click(point(px(100.), px(20.)), cx);
        setup.write_mod("vertical-tabs", &test_mod("", ""));
        wait_until_saves_are_noticed(cx);
        press_keys("cmd-n", cx);
        assert_eq!(setup.web.open_tabs().len(), 2);
    }

    pub(super) fn bounds_of(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.debug_bounds(name)
            .unwrap_or_else(|| panic!("{name} is not on screen"))
    }

    pub(super) fn click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }

    /// Two presses close together, as GPUI tells of them.
    pub(super) fn double_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        for click_count in [1, 2] {
            cx.simulate_event(gpui::MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
            });
            cx.run_until_parked();
        }
    }

    /// Something a mod does when it is clicked, that a test can see.
    fn opens(address: &str) -> String {
        test_mod("", &format!("core.openTab('{address}');"))
    }

    pub(super) fn address_of_newest_tab(setup: &Setup) -> String {
        let tab = *setup.web.open_tabs().last().unwrap();
        setup.web.calls(tab)[0].clone()
    }

    #[gpui::test]
    fn the_shipped_layout_has_the_tabs_beside_the_page(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        let tabs = bounds_of("panel vertical-tabs", cx);
        let pages = bounds_of("pages", cx);
        assert_eq!((tabs.left(), tabs.right()), (px(0.), px(240.)));
        assert_eq!(pages.left(), tabs.right());
        // The address bar is just a bar, so it can't be dragged taller.
        let line_below_bar = point(pages.center().x, pages.top());
        drag_to(line_below_bar, line_below_bar + point(px(0.), px(30.)), cx);
        assert_eq!(bounds_of("pages", cx), pages);
        assert!(setup.problems.borrow().is_empty());
        assert!(cx.debug_bounds("layout-problems").is_none());
    }

    #[gpui::test]
    fn swapping_the_entries_moves_the_tabs_to_the_right(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [{ "pages": true }, { "mod": "vertical-tabs", "size": 240 }] }"#;
        let (setup, cx) = open_with(Some(layout), &[], cx);
        let tabs = bounds_of("panel vertical-tabs", cx);
        let pages = bounds_of("pages", cx);
        assert_eq!(pages.left(), px(0.));
        assert_eq!(tabs.left(), pages.right());
        assert_eq!(tabs.size.width, px(240.));

        // The mod works there too.
        press_keys("cmd-n", cx);
        let first = setup.web.open_tabs()[0];
        assert_ne!(setup.find_shown_tab(cx), Some(first));
        click(tabs.origin + point(px(60.), px(middle_of_row(0))), cx);
        assert_eq!(setup.find_shown_tab(cx), Some(first));
        assert!(setup.problems.borrow().is_empty());
    }

    #[gpui::test]
    fn a_second_mod_needs_only_a_folder_and_a_line(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "vertical-tabs", "size": 240 },
            { "mod": "notes", "size": 100 },
            { "pages": true }
        ] }"#;
        let notes = opens("https://notes.example/");
        let (setup, cx) = open_with(Some(layout), &[("notes", &notes)], cx);
        click(bounds_of("panel notes", cx).center(), cx);
        assert_eq!(address_of_newest_tab(&setup), "load https://notes.example/");
        // The first mod heard about it. Start from the first tab, so that each
        // click has something to change.
        press_keys("ctrl-tab", cx);
        assert_eq!(click_every_row(&setup, cx), setup.web.open_tabs());
        assert!(setup.problems.borrow().is_empty());
    }

    #[gpui::test]
    fn one_mod_in_two_panels_keeps_two_states(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "counter", "size": 100 },
            { "mod": "counter", "id": "another", "size": 100 },
            { "pages": true }
        ] }"#;
        let counter = test_mod(
            "",
            "this.clicks = (this.clicks ?? 0) + 1; core.openTab(`https://${this.clicks}/`);",
        );
        let (setup, cx) = open_with(Some(layout), &[("counter", &counter)], cx);
        for (panel, expected) in [
            ("panel counter", "load https://1/"),
            ("panel counter", "load https://2/"),
            ("panel another", "load https://1/"),
        ] {
            click(bounds_of(panel, cx).center(), cx);
            assert_eq!(address_of_newest_tab(&setup), expected);
        }
    }

    #[gpui::test]
    fn a_broken_mod_shows_why_in_its_panel_and_the_rest_works(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "broken", "size": 200 },
            { "mod": "good", "size": 100 },
            { "pages": true }
        ] }"#;
        let throws = test_mod(r#"throw new Error("oh no");"#, "");
        for (broken, expected) in [
            (Some("export default class {"), "broken/main.js"),
            (Some(throws.as_str()), "oh no"),
            (None, "not installed"),
        ] {
            let mut cx = cx.new_app();
            let good = opens("https://good.example/");
            let mut mods = vec![("good", good.as_str())];
            mods.extend(broken.map(|code| ("broken", code)));
            let (setup, cx) = open_with(Some(layout), &mods, &mut cx);
            let problem = setup.only_problem();
            assert!(problem.starts_with("broken: "), "{problem}");
            assert!(problem.contains(expected), "{problem}");
            let message = bounds_of("mod-problems", cx);
            let panel = bounds_of("panel broken", cx);
            assert_eq!(message.left(), panel.left());
            assert!(message.right() <= panel.right());

            click(bounds_of("panel good", cx).center(), cx);
            assert_eq!(address_of_newest_tab(&setup), "load https://good.example/");
            assert!(bounds_of("pages", cx).size.width > px(0.));
            let newest = setup.web.open_tabs().last().copied();
            assert_eq!(setup.find_shown_tab(cx), newest);
        }
    }

    #[gpui::test]
    fn a_broken_layout_shows_why_and_only_the_page(cx: &mut TestAppContext) {
        let (setup, cx) = open_with(Some("{ \"row\": [\n oops"), &[], cx);
        {
            let problems = setup.problems.borrow();
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert!(problems[0].contains("setup/configs/test/layout.json"));
            assert!(problems[0].contains("line 2"));
            assert!(problems[1].contains("only the page is shown"));
        }
        assert!(cx.debug_bounds("panel vertical-tabs").is_none());
        let errors = bounds_of("layout-problems", cx);
        let pages = bounds_of("pages", cx);
        assert_eq!(pages.left(), px(0.));
        assert_eq!(
            (errors.left(), errors.bottom()),
            (pages.left(), pages.top())
        );

        // The same without one.
        std::fs::remove_file(setup.folder.path().join("setup/configs/test/layout.json")).unwrap();
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1, "{text}");
        assert!(text.contains("layout.json: could not be read"), "{text}");

        setup
            .folder
            .write("setup/configs/test/layout.json", LAYOUT_OF_TESTS);
        assert_eq!(setup.ask_for_problems(cx).1, 0);
        assert!(cx.debug_bounds("panel vertical-tabs").is_some());
    }

    #[gpui::test]
    fn dragging_a_line_runs_no_mod_code(cx: &mut TestAppContext) {
        let code = test_mod("", "report(this.renders);");
        let (setup, cx) = open(Some(&code), cx);
        let before = setup.click_and_get_report(cx);
        let edge = point(bounds_of("pages", cx).left(), px(300.));
        cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
        for x in 0..50 {
            let at = edge + point(px(x as f32), px(0.));
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
        }
        let end = edge + point(px(49.), px(0.));
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        assert_eq!(bounds_of("panel vertical-tabs", cx).right(), end.x);
        assert_eq!(setup.click_and_get_report(cx), before);
    }

    /// Opens the setup that people try by hand, from a copy, because the browser
    /// writes into it.
    fn open_bookmarks_example(
        change: impl FnOnce(&TemporaryFolder),
        cx: &mut TestAppContext,
    ) -> (Setup, &mut VisualTestContext) {
        let folder = TemporaryFolder::new();
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/bookmarks-test");
        for file in [
            "layout.json",
            "mods/bookmarks/mod.json",
            "mods/bookmarks/main.js",
            "mods/bookmarks-panel/mod.json",
            "mods/bookmarks-panel/main.js",
        ] {
            let contents =
                std::fs::read_to_string(example.join("configs/bookmarks-test").join(file));
            folder.write(&format!("setup/configs/test/{file}"), &contents.unwrap());
        }
        change(&folder);
        open_in(folder, cx)
    }

    const LEFT: &str = "panel bookmarks-left";
    const RIGHT: &str = "panel bookmarks-right";

    pub(super) fn click_in(panel: &'static str, x: f32, y: f32, cx: &mut VisualTestContext) {
        let panel = bounds_of(panel, cx);
        click(panel.origin + point(px(x), px(y)), cx);
    }

    /// Opens every bookmark that a panel of the example lists, from the top, and
    /// returns their addresses.
    fn open_each_bookmark(
        panel: &'static str,
        setup: &Setup,
        cx: &mut VisualTestContext,
    ) -> Vec<String> {
        let mut opened = Vec::new();
        // The rows begin under the button. Each is taller than one step.
        let mut y = 45.;
        while y < 300. {
            let before = setup.web.open_tabs().len();
            click_in(panel, 60., y, cx);
            if setup.web.open_tabs().len() > before {
                opened.push(address_of_newest_tab(setup));
                // Into the next row.
                y += 38.;
            } else {
                y += 2.;
            }
        }
        opened
    }

    #[gpui::test]
    fn both_panels_show_the_same_bookmarks(cx: &mut TestAppContext) {
        let (setup, cx) = open_bookmarks_example(|_| {}, cx);
        assert!(open_each_bookmark(LEFT, &setup, cx).is_empty());
        let add_in = |panel, cx: &mut VisualTestContext| click_in(panel, 60., 20., cx);
        add_in(LEFT, cx);
        add_in(RIGHT, cx);
        let page = "load https://example.com/";
        assert_eq!(open_each_bookmark(LEFT, &setup, cx), [page, page]);
        assert_eq!(open_each_bookmark(RIGHT, &setup, cx), [page, page]);

        // The button at the end of the first row.
        click_in(RIGHT, 240. - 8. - 18., 66., cx);
        assert_eq!(open_each_bookmark(LEFT, &setup, cx), [page]);
        assert_eq!(open_each_bookmark(RIGHT, &setup, cx), [page]);

        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(text.contains("bookmarks (data mod): "), "{text}");
    }

    #[gpui::test]
    fn panels_still_work_without_their_data_mod(cx: &mut TestAppContext) {
        for (code, expected) in [
            (None, "there is no mod \"bookmarks\""),
            (Some("export default {"), "no copy of it works"),
        ] {
            let mut cx = cx.new_app();
            let change = |folder: &TemporaryFolder| match code {
                Some(code) => folder.write("setup/configs/test/mods/bookmarks/main.js", code),
                None => {
                    let data_mod = folder.path().join("setup/configs/test/mods/bookmarks");
                    std::fs::remove_dir_all(data_mod).unwrap();
                }
            };
            let (setup, cx) = open_bookmarks_example(change, &mut cx);
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, u8::from(code.is_some()), "{text}");
            if code.is_some() {
                assert!(
                    text.contains("setup/configs/test/mods/bookmarks/main.js:1"),
                    "{text}"
                );
                assert!(text.contains("bookmarks (data mod): nothing"), "{text}");
            }
            assert!(cx.debug_bounds("mod-problems").is_none());

            click_in(LEFT, 60., 20., cx);
            let (text, _) = setup.ask_for_problems(cx);
            assert!(text.contains("bookmarks-panel: "), "{text}");
            assert!(text.contains(expected), "{text}");
        }
    }

    #[gpui::test]
    fn the_example_shows_its_message_when_an_action_fails(cx: &mut TestAppContext) {
        let change = |folder: &TemporaryFolder| {
            let panel = "setup/configs/test/mods/bookmarks-panel/main.js";
            // Text on screen can't be read back, so it is said as well.
            let code = folder.read(panel);
            let shown = "panel.child(renderProblem(this.problem))";
            assert!(code.contains(shown));
            let said = "{ console.log(`shows: ${this.problem}`); return panel.child(renderProblem(this.problem)); }";
            folder.write(panel, &code.replace(shown, said));
            let fails = r#"export default { queries: { list: () => [] },
                actions: { add() { throw new Error("no more room"); } } };"#;
            folder.write("setup/configs/test/mods/bookmarks/main.js", fails);
        };
        let (setup, cx) = open_bookmarks_example(change, cx);
        click_in(LEFT, 60., 20., cx);
        let (text, _) = setup.ask_for_problems(cx);
        assert!(
            text.contains("shows: Could not change the bookmarks: "),
            "{text}"
        );
        assert!(text.contains("no more room"), "{text}");
    }

    /// A browser with a data mod, `numbers`, and a [`test_mod`] that uses it in the
    /// panels `first` and `second`.
    pub(super) fn open_with_data_mod<'a>(
        data_mod: &str,
        render: &str,
        on_click: &str,
        cx: &'a mut TestAppContext,
    ) -> (Setup, &'a mut VisualTestContext) {
        let folder = TemporaryFolder::new();
        let layout = r#"{ "row": [
            { "mod": "user", "id": "first", "size": 100 },
            { "mod": "user", "id": "second", "size": 100 },
            { "pages": true }
        ] }"#;
        folder.write("setup/configs/test/layout.json", layout);
        write_mod_of_kind(&folder, "data", "numbers", data_mod);
        let user = test_mod(render, on_click);
        let import = r#"import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";"#;
        write_mod_in(&folder, "user", &format!("{import} {user}"));
        open_in(folder, cx)
    }

    const COUNTER: &str = r#"let count = 0, runs = 0;
export default {
  queries: { read: () => ({ count, runs: ++runs }), count: () => count },
  actions: { add: ({ amount }) => (count += amount) },
};"#;

    #[gpui::test]
    fn a_hundred_actions_in_one_click_run_in_order_and_draw_once(cx: &mut TestAppContext) {
        let on_click = r#"if (this.answers) return report([this.renders, this.number, this.answers]);
            const asked = Array.from({ length: 100 }, () => runAction("numbers.add", { amount: 1 }));
            Promise.all(asked).then((answers) => { this.answers = answers; });"#;
        let render = r#"this.number = readFromDataMod("numbers", "count");"#;
        let (setup, cx) = open_with_data_mod(COUNTER, render, on_click, cx);
        click_in("panel first", 50., 100., cx);
        let report = setup.click_and_get_report(cx);
        // Loading, the first result, the start page, and all the changes at once.
        assert_eq!(report[0], 4);
        assert_eq!(
            report[1],
            serde_json::json!({ "status": "ready", "data": 100 })
        );
        let expected: Vec<_> = (1..=100).collect();
        assert_eq!(report[2], serde_json::json!(expected));
    }

    #[gpui::test]
    fn views_share_a_result_and_reading_it_again_runs_nothing(cx: &mut TestAppContext) {
        let render = r#"this.reading = readFromDataMod("numbers", "read");"#;
        let (setup, cx) = open_with_data_mod(COUNTER, render, "report(this.reading.data);", cx);
        press_keys("cmd-n", cx);
        // Opening a tab drew everything again, but this data mod never read tabs.
        let report = setup.click_and_get_report(cx);
        assert_eq!(report, serde_json::json!({ "count": 0, "runs": 1 }));
    }

    #[gpui::test]
    fn a_query_that_reads_tabs_follows_them(cx: &mut TestAppContext) {
        let data_mod = r#"import { getOpenTabs } from "core/tabs";
export default { queries: { tabs: () => getOpenTabs().length } };"#;
        let render = r#"this.tabs = readFromDataMod("numbers", "tabs").data;"#;
        let (setup, cx) = open_with_data_mod(data_mod, render, "report(this.tabs);", cx);
        assert_eq!(setup.click_and_get_report(cx), 1);
        press_keys("cmd-n", cx);
        cx.run_until_parked();
        assert_eq!(setup.click_and_get_report(cx), 2);
        assert!(setup.problems.borrow().is_empty());
    }

    #[gpui::test]
    fn data_mods_can_change_tabs_in_actions_but_not_in_queries(cx: &mut TestAppContext) {
        let data_mod = r#"import { openTab } from "core/tabs";
const open = () => {
  openTab("https://opened.example/");
};
export default { queries: { open }, actions: { open } };"#;
        let render = r#"this.reading = readFromDataMod("numbers", "open");"#;
        let on_click = r#"runAction("numbers.open");"#;
        let (setup, cx) = open_with_data_mod(data_mod, render, on_click, cx);
        let (text, _) = setup.ask_for_problems(cx);
        let expected = "openTab() can't be used in a query. Call it from an action or event.";
        assert!(text.contains("numbers: numbers.open() failed: "), "{text}");
        assert!(text.contains(expected), "{text}");
        assert!(
            text.contains("setup/configs/test/mods/numbers/main.js:3:"),
            "{text}"
        );
        assert_eq!(setup.web.open_tabs().len(), 1);

        click_in("panel first", 50., 100., cx);
        assert_eq!(
            address_of_newest_tab(&setup),
            "load https://opened.example/"
        );
    }

    #[gpui::test]
    fn a_failed_action_reaches_the_view_and_the_problem_list(cx: &mut TestAppContext) {
        let data_mod = r#"export default {
  actions: {
    async fail() {
      await null;
      throw new TypeError("oh no");
    },
    odd() { throw "text"; },
    big: () => Array(10001).fill(0),
  },
};"#;
        let on_click = r#"if (this.caught) return report(this.caught);
            this.caught = [];
            for (const action of ["fail", "odd", "big", "mispelled"]) {
              runAction(`numbers.${action}`).catch((error) => this.caught.push(error.message));
            }
            runAction("numbers.fail");"#;
        let (setup, cx) = open_with_data_mod(data_mod, "", on_click, cx);
        click_in("panel first", 50., 100., cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        let message = bounds_of("mod-problems", cx);
        let report = setup.click_at_and_get_report(f32::from(message.bottom()) + 20., cx);
        let caught = report.as_array().unwrap();
        assert_eq!(caught.len(), 4);
        assert_eq!(exit_code, 1);
        for expected in [
            "numbers.fail() failed: TypeError: oh no\n    at fail (",
            "setup/configs/test/mods/numbers/main.js:5:",
            "numbers.odd() failed: it threw text, which isn't an Error",
            "numbers.big() failed: RangeError: array has 10001 items",
            "has no action \"mispelled\". It has: fail, odd, big",
        ] {
            let in_view = |error: &serde_json::Value| error.as_str().unwrap().contains(expected);
            assert!(caught.iter().any(in_view), "{expected}: {caught:?}");
            assert!(text.contains(expected), "{expected}: {text}");
        }
        for hidden in ["start-", "describe-browser-data-mods"] {
            assert!(!text.contains(hidden), "{text}");
        }
        // Above the one that asked.
        assert_eq!(message.left(), bounds_of("panel first", cx).left());
    }

    #[gpui::test]
    fn data_mod_functions_in_the_wrong_place_are_errors_with_file_and_line(
        cx: &mut TestAppContext,
    ) {
        for (render, on_click, expected) in [
            (
                r#"readFromDataMod("numbers", "cuont");"#,
                "",
                "has no query \"cuont\". It has: read, count",
            ),
            (
                "",
                r#"readFromDataMod("numbers", "count");"#,
                "readFromDataMod() works only while drawing",
            ),
            (
                r#"runAction("numbers.add");"#,
                "",
                "runAction() can't be used while drawing",
            ),
            (
                r#"readFromDataMod("numbers", "count", "text");"#,
                "",
                "takes the arguments as one object",
            ),
        ] {
            let mut cx = cx.new_app();
            let (setup, cx) = open_with_data_mod(COUNTER, render, on_click, &mut cx);
            click_in("panel first", 50., 300., cx);
            let (text, _) = setup.ask_for_problems(cx);
            assert!(text.contains(expected), "{text}");
            assert!(
                text.contains("setup/configs/test/mods/user/main.js:"),
                "{text}"
            );
        }
    }

    #[gpui::test]
    fn a_data_mod_that_makes_no_sense_says_why(cx: &mut TestAppContext) {
        for (code, expected) in [
            (
                "export const queries = {};",
                "must `export default` an object",
            ),
            (
                "export default { events: { \"tab.onOpne\"() {} } };",
                "no event \"tab.onOpne\". The events are: browser.onStart, tab.onOpen, tab.onShow, tab.onClose",
            ),
            ("export default { querys: {} };", "not \"querys\""),
            (
                "export default { queries: { list: [] } };",
                "\"list\" in \"queries\" must be a function",
            ),
            (
                r#"import { readFromDataMod } from "core/data";"#,
                "readFromDataMod",
            ),
            (
                r#"import { View } from "gpui-kit";"#,
                "main.js:1: a data mod can't import \"gpui-kit\"",
            ),
            ("export default {};\nmissing();", "main.js:2"),
        ] {
            let mut cx = cx.new_app();
            let (setup, cx) = open_with_data_mod(code, "", "", &mut cx);
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 1);
            assert!(text.contains(expected), "{text}");
            assert!(
                text.contains("setup/configs/test/mods/numbers/main.js"),
                "{text}"
            );
            assert!(!text.contains("describe-browser-data-mods"), "{text}");
        }
    }

    #[gpui::test]
    fn a_mod_json_that_can_not_be_read_is_told_once(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        // One is in the layout and one isn't, so that could be a data mod.
        folder.write("setup/configs/test/mods/unknown/mod.json", "{");
        folder.write(
            "setup/configs/test/layout.json",
            r#"{ "row": [{ "mod": "other" }, { "pages": true }] }"#,
        );
        folder.write("setup/configs/test/mods/other/mod.json", "{");
        let (setup, cx) = open_in(folder, cx);
        let (text, _) = setup.ask_for_problems(cx);
        for name in ["unknown", "other"] {
            let file = format!("setup/configs/test/mods/{name}/mod.json");
            assert_eq!(text.matches(&file).count(), 1, "{text}");
        }
    }

    /// A browser with the data mod `numbers`, and two views that follow its query
    /// `count`. See [`click_add`] and [`read_counter`].
    fn open_counter<'a>(
        data_mod: &str,
        cx: &'a mut TestAppContext,
    ) -> (Setup, &'a mut VisualTestContext) {
        let (setup, cx) = open_with_data_mod(data_mod, "", "", cx);
        setup.write_mod("user", VIEW_OF_COUNTER);
        wait_until_saves_are_noticed(cx);
        setup.take_problems();
        (setup, cx)
    }

    const VIEW_OF_COUNTER: &str = r#"import { View, div } from "gpui-kit";
import { h_flex } from "gpui-base";
import * as core from "core/tabs";
import { runAction } from "core/actions";
import { readFromDataMod } from "core/data";
export default class Counter extends View {
  render() {
    const { status, data } = readFromDataMod("numbers", "count");
    (this.seen ??= []).push([status, data]);
    return h_flex().size_full()
      .child(div().id("add").w(50).h_full().on_click(() => {
        runAction("numbers.add", { amount: 1 }).catch((error) => { this.error = error.message; });
      }))
      .child(div().id("report").w(50).h_full().on_click(() => {
        const report = { seen: this.seen, error: this.error ?? null };
        core.navigateTab(core.getOpenTabs()[0].id, "data:," + JSON.stringify(report));
      }));
  }
}"#;
    /// Below any message.
    const LOW_IN_WINDOW: f32 = 700.;

    /// In the first view.
    fn click_add(cx: &mut VisualTestContext) {
        click(point(px(25.), px(LOW_IN_WINDOW)), cx);
    }

    /// What the first view has seen each time it was drawn, and the last error.
    fn read_counter(setup: &Setup, cx: &mut VisualTestContext) -> serde_json::Value {
        click(point(px(75.), px(LOW_IN_WINDOW)), cx);
        let calls = setup.web.calls(setup.web.open_tabs()[0]);
        let report = calls.last().unwrap().strip_prefix("load data:,").unwrap();
        serde_json::from_str(report).unwrap()
    }

    fn last_seen(setup: &Setup, cx: &mut VisualTestContext) -> serde_json::Value {
        let report = read_counter(setup, cx);
        report["seen"].as_array().unwrap().last().unwrap().clone()
    }

    fn write_numbers(setup: &Setup, code: &str) {
        write_mod_of_kind(&setup.folder, "data", "numbers", code);
    }

    #[gpui::test]
    fn saving_a_data_mod_updates_the_views_without_a_flash(cx: &mut TestAppContext) {
        let (setup, cx) = open_counter(COUNTER, cx);
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["ready", 0]));
        write_numbers(&setup, &COUNTER.replace("count = 0", "count = 100"));
        wait_until_saves_are_noticed(cx);
        let report = read_counter(&setup, cx);
        let seen = report["seen"].as_array().unwrap();
        assert_eq!(seen.last().unwrap(), &serde_json::json!(["ready", 100]));
        let loading = seen.iter().filter(|seen| seen[0] != "ready");
        assert_eq!(loading.count(), 1, "{seen:?}");
        assert!(setup.take_problems().is_empty());

        // A broken one changes nothing, and neither does one that makes no sense.
        for (broken, expected) in [
            ("export default {", "numbers/main.js:1"),
            ("missing();\nexport default {};", "numbers/main.js:1"),
            ("export default { querys: {} };", "not \"querys\""),
        ] {
            write_numbers(&setup, broken);
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 1);
            assert!(text.contains(expected), "{text}");
            assert!(
                text.contains("The previous version keeps running"),
                "{text}"
            );
            assert!(!text.contains("numbers (data mod): nothing"), "{text}");
            assert!(cx.debug_bounds("mod-problems").is_none());
        }
        setup
            .folder
            .write("setup/configs/test/mods/numbers/mod.json", "{");
        assert_eq!(setup.ask_for_problems(cx).1, 1);
        click_add(cx);
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["ready", 101]));

        write_numbers(&setup, COUNTER);
        assert_eq!(setup.ask_for_problems(cx).1, 0);
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["ready", 0]));
    }

    #[gpui::test]
    fn a_data_mod_can_come_and_go_while_the_browser_is_open(cx: &mut TestAppContext) {
        let (setup, cx) = open_counter(COUNTER, cx);
        let folder = setup.folder.path().join("setup/configs/test/mods/numbers");
        std::fs::remove_dir_all(&folder).unwrap();
        wait_until_saves_are_noticed(cx);
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["missing", null]));
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(!text.contains("numbers"), "{text}");

        write_numbers(&setup, COUNTER);
        wait_until_saves_are_noticed(cx);
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["ready", 0]));
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(text.contains("numbers (data mod): "), "{text}");
    }

    #[gpui::test]
    fn a_data_mod_that_freezes_is_started_again_once(cx: &mut TestAppContext) {
        let froze = "Mod frozen: numbers stopped responding and was shut down.";
        for (freezes, has_line) in [
            ("while (true) {}", true),
            ("return new Promise(() => {});", false),
        ] {
            let mut cx = cx.new_app();
            let data_mod = format!(
                "let count = 0;\nexport default {{\n  queries: {{ count: () => count }},\n  \
                 actions: {{ add() {{\n    count += 1;\n    if (count === 2) {{ {freezes} }}\n  }} }},\n}};"
            );
            let (setup, cx) = open_counter(&data_mod, &mut cx);
            let add = |cx: &mut VisualTestContext| {
                click_add(cx);
                cx.executor().advance_clock(Duration::from_secs(11));
                cx.run_until_parked();
            };
            click_add(cx);
            assert_eq!(last_seen(&setup, cx), serde_json::json!(["ready", 1]));

            // What it had in memory is gone, and the window shows nothing.
            add(cx);
            let report = read_counter(&setup, cx);
            let seen = report["seen"].as_array().unwrap();
            assert_eq!(seen.last().unwrap(), &serde_json::json!(["ready", 0]));
            let error = report["error"].as_str().unwrap();
            assert!(error.contains("Some of its changes may already"), "{error}");
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 1);
            assert!(
                text.contains("numbers: it froze, so it was stopped: "),
                "{text}"
            );
            assert!(
                text.contains("It hadn't answered: the action \"add\""),
                "{text}"
            );
            assert!(text.contains("It was started again."), "{text}");
            assert_eq!(text.contains("numbers/main.js:6"), has_line, "{text}");
            assert!(text.contains("numbers (data mod): /"), "{text}");
            assert!(!text.contains(froze), "{text}");

            // The second time, it stays stopped. The last result is still there.
            add(cx);
            add(cx);
            assert_eq!(last_seen(&setup, cx), serde_json::json!(["error", 1]));
            let (text, _) = setup.ask_for_problems(cx);
            assert!(text.contains("It stays stopped until"), "{text}");
            assert!(text.contains("numbers (data mod): nothing"), "{text}");
            assert_eq!(text.matches(froze).count(), 2, "{text}");
            assert!(cx.debug_bounds("mod-problems").is_some());

            write_numbers(&setup, COUNTER);
            setup.write_mod("user", &test_mod("", ""));
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, 0, "{text}");
            assert!(cx.debug_bounds("mod-problems").is_none());
        }
    }

    #[gpui::test]
    fn freezes_long_ago_do_not_count(cx: &mut TestAppContext) {
        let data_mod = r#"export default {
  queries: { count: () => 0 },
  actions: { add: () => new Promise(() => {}) },
};"#;
        let (setup, cx) = open_counter(data_mod, cx);
        for _ in 0..3 {
            click_add(cx);
            cx.executor().advance_clock(Duration::from_secs(11 * 60));
            cx.run_until_parked();
            let (text, _) = setup.ask_for_problems(cx);
            assert!(text.contains("It was started again."), "{text}");
        }
    }

    #[gpui::test]
    fn a_data_mod_that_freezes_while_it_loads_changes_nothing(cx: &mut TestAppContext) {
        let (setup, cx) = open_counter(COUNTER, cx);
        write_numbers(&setup, "while (true) {}");
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("numbers/main.js"), "{text}");
        assert!(text.contains("was stopped"), "{text}");
        assert!(
            text.contains("The previous version keeps running"),
            "{text}"
        );
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["ready", 0]));

        write_numbers(
            &setup,
            &format!("await new Promise(() => {{}});\n{COUNTER}"),
        );
        let (text, _) = setup.ask_for_problems(cx);
        assert!(
            text.contains("numbers/main.js: it has an `await` outside a function"),
            "{text}"
        );
        assert!(
            text.contains("The previous version keeps running"),
            "{text}"
        );
    }

    #[gpui::test]
    fn a_frozen_query_freezes_the_window_only_twice(cx: &mut TestAppContext) {
        let data_mod = r#"export default {
  queries: { count() { while (true) {} } },
};"#;
        let (setup, cx) = open_counter(data_mod, cx);
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("It stays stopped until"), "{text}");
        assert!(
            text.contains("setup/configs/test/mods/numbers/main.js:2"),
            "{text}"
        );
        assert!(
            text.contains("It hadn't answered: the query \"count\""),
            "{text}"
        );
        // This would take another 5 seconds if it still ran.
        let started = std::time::Instant::now();
        press_keys("cmd-n", cx);
        assert_eq!(last_seen(&setup, cx), serde_json::json!(["error", null]));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[gpui::test]
    fn a_view_that_freezes_is_started_again_once(cx: &mut TestAppContext) {
        let code = test_mod(
            "",
            r#"if (core.getOpenTabs().length > 1) while (true) {}
               core.openTab("https://example.com/");"#,
        );
        let layout = r#"{ "row": [{ "mod": "mine", "size": 240 }, { "pages": true }] }"#;
        let (setup, cx) = open_with(Some(layout), &[("mine", &code)], cx);
        click_panel(100., cx);
        click_panel(100., cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(
            text.contains("mine: it froze, so it was stopped: "),
            "{text}"
        );
        assert!(text.contains("main.js:8"), "{text}");
        assert!(text.contains("It was started again."), "{text}");
        assert!(cx.debug_bounds("mod-problems").is_none());
        assert!(cx.debug_bounds("mod-contents").is_some());

        click_panel(100., cx);
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("It stays stopped until"), "{text}");
        assert!(cx.debug_bounds("mod-problems").is_some());
        assert!(cx.debug_bounds("mod-contents").is_none());
        // The browser still works.
        press_keys("cmd-n", cx);
        assert_eq!(setup.web.open_tabs().len(), 3);

        setup.write_mod("mine", &test_mod("", ""));
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds("mod-problems").is_none());
        assert_eq!(setup.ask_for_problems(cx).1, 0);
    }

    #[gpui::test]
    fn bookmarks_are_still_there_after_a_forced_quit(cx: &mut TestAppContext) {
        let page = "load https://example.com/";
        let mut first = cx.new_app();
        let (setup, window) = open_bookmarks_example(|_| {}, &mut first);
        click_in(LEFT, 60., 20., window);
        click_in(LEFT, 60., 20., window);
        assert_eq!(open_each_bookmark(RIGHT, &setup, window), [page, page]);
        click_in(RIGHT, 240. - 8. - 18., 66., window);

        let (setup, cx) = open_again(setup, cx);
        assert_eq!(open_each_bookmark(LEFT, &setup, cx), [page]);
        assert_eq!(setup.ask_for_problems(cx).1, 0);
    }

    /// A data mod whose action `add` runs `code`, and whose query `count` returns
    /// what it said last.
    fn data_mod_that_runs(code: &str) -> String {
        format!(
            r#"import {{ saveItem, getItem, getAllItems, deleteItem }} from "core/data";
let said = 0;
const fails = async (act) => {{ try {{ await act(); return "worked"; }} catch (error) {{ return error.message; }} }};
export default {{
  queries: {{ count: () => said }},
  actions: {{ async add() {{ {code} }} }},
}};"#
        )
    }

    #[gpui::test]
    fn a_data_mod_saves_finds_and_deletes_items(cx: &mut TestAppContext) {
        let code = r#"
            const one = await saveItem({ type: "a", list: [1, { deep: null }] });
            const [two, three] = await saveItem([{ type: "b" }, { type: "c" }]);
            await saveItem({ ...one, type: "changed" });
            await deleteItem([two.id]);
            await deleteItem(two.id);
            const all = await getAllItems();
            said = [
              all.length, all[0].id === one.id, all[0].type, all[0].list[1].deep, all[1].id === three.id,
              await getItem(two.id), (await getItem(three.id)).type,
              (await saveItem([])).length, two.id.length,
              (await getAllItems({ newest: 1 })).map(({ type }) => type),
              (await getAllItems({ newest: 5 })).map(({ type }) => type),
            ];"#;
        let (setup, cx) = open_counter(&data_mod_that_runs(code), cx);
        click_add(cx);
        let expected = serde_json::json!([
            2,
            true,
            "changed",
            null,
            true,
            null,
            "c",
            0,
            36,
            ["c"],
            ["changed", "c"]
        ]);
        assert_eq!(last_seen(&setup, cx)[1], expected);
    }

    #[gpui::test]
    fn an_item_that_makes_no_sense_is_refused(cx: &mut TestAppContext) {
        let code = r#"
            const gone = await saveItem({});
            await deleteItem(gone.id);
            said = [
              await fails(() => saveItem("text")),
              await fails(() => saveItem({ id: null })),
              await fails(() => saveItem({ id: "7" })),
              await fails(() => saveItem([{ title: "a" }, gone])),
              await fails(() => getItem("7")),
              await fails(() => getItem(undefined)),
              await fails(() => deleteItem(7)),
              (await getAllItems()).length,
              await fails(() => getAllItems({ newest: 0 })),
              await fails(() => getAllItems({ newest: 2.5 })),
              await fails(() => getAllItems({ newst: 2 })),
              await fails(() => getAllItems({ newest: 10001 })),
            ];"#;
        let (setup, cx) = open_counter(&data_mod_that_runs(code), cx);
        click_add(cx);
        let said = last_seen(&setup, cx)[1].clone();
        for (index, expected) in [
            "must be an object",
            "leave `id` out for a new item",
            "the GUID that saveItem() returned",
            "has no item with the ID",
            "the GUID that saveItem() returned",
            "the `id` of an item is text",
            "the `id` of an item is text",
        ]
        .iter()
        .enumerate()
        {
            let error = said[index].as_str().unwrap();
            assert!(error.contains(expected), "{index}: {error}");
        }
        assert_eq!(said[7], 0);
        for (index, expected) in [
            "a whole number from 1 to 10000, but got 0",
            "but got 2.5",
            "takes only { newest }, but got `newst`",
            "only 10000",
        ]
        .iter()
        .enumerate()
        {
            let error = said[8 + index].as_str().unwrap();
            assert!(error.contains(expected), "{index}: {error}");
        }
    }

    #[gpui::test]
    fn only_actions_can_save(cx: &mut TestAppContext) {
        // Otherwise saving in a query would run it again, forever.
        let data_mod = r#"import { saveItem, getAllItems, deleteItem } from "core/data";
const errors = [];
const note = (name) => (error) => { errors.push(`${name}: ${error.message}`); };
let late;
export default {
  queries: {
    async count() {
      try { await saveItem({}); } catch (error) { note("at once")(error); }
      const { length } = await getAllItems();
      try { await saveItem({}); } catch (error) { note("later")(error); }
      try { await deleteItem([]); } catch (error) { note("delete")(error); }
      return [length, errors];
    },
  },
  actions: {
    add() { late = getAllItems().then(() => getAllItems()).then(() => saveItem({})).catch(note("too late")); },
  },
};"#;
        let (setup, cx) = open_counter(data_mod, cx);
        let seen = last_seen(&setup, cx)[1].clone();
        assert_eq!(seen[0], 0);
        for (index, expected) in ["at once: ", "later: ", "delete: "].iter().enumerate() {
            let error = seen[1][index].as_str().unwrap();
            assert!(error.starts_with(expected), "{error}");
            assert!(error.contains("action"), "{error}");
        }
        click_add(cx);
        click_add(cx);
        let seen = last_seen(&setup, cx)[1].clone();
        assert_eq!(seen[0], 0);
        let errors = seen[1].as_array().unwrap().iter();
        let mut late = errors.filter(|error| error.as_str().unwrap().starts_with("too late"));
        assert!(
            late.next()
                .unwrap()
                .as_str()
                .unwrap()
                .contains("until an action or event has finished")
        );
    }

    #[gpui::test]
    fn two_actions_at_once_both_count(cx: &mut TestAppContext) {
        let data_mod = r#"import { saveItem, getAllItems } from "core/data";
export default {
  queries: { count: async () => (await getAllItems())[0]?.count ?? 0 },
  actions: {
    async add({ amount }) {
      const [saved = { count: 0 }] = await getAllItems();
      await saveItem({ ...saved, count: saved.count + amount });
    },
  },
};"#;
        let (setup, cx) = open_with_data_mod(
            data_mod,
            r#"this.count = readFromDataMod("numbers", "count").data;"#,
            r#"if (this.count) report(this.count);
               else for (let i = 0; i < 20; i++) runAction("numbers.add", { amount: 1 });"#,
            cx,
        );
        click_panel(50., cx);
        assert_eq!(
            setup.click_at_and_get_report(50., cx),
            serde_json::json!(20)
        );
    }

    #[gpui::test]
    fn a_new_field_does_not_break_old_bookmarks(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open_bookmarks_example(|_| {}, &mut first);
        click_in(LEFT, 60., 20., window);
        let file = "setup/configs/test/mods/bookmarks/main.js";
        let code = setup.folder.read(file);
        let code = code
            .replace("{ title: bookmark.url, ...", r#"{ colour: "none", title: bookmark.url, ..."#)
            .replace("saveItem({ url, title })", r#"saveItem({ url, title, colour: "red" })"#)
            .replace("return bookmarks.map(", "const all = bookmarks.map(")
            .replace("...bookmark }));", "...bookmark }));\n  console.log(all.map((one) => one.colour).join());\n  return all;");
        setup.folder.write(file, &code);
        let (setup, cx) = open_again(setup, cx);
        click_in(LEFT, 60., 20., cx);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 0, "{text}");
        assert!(text.contains("bookmarks info: none,red"), "{text}");
    }

    #[gpui::test]
    fn data_that_was_damaged_is_told_in_the_window(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        folder.write("data/core.db", "nonsense that isn't a database at all");
        write_mod_of_kind(
            &folder,
            "data",
            "numbers",
            r#"import { getAllItems } from "core/data";
               getAllItems();
               export default {};"#,
        );
        let (setup, cx) = open_in(folder, cx);
        assert!(cx.debug_bounds("storage-problems").is_some());
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(
            text.contains(". There was no backup, so it starts empty"),
            "{text}"
        );
    }

    /// Reports the tabs, as mods see them, when the panel is clicked. They are in
    /// the order they were opened, and the first is the one on screen.
    const REPORT_TABS: &str = r#"
        const shown = core.getShownTab();
        const address = "data:," + JSON.stringify([shown, ...core.getOpenTabs()]);
        if (shown) core.navigateTab(shown.id, address);"#;

    fn read_tabs(setup: &Setup, cx: &mut VisualTestContext) -> Vec<serde_json::Value> {
        click_panel(700., cx);
        let pages = setup.web.open_tabs();
        let calls = pages.iter().flat_map(|tab| setup.web.calls(*tab));
        let mut reports = calls.filter_map(|call| {
            let report = call.strip_prefix("load data:,")?;
            Some(serde_json::from_str(report).unwrap())
        });
        reports.next_back().unwrap()
    }

    #[gpui::test]
    fn tabs_come_back_after_a_forced_quit(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open(Some(&test_mod("", REPORT_TABS)), &mut first);
        press_keys("cmd-n cmd-n", window);
        let tabs = setup.web.open_tabs();
        for (tab, title) in tabs.iter().zip(["one", "two", "three"]) {
            setup.web.set_title(*tab, title, window);
        }
        press_keys("ctrl-shift-tab", window);
        wait_until_saves_are_noticed(window);
        let before = read_tabs(&setup, window);
        assert_eq!(before[0]["title"], "two");

        // Nothing is told that the first browser ends.
        let (setup, cx) = open_again(setup, cx);
        // Only the one on screen loads.
        assert_eq!(setup.web.open_tabs(), [tabs[1]]);
        assert_eq!(setup.web.calls(tabs[1]), ["load https://example.com/"]);
        setup.web.set_title(tabs[1], "two", cx);
        let mut after = read_tabs(&setup, cx);
        assert_eq!(after[0], after[2]);
        assert_eq!(after.len(), 4);
        for (index, live) in [(1, "none"), (2, "ready"), (3, "none")] {
            assert_eq!(after[index]["live"], live);
            after[index]["live"] = "ready".into();
            for (name, value) in before[index].as_object().unwrap() {
                // The one on screen appeared again just now.
                if name != "lastViewedAt" || index != 2 {
                    assert_eq!(&after[index][name], value, "{name}");
                }
            }
        }

        // The others load when they are shown.
        press_keys("ctrl-tab", cx);
        assert_eq!(setup.web.open_tabs(), [tabs[1], tabs[2]]);
        // Closing that one shows the one before, and nothing is left of it.
        press_keys("cmd-w", cx);
        assert_eq!(setup.web.open_tabs(), [tabs[1]]);
        wait_until_saves_are_noticed(cx);
        assert_eq!(setup.storage.load_tabs().unwrap().tabs.len(), 2);
    }

    #[gpui::test]
    fn a_tab_that_was_closed_shows_one_that_has_not_loaded_yet(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open(None, &mut first);
        press_keys("cmd-n", window);
        wait_until_saves_are_noticed(window);
        let tabs = setup.web.open_tabs();
        let (setup, cx) = open_again(setup, cx);
        press_keys("cmd-w", cx);
        assert_eq!(setup.web.open_tabs(), [tabs[0]]);
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[0]));

        // Without any tab, there is a start page again.
        press_keys("cmd-w", cx);
        wait_until_saves_are_noticed(cx);
        assert!(setup.web.open_tabs().is_empty());
        let mut cx = cx.new_app();
        let (setup, _) = open_again(setup, &mut cx);
        assert_eq!(setup.web.open_tabs().len(), 1);
        assert!(!tabs.contains(&setup.web.open_tabs()[0]));
    }

    #[gpui::test]
    fn mods_can_change_tabs_that_have_not_loaded_yet(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open(None, &mut first);
        press_keys("cmd-n cmd-n cmd-n", window);
        wait_until_saves_are_noticed(window);
        let tabs = setup.web.open_tabs();
        let code = test_mod(
            "",
            r#"const [navigated, reloaded, closed] = core.getOpenTabs();
               core.navigateTab(navigated.id, "https://elsewhere.example/");
               core.reloadTab(reloaded.id);
               core.goBackInTab(closed.id);
               core.closeTab(closed.id);"#,
        );
        setup.write_mod("vertical-tabs", &code);
        let (setup, cx) = open_again(setup, cx);
        click_panel(100., cx);
        assert_eq!(setup.web.open_tabs(), [tabs[3], tabs[0], tabs[1]]);
        assert_eq!(
            setup.web.calls(tabs[0]),
            ["load https://elsewhere.example/"]
        );
        assert_eq!(setup.web.calls(tabs[1]), ["load https://example.com/"]);
        assert_eq!(setup.find_shown_tab(cx), Some(tabs[3]));
    }

    #[gpui::test]
    fn a_saved_title_stays_until_the_page_has_one(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open(Some(&test_mod("", REPORT_TABS)), &mut first);
        let tab = setup.web.open_tabs()[0];
        setup.web.set_title(tab, "saved", window);
        wait_until_saves_are_noticed(window);

        let (web, page_events) = FakeWeb::new();
        web.pages_keep_loading.set(true);
        let (setup, cx) = open_with_web(
            setup.folder,
            web,
            page_events,
            setup.storage,
            unbounded().1,
            cx,
        );
        let shown = |setup: &Setup, cx: &mut VisualTestContext| {
            let tab = read_tabs(setup, cx).remove(0);
            (tab["title"].clone(), tab["live"].clone())
        };
        assert_eq!(shown(&setup, cx), ("saved".into(), "loading".into()));
        setup.web.send(PageEvent::Changed(tab), cx);
        assert_eq!(shown(&setup, cx), ("saved".into(), "loading".into()));
        // Also one without a title.
        setup.web.set_title(tab, "", cx);
        assert_eq!(shown(&setup, cx), ("".into(), "ready".into()));
    }

    #[gpui::test]
    fn pages_are_told_the_theme_at_the_start(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, _) = open(None, &mut first);
        // An engine that thinks pages are dark, while macOS and the theme are light.
        let (web, page_events) = FakeWeb::new();
        web.is_dark.set(true);
        let (setup, _) = open_with_web(
            setup.folder,
            web,
            page_events,
            setup.storage,
            unbounded().1,
            cx,
        );
        assert!(!setup.web.is_dark.get());
    }

    #[gpui::test]
    fn saved_tabs_that_can_not_be_read_are_never_replaced(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        // A file is where the folder should be.
        folder.write("data", "");
        let (setup, cx) = open_in(folder, cx);
        assert!(cx.debug_bounds("storage-problems").is_some());
        press_keys("cmd-n", cx);
        wait_until_saves_are_noticed(cx);
        assert_eq!(setup.web.open_tabs().len(), 2);
        let (text, exit_code) = setup.ask_for_problems(cx);
        assert_eq!(exit_code, 1);
        assert!(
            text.contains("tabs that you open now are not saved"),
            "{text}"
        );
        assert_eq!(text.matches("not saved").count(), 1, "{text}");
    }

    #[gpui::test]
    fn the_window_says_that_tabs_are_not_saved_until_they_are(cx: &mut TestAppContext) {
        let (setup, cx) = open(None, cx);
        wait_until_saves_are_noticed(cx);
        setup.storage.fail_every_change(true);
        press_keys("cmd-n", cx);
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds("storage-problems").is_some());
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("Could not save your tabs: "), "{text}");

        setup.storage.fail_every_change(false);
        press_keys("cmd-n", cx);
        wait_until_saves_are_noticed(cx);
        assert!(cx.debug_bounds("storage-problems").is_none());
        assert_eq!(setup.storage.load_tabs().unwrap().tabs.len(), 3);
    }

    #[gpui::test]
    fn a_browser_of_a_test_writes_nothing_after_its_folder_is_deleted(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open(None, &mut first);
        press_keys("cmd-n", window);
        let folder = setup.folder.path().to_path_buf();
        drop(setup);
        // Time goes on for every browser of a test.
        let (_setup, cx) = open(None, cx);
        wait_until_saves_are_noticed(cx);
        assert!(!folder.exists());
    }

    #[gpui::test]
    fn quitting_saves_what_changed_just_before(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open(None, &mut first);
        wait_until_saves_are_noticed(window);
        press_keys("cmd-n", window);
        assert_eq!(setup.storage.load_tabs().unwrap().tabs.len(), 1);
        first.quit();
        assert_eq!(setup.storage.load_tabs().unwrap().tabs.len(), 2);
    }

    /// A view that shows the list of `tab-organizer` in one line, from left to right.
    /// It does `work` when its left half is clicked, and reports the list when its
    /// right half is. Tabs are numbers, in the order they were opened. `*` is a favorite, `^` is
    /// pinned, and a pin whose tab closed is `~`. A folder in Pinned is `^name/`.
    fn horizontal_tabs(work: &str) -> String {
        format!(
            r#"import {{ View, div }} from "gpui-kit";
import {{ h_flex }} from "gpui-base";
import {{ getOpenTabs, getShownTab, navigateTab, closeTab, openTab }} from "core/tabs";
import {{ runAction }} from "core/actions";
import {{ readFromDataMod }} from "core/data";
const act = (action, options) => runAction(`tab-organizer.${{action}}`, options);
export default class HorizontalTabs extends View {{
  render() {{
    const tabs = getOpenTabs().map((tab) => tab.id);
    const {{ data }} = readFromDataMod("tab-organizer", "items");
    const items = data ?? [];
    const folders = Object.fromEntries(items.filter((item) => item.type === "folder").map((item) => [item.id, item.name]));
    const mark = (item) => ({{ favorites: "*", pinned: "^", normal: "" }})[item.section];
    const describe = (item) => item.type === "folder" ? `${{mark(item)}}${{item.name}}/`
      : `${{item.folder ? "" : mark(item)}}${{item.folder ? `${{folders[item.folder]}}/` : ""}}${{item.isOpen ? tabs.indexOf(item.id) : "~"}}`;
    const list = items.map(describe).join(" ");
    return h_flex().size_full()
      .child(div().id("work").flex_1().h_full().on_click((event, cx) => {{
        cx.spawn(async (cx) => {{
          const idOf = (name) => items.find((item) => item.name === name)?.id;
          {work}
        }});
      }}))
      .child(div().id("report").flex_1().h_full().on_click(() =>
        navigateTab(getShownTab().id, "data:," + JSON.stringify(list))));
  }}
}}"#
        )
    }

    /// Opens four tabs, with the usual `vertical-tabs` on the left and
    /// [`horizontal_tabs`] above the page.
    fn open_both_views(cx: &mut TestAppContext) -> (Setup, &mut VisualTestContext) {
        let layout = r#"{ "row": [
            { "mod": "vertical-tabs", "size": 240 },
            { "column": [{ "mod": "horizontal", "size": 40 }, { "pages": true }] }
        ] }"#;
        let (setup, cx) = open_with(Some(layout), &[("horizontal", &horizontal_tabs(""))], cx);
        press_keys("cmd-n cmd-n cmd-n", cx);
        (setup, cx)
    }

    /// What the horizontal view shows.
    fn arrangement(setup: &Setup, cx: &mut VisualTestContext) -> String {
        let panel = bounds_of("panel horizontal", cx);
        click(panel.center() + point(px(50.), px(0.)), cx);
        let shown = setup.find_shown_tab(cx).unwrap();
        let calls = setup.web.calls(shown);
        let mut reports = calls.iter().rev();
        let report = reports.find_map(|call| call.strip_prefix("load data:,"));
        let report = report.unwrap_or_else(|| panic!("{:?}", setup.problems));
        serde_json::from_str(report).unwrap()
    }

    /// Runs `work` in the horizontal view, and returns what it shows then.
    fn rearrange(work: &str, setup: &Setup, cx: &mut VisualTestContext) -> String {
        setup.write_mod("horizontal", &horizontal_tabs(work));
        wait_until_saves_are_noticed(cx);
        let panel = bounds_of("panel horizontal", cx);
        click(panel.center() - point(px(50.), px(0.)), cx);
        arrangement(setup, cx)
    }

    #[gpui::test]
    fn the_tab_organizer_keeps_order_folders_and_pins(cx: &mut TestAppContext) {
        let mut first = cx.new_app();
        let (setup, window) = open_both_views(&mut first);
        assert_eq!(arrangement(&setup, window), "0 1 2 3");
        for (work, expected) in [
            (
                r#"await act("move", { id: tabs[3], after: tabs[0] });"#,
                "0 3 1 2",
            ),
            (r#"await act("move", { id: tabs[2] });"#, "2 0 3 1"),
            (
                r#"await act("createFolder", { name: " Work " });"#,
                "Work/ 2 0 3 1",
            ),
            // Both at once. Neither may undo the other.
            (
                r#"await Promise.all([0, 1].map((tab) => act("move", { id: tabs[tab], folder: idOf("Work") })));"#,
                "Work/ Work/1 Work/0 2 3",
            ),
            (
                r#"await act("move", { id: tabs[2], after: tabs[1], folder: idOf("Work") });"#,
                "Work/ Work/1 Work/2 Work/0 3",
            ),
            (
                r#"await act("move", { id: idOf("Work"), after: tabs[3] });"#,
                "3 Work/ Work/1 Work/2 Work/0",
            ),
            (
                r#"await act("setSection", { id: tabs[2], section: "favorites" });"#,
                "*2 3 Work/ Work/1 Work/0",
            ),
            (
                r#"await act("setSection", { id: tabs[0], section: "favorites" });"#,
                "*2 *0 3 Work/ Work/1",
            ),
            // Pinned ones stay first, and others stay behind them.
            (
                r#"await act("move", { id: tabs[2], after: tabs[3] });"#,
                "*0 *2 3 Work/ Work/1",
            ),
            (
                r#"await act("move", { id: tabs[3], after: tabs[0] });"#,
                "*0 *2 3 Work/ Work/1",
            ),
            (
                r#"await act("move", { id: tabs[2], folder: idOf("Work") });"#,
                "*0 3 Work/ Work/2 Work/1",
            ),
            (
                r#"await act("setSection", { id: tabs[0], section: "normal" });"#,
                "0 3 Work/ Work/2 Work/1",
            ),
            (
                r#"await act("renameFolder", { id: idOf("Work"), name: "Home" });"#,
                "0 3 Home/ Home/2 Home/1",
            ),
            // What has gone does nothing.
            (
                r#"const gone = "01a26ee6-8ca9-7398-bac9-1dcc54545f92";
                   await act("move", { id: gone }); await act("move", { id: tabs[0], folder: gone });
                   await act("removeFolder", { id: gone }); await act("renameFolder", { id: gone, name: "a" });
                   await act("setSection", { id: gone, section: "pinned" });
                   await act("showPin", { id: gone }); await act("goBackToPinnedPage", { id: gone });
                   await act("replacePinnedPageWithCurrent", { id: gone }); await act("forgetTab", { id: gone });
                   await act("renameTab", { id: gone, name: "a" });"#,
                "0 3 Home/ Home/2 Home/1",
            ),
        ] {
            assert_eq!(rearrange(work, &setup, window), expected, "{work}");
            assert!(setup.take_problems().is_empty(), "{work}");
        }
        wait_until_saves_are_noticed(window);

        let (setup, cx) = open_again(setup, cx);
        assert_eq!(arrangement(&setup, cx), "0 3 Home/ Home/2 Home/1");
        // A new tab goes at the end, and one that was closed leaves no hole.
        press_keys("cmd-n", cx);
        let closed = rearrange("closeTab(tabs[2]);", &setup, cx);
        assert_eq!(closed, "0 2 Home/ Home/1 3");
        // The tabs in a folder stay when it goes.
        let removed = rearrange(
            r#"await act("removeFolder", { id: idOf("Home") });"#,
            &setup,
            cx,
        );
        assert_eq!(removed, "0 2 1 3");
        let nested =
            r#"await act("createFolder", { name: "A" }); await act("createFolder", { name: "" });"#;
        assert_eq!(rearrange(nested, &setup, cx), "Folder/ A/ 0 2 1 3");
        assert_eq!(setup.ask_for_problems(cx).1, 0);
        rearrange(
            r#"await act("move", { id: idOf("A"), folder: idOf("Folder") });"#,
            &setup,
            cx,
        );
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("a folder can't go in a folder"), "{text}");
    }

    /// The tabs in the usual `vertical-tabs`, from the top, without folders or pins.
    fn read_rows(setup: &Setup, cx: &mut VisualTestContext) -> Vec<usize> {
        let mut all = setup.web.open_tabs();
        // Their IDs start with the time they were made.
        all.sort_by_key(|tab| tab.uuid());
        let rows = 0..all.len();
        rows.map(|row| {
            click_panel(middle_of_row(row), cx);
            let shown = setup.find_shown_tab(cx).unwrap();
            all.iter().position(|tab| *tab == shown).unwrap()
        })
        .collect()
    }

    /// Up or down the list of tabs.
    fn drag(from: f32, to: f32, cx: &mut VisualTestContext) {
        drag_to(point(px(60.), px(from)), point(px(60.), px(to)), cx);
    }

    pub(super) fn drag_to(from: Point<Pixels>, to: Point<Pixels>, cx: &mut VisualTestContext) {
        let (none, left) = (Modifiers::default(), MouseButton::Left);
        cx.simulate_mouse_move(from, None, none);
        cx.simulate_mouse_down(from, left, none);
        for at in [from, from + (to - from) / 2., to] {
            cx.simulate_mouse_move(at, left, none);
        }
        cx.simulate_mouse_up(to, left, none);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_move_in_either_view_shows_in_both(cx: &mut TestAppContext) {
        let (setup, cx) = open_both_views(cx);
        assert_eq!(read_rows(&setup, cx), [0, 1, 2, 3]);
        let y_of = middle_of_row;
        let shown = setup.find_shown_tab(cx);
        // Onto the lower part of the third row, and the upper part of the first.
        drag(y_of(0), y_of(2) + 7., cx);
        assert_eq!(arrangement(&setup, cx), "1 2 0 3");
        drag(y_of(3), y_of(0) - 7., cx);
        assert_eq!(arrangement(&setup, cx), "3 1 2 0");
        // That wasn't a click.
        assert_eq!(setup.find_shown_tab(cx), shown);

        // Leaving the panel lets go of it.
        let at = |x, y| point(px(x), px(y));
        let (none, left) = (Modifiers::default(), MouseButton::Left);
        cx.simulate_mouse_down(at(60., y_of(0)), left, none);
        cx.simulate_mouse_move(at(60., y_of(2)), left, none);
        cx.simulate_mouse_move(at(600., 400.), left, none);
        cx.simulate_mouse_up(at(600., 400.), left, none);
        cx.simulate_mouse_move(at(60., y_of(1)), None, none);
        cx.simulate_mouse_up(at(60., y_of(1)), left, none);
        cx.run_until_parked();
        assert_eq!(arrangement(&setup, cx), "3 1 2 0");

        // The other way round.
        let moved = rearrange(r#"await act("move", { id: tabs[2] });"#, &setup, cx);
        assert_eq!(moved, "2 3 1 0");
        assert_eq!(read_rows(&setup, cx), [2, 3, 1, 0]);
        assert!(setup.take_problems().is_empty());
    }

    #[gpui::test]
    fn the_shipped_tabs_have_pins_and_folders(cx: &mut TestAppContext) {
        let (setup, cx) = open_both_views(cx);
        let shown = setup.find_shown_tab(cx);
        let click_at = |x: f32, y: f32, cx: &mut VisualTestContext| {
            click(point(px(x), px(y)), cx);
            wait_until_saves_are_noticed(cx);
        };
        let row = middle_of_row;
        let remove = 212.;

        // Pin and Unpin are in the menu. A pinned tab is a tile at the top.
        choose_in_menu(2, 60., row(2) + 18., cx);
        assert_eq!(arrangement(&setup, cx), "*2 0 1 3");
        assert_eq!(setup.find_shown_tab(cx), shown);
        choose_in_menu(2, 30., 92., cx);
        assert_eq!(arrangement(&setup, cx), "2 0 1 3");

        let bottom = cx.update(|window, _| window.viewport_size().height);
        let new_folder = f32::from(bottom) - 28.;
        click_at(28., new_folder, cx);
        // Its name can be changed at once.
        click_at(150., row(0), cx);
        press_keys("cmd-a", cx);
        cx.simulate_input("Work");
        press_keys("enter", cx);
        assert_eq!(arrangement(&setup, cx), "Work/ 2 0 1 3");
        double_click(point(px(150.), px(row(0))), cx);
        cx.simulate_input("ing");
        press_keys("escape", cx);
        assert_eq!(arrangement(&setup, cx), "Work/ 2 0 1 3");

        drag(row(4), row(0) + 2., cx);
        assert_eq!(arrangement(&setup, cx), "Work/ Work/3 2 0 1");
        drag(row(4), row(1) + 7., cx);
        assert_eq!(arrangement(&setup, cx), "Work/ Work/3 Work/1 2 0");
        // Closed, it hides its tabs, except the one on screen.
        assert_eq!(setup.find_shown_tab(cx), shown);
        click_at(60., row(0), cx);
        click_at(60., row(3), cx);
        let third = setup.find_shown_tab(cx).unwrap();
        assert_eq!(
            setup.web.calls(third)[0],
            format!("load {}", "https://duckduckgo.com/")
        );
        assert_ne!(Some(third), shown);
        click_at(60., row(0), cx);

        // As a whole, behind the last tab.
        drag(row(0), row(4) + 7., cx);
        assert_eq!(arrangement(&setup, cx), "2 0 Work/ Work/3 Work/1");
        click_at(remove, row(2), cx);
        assert_eq!(arrangement(&setup, cx), "2 0 3 1");
        assert_eq!(setup.web.open_tabs().len(), 4);
        assert_eq!(setup.ask_for_problems(cx).1, 0);
    }

    #[gpui::test]
    fn the_shipped_tabs_are_a_plain_list_without_the_tab_organizer(cx: &mut TestAppContext) {
        for (code, problems) in [
            ("queries: { items() { throw new Error('oh no'); } }", 1),
            ("queries: { items: () => new Promise(() => {}) }", 0),
        ] {
            let mut cx = cx.new_app();
            let folder = TemporaryFolder::new();
            // Shortcuts use these.
            let actions =
                "actions: { showNextTab() {}, showPreviousTab() {}, copyAddressOfTabInFront() {} }";
            let code = format!("export default {{ {code}, {actions} }};");
            write_mod_of_kind(&folder, "data", "tab-organizer", &code);
            let (setup, cx) = open_in(folder, &mut cx);
            press_keys("cmd-n cmd-n", cx);
            assert_eq!(click_every_row(&setup, cx), setup.web.open_tabs());
            let (text, exit_code) = setup.ask_for_problems(cx);
            assert_eq!(exit_code, problems, "{text}");
        }
    }

    #[gpui::test]
    fn pins_stay_when_their_tabs_close_and_folders_can_be_pinned(cx: &mut TestAppContext) {
        let (setup, cx) = open_both_views(cx);
        let closed_pin = r#"items.find((item) => item.type === "tab" && !item.isOpen).id"#;
        for (work, expected) in [
            (
                r#"await act("setSection", { id: tabs[1], section: "pinned" });"#,
                "^1 0 2 3",
            ),
            (
                r#"await act("createFolder", { name: "Work", section: "pinned" });"#,
                "^Work/ ^1 0 2 3",
            ),
            (
                r#"await act("move", { id: tabs[2], folder: idOf("Work") });"#,
                "^Work/ Work/2 ^1 0 3",
            ),
            // Pins stay, in their places. Normal tabs go.
            (
                "closeTab(tabs[2]); closeTab(tabs[1]); closeTab(tabs[3]);",
                "^Work/ Work/~ ^~ 0",
            ),
            // A normal folder keeps no closed tabs.
            (
                r#"await act("setSection", { id: idOf("Work"), section: "normal" });"#,
                "^~ Work/ 0",
            ),
            (
                &format!(r#"await act("forgetTab", {{ id: {closed_pin} }});"#),
                "Work/ 0",
            ),
            // A tab opened from a pin isn't one.
            (
                r#"await act("setSection", { id: tabs[0], section: "favorites" });
                   openTab("https://example.com/", { openerId: tabs[0] });"#,
                "*0 1 Work/",
            ),
        ] {
            assert_eq!(rearrange(work, &setup, cx), expected, "{work}");
            assert!(setup.take_problems().is_empty(), "{work}");
        }
        rearrange(
            r#"await act("setSection", { id: idOf("Work"), section: "favorites" });"#,
            &setup,
            cx,
        );
        let (text, _) = setup.ask_for_problems(cx);
        assert!(text.contains("a folder can't be a favorite"), "{text}");
    }

    #[gpui::test]
    fn places_of_closed_tabs_are_remembered_but_not_forever(cx: &mut TestAppContext) {
        let (setup, cx) = open_both_views(cx);
        rearrange(r#"await act("move", { id: tabs[3] });"#, &setup, cx);
        let closed = (0..600).map(|position| {
            let fields = serde_json::json!({
                "type": "tab", "tabId": uuid::Uuid::now_v7().to_string(), "folder": null,
                "section": "normal", "position": position,
            });
            (None, fields.as_object().unwrap().clone())
        });
        let saved = setup.storage.save_items("tab-organizer", closed.collect());
        futures::executor::block_on(saved).unwrap().unwrap();
        let moved = rearrange(r#"await act("move", { id: tabs[2] });"#, &setup, cx);
        assert_eq!(moved, "2 3 0 1");
        let left = setup.storage.get_all_items("tab-organizer", None);
        let left = futures::executor::block_on(left).unwrap().unwrap();
        assert_eq!(left.len(), 4 + 500);
    }
}
