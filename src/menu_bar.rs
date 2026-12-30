//! The menus of the app. It is the only box that sets them: the fixed items, which no mod
//! or layout can change, and those that `layout.json` adds. What an item does is up to the
//! actions box. See plans/16-installed-mods-list-plan.md#menu-items. It also lists the
//! configs, makes new ones from templates, and restarts the browser into the one you choose: see plans/22-configs-plan.md.

use crate::{
    actions::{Actions, WhyItDidNotRun},
    causes::Cause,
    layout::{MenuItem, MenuItems},
    mod_finder::{ListedConfig, ModFinder},
    mod_list_window::ShowModList,
    permissions::{HOW_TO_TURN_TERMINALS_OFF, Permissions, WHAT_ALLOWING_TERMINALS_MEANS},
    problem_list::{About, LoadResult, ProblemList},
};
use gpui::{
    Action, AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, KeyBinding, Menu,
    OsAction, PromptButton, PromptLevel, actions,
};
use gpui_base::input::{Copy, Cut, Paste, SelectAll};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

/// How many downloads run now.
pub type CountRunningDownloads = Box<dyn Fn(&App) -> usize>;
/// Makes sure that a browser with this setup folder opens once this one has quit. Whether
/// that one ignores your files comes second.
pub type OpenAgainAfterQuitting = Rc<dyn Fn(&Path, bool) -> anyhow::Result<()>>;
/// Shows the page that explains how to modify the browser.
pub type ShowModifyYourBrowserPage = Box<dyn Fn(&mut App)>;
/// Opens the page where a newer version of the browser can be downloaded, in a new tab.
pub type OpenPageToCheckForUpdates = Box<dyn Fn(&mut App)>;

/// What the fixed items need from other boxes.
pub struct WhatFixedItemsCall {
    pub count_running_downloads: CountRunningDownloads,
    pub open_again_after_quitting: OpenAgainAfterQuitting,
    pub show_modify_your_browser_page: ShowModifyYourBrowserPage,
    pub open_page_to_check_for_updates: OpenPageToCheckForUpdates,
    pub show_mod_list: ShowModList,
    /// For Allow Terminals, which only the user can choose.
    pub permissions: Entity<Permissions>,
}

actions!(
    describe_browser,
    [
        Quit,
        RestartInSafeMode,
        RestartWithYourConfig,
        /// Nothing listens to this one, and that is what makes an item grey. macOS asks
        /// whether someone does, and ignores that GPUI turned the item off.
        NotAvailable
    ]
);

/// What GPUI runs for every item of yours. It has the whole item, so that what runs is what
/// the menu showed, even if the layout was saved in between.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct RunMenuItem {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
    item: MenuItem,
}

/// Names a config in `settings.json`, and restarts the browser to use it.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct LoadConfig {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
    name: String,
    title: String,
}

/// Says what a new config from this template is, copies the template to it if you agree, and
/// restarts the browser to use that.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct CreateConfigFromTemplate {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
    name: String,
    title: String,
    description: String,
}

/// Restarts the browser as it is, to use the config that `settings.json` names now.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct RestartBrowser {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
}

/// Shows the page that explains how to modify the browser. It is a fixed item, so that
/// everyone can find it, also with a layout of their own.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct OpenModifyYourBrowserPage {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
}

/// Opens the window with the list of mods. It is a fixed item, so that no layout can put
/// something else in its place.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct ShowAllMods {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
}

/// Opens the page where a newer version can be downloaded. It is a fixed item, so that it
/// works with any config.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct CheckForUpdates {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
}

/// Takes away the permission to run terminals at once, or asks before giving it.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct AllowOrForbidTerminals {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
}

pub struct MenuBar {
    actions: Rc<Actions>,
    permissions: Entity<Permissions>,
    problems: Entity<ProblemList>,
    ignores_your_files: bool,
    items: MenuItems,
    /// The layout that they came from, for problems.
    file: Option<PathBuf>,
    /// Those that are grey now.
    unavailable: Vec<MenuItem>,
    /// Why an item failed the last time.
    failed: Vec<(MenuItem, String)>,
    /// Those in the menu Load Config. Empty until [`Self::show_configs`] is called.
    configs: Vec<ListedConfig>,
    /// Those in the menu New Config from Template. The app's files don't change while it runs.
    templates: Vec<ListedConfig>,
    count_running_downloads: CountRunningDownloads,
    open_again_after_quitting: OpenAgainAfterQuitting,
    mod_finder: ModFinder,
    /// For dialogs.
    window: AnyWindowHandle,
    _ticking: gpui::Subscription,
}

impl MenuBar {
    /// Has only the fixed items until [`Self::set_items`] is called.
    pub fn new(
        actions: Rc<Actions>,
        problems: Entity<ProblemList>,
        mod_finder: &ModFinder,
        what_fixed_items_call: WhatFixedItemsCall,
        window: AnyWindowHandle,
        cx: &mut App,
    ) -> Entity<Self> {
        let WhatFixedItemsCall {
            count_running_downloads,
            open_again_after_quitting,
            show_modify_your_browser_page,
            open_page_to_check_for_updates,
            show_mod_list,
            permissions,
        } = what_fixed_items_call;
        listen_to_fixed_items(mod_finder, &open_again_after_quitting, cx);
        let this = cx.new(|cx| Self {
            // For its tick.
            _ticking: cx.observe(&permissions, |this: &mut Self, _, cx| this.show_menus(cx)),
            permissions,
            actions,
            problems,
            ignores_your_files: mod_finder.ignores_your_files(),
            items: MenuItems::default(),
            file: None,
            unavailable: Vec::new(),
            failed: Vec::new(),
            configs: Vec::new(),
            templates: mod_finder.list_templates(),
            count_running_downloads,
            open_again_after_quitting,
            mod_finder: mod_finder.clone(),
            window,
        });
        let menu_bar = this.downgrade();
        cx.on_action(move |chosen: &RunMenuItem, cx| {
            if chosen.owner != menu_bar.entity_id() {
                return cx.propagate();
            }
            let run = |this: &mut Self, cx: &mut Context<Self>| this.run(chosen.item.clone(), cx);
            menu_bar.update(cx, run).ok();
        });
        let menu_bar = this.downgrade();
        cx.on_action(move |chosen: &LoadConfig, cx| {
            if chosen.owner != menu_bar.entity_id() {
                return cx.propagate();
            }
            let load = |this: &mut Self, cx: &mut Context<Self>| this.load_config(chosen, cx);
            menu_bar.update(cx, load).ok();
        });
        let menu_bar = this.downgrade();
        cx.on_action(move |chosen: &RestartBrowser, cx| {
            if chosen.owner != menu_bar.entity_id() {
                return cx.propagate();
            }
            menu_bar.update(cx, Self::restart_browser).ok();
        });
        let menu_bar = this.downgrade();
        cx.on_action(move |chosen: &CreateConfigFromTemplate, cx| {
            if chosen.owner != menu_bar.entity_id() {
                return cx.propagate();
            }
            let ask = |this: &mut Self, cx: &mut Context<Self>| {
                this.ask_before_creating_config_from_template(chosen, cx)
            };
            menu_bar.update(cx, ask).ok();
        });
        let menu_bar = this.entity_id();
        cx.on_action(move |chosen: &OpenModifyYourBrowserPage, cx| {
            if chosen.owner != menu_bar {
                return cx.propagate();
            }
            show_modify_your_browser_page(cx);
        });
        let menu_bar = this.entity_id();
        cx.on_action(move |chosen: &ShowAllMods, cx| {
            if chosen.owner != menu_bar {
                return cx.propagate();
            }
            show_mod_list(cx);
        });
        let menu_bar = this.downgrade();
        cx.on_action(move |chosen: &AllowOrForbidTerminals, cx| {
            if chosen.owner != menu_bar.entity_id() {
                return cx.propagate();
            }
            menu_bar.update(cx, Self::allow_or_forbid_terminals).ok();
        });
        let menu_bar = this.entity_id();
        cx.on_action(move |chosen: &CheckForUpdates, cx| {
            if chosen.owner != menu_bar {
                return cx.propagate();
            }
            open_page_to_check_for_updates(cx);
        });
        this.update(cx, |this, cx| this.show_menus(cx));
        this
    }

    /// Call this when another layout is used, once its mods run. `file` is where the items
    /// are from.
    pub fn set_items(&mut self, items: MenuItems, file: Option<PathBuf>, cx: &mut Context<Self>) {
        let are_different = self.items != items;
        self.items = items;
        self.file = file;
        self.failed.clear();
        self.use_what_makes_sense(are_different, true, cx);
    }

    /// Lists the configs there are now, with a tick at the one in use. Call this once the
    /// config in use was chosen, and whenever configs may have changed.
    pub fn show_configs(&mut self, cx: &mut Context<Self>) {
        let configs = self.mod_finder.list_configs();
        if self.configs != configs {
            self.configs = configs;
            self.show_menus(cx);
        }
    }

    fn load_config(&mut self, config: &LoadConfig, cx: &mut Context<Self>) {
        let in_use = self.mod_finder.choose_config_from_settings();
        let name = config.name.clone();
        if in_use.name == name && !in_use.runs_from_the_app {
            return self.name_config_and_restart(&name, false, cx);
        }
        let title = format!("Restart to load {}?", config.title);
        let load = move |this: &mut Self, cx: &mut Context<Self>| {
            this.name_config_and_restart(&name, true, cx);
        };
        self.ask_if_downloads_would_stop(title, load, cx);
    }

    /// Uses the config that `settings.json` names now. Keeps ignoring your files, if it does.
    fn restart_browser(&mut self, cx: &mut Context<Self>) {
        let restart_now = |this: &mut Self, cx: &mut Context<Self>| {
            let setup_folder = this.mod_finder.setup_folder();
            let ignores = this.ignores_your_files;
            restart(&this.open_again_after_quitting, setup_folder, ignores, cx);
        };
        self.ask_if_downloads_would_stop("Restart the browser?".into(), restart_now, cx);
    }

    /// Runs `restart` at once if there are no downloads, and else only if the answer is yes.
    fn ask_if_downloads_would_stop(
        &mut self,
        title: String,
        restart: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let message = match (self.count_running_downloads)(cx) {
            0 => return restart(self, cx),
            1 => "1 download will stop.".to_string(),
            running => format!("{running} downloads will stop."),
        };
        let window = self.window;
        // Later, because a menu item may be chosen while the window is busy.
        cx.spawn(async move |this, cx| {
            let buttons = [PromptButton::ok("Restart"), PromptButton::cancel("Cancel")];
            let asked = window.update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Warning, &title, Some(&message), &buttons, cx)
            });
            let Ok(answer) = asked else {
                return; // The window has closed.
            };
            if answer.await == Ok(0) {
                this.update(cx, restart).ok();
            }
        })
        .detach();
    }

    fn ask_before_creating_config_from_template(
        &mut self,
        template: &CreateConfigFromTemplate,
        cx: &mut Context<Self>,
    ) {
        let title = format!("Create a new config from {}?", template.title);
        let message = format!(
            "{}\n\nIt will be a new config, yours to change. Your other configs stay as they are. \
             The browser restarts to load it.",
            template.description
        );
        let name = template.name.clone();
        let window = self.window;
        // Later, because a menu item may be chosen while the window is busy.
        cx.spawn(async move |this, cx| {
            let buttons = [PromptButton::ok("Create"), PromptButton::cancel("Cancel")];
            let asked = window.update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Info, &title, Some(&message), &buttons, cx)
            });
            let Ok(answer) = asked else {
                return; // The window has closed.
            };
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| this.create_config_and_restart(name, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn allow_or_forbid_terminals(&mut self, cx: &mut Context<Self>) {
        let permissions = self.permissions.clone();
        if permissions.read(cx).allows_terminals() {
            let forbidden = permissions.update(cx, |permissions, cx| {
                permissions.set_allows_terminals(false, cx)
            });
            if let Err(why) = forbidden {
                self.say_why_not(
                    "Terminals are off until the browser quits",
                    &anyhow::anyhow!(why),
                    cx,
                );
            }
            return;
        }
        let window = self.window;
        cx.spawn(async move |this, cx| {
            let buttons = [PromptButton::ok("Allow"), PromptButton::cancel("Cancel")];
            let asked = window.update(cx, |_, window, cx| {
                let title = "Allow terminals?";
                let message =
                    format!("{WHAT_ALLOWING_TERMINALS_MEANS} {HOW_TO_TURN_TERMINALS_OFF}");
                window.prompt(PromptLevel::Info, title, Some(&message), &buttons, cx)
            });
            let Ok(answer) = asked else {
                return; // The window has closed.
            };
            if answer.await != Ok(0) {
                return;
            }
            this.update(cx, |this, cx| {
                let allowed = permissions.update(cx, |permissions, cx| {
                    permissions.set_allows_terminals(true, cx)
                });
                if let Err(why) = allowed {
                    this.say_why_not(
                        "Terminals are on until the browser quits",
                        &anyhow::anyhow!(why),
                        cx,
                    );
                }
            })
            .ok();
        })
        .detach();
    }

    fn create_config_and_restart(&mut self, template: String, cx: &mut Context<Self>) {
        let create = move |this: &mut Self, cx: &mut Context<Self>| match this
            .mod_finder
            .create_config_from_template(&template)
        {
            Ok(()) => this.restart_with_your_config(cx),
            Err(error) => this.say_why_not("Could not create a config", &error, cx),
        };
        self.ask_if_downloads_would_stop("Restart to load the new config?".into(), create, cx);
    }

    /// If it can't be named, nothing restarts, and a dialog says why.
    fn name_config_and_restart(&mut self, name: &str, needs_restart: bool, cx: &mut Context<Self>) {
        match self.mod_finder.name_config_in_settings(name) {
            Ok(()) if needs_restart => self.restart_with_your_config(cx),
            Ok(()) => {}
            Err(error) => self.say_why_not("Could not load this config", &error, cx),
        }
    }

    fn restart_with_your_config(&self, cx: &mut Context<Self>) {
        let setup_folder = self.mod_finder.setup_folder();
        restart(&self.open_again_after_quitting, setup_folder, false, cx);
    }

    fn say_why_not(&self, title: &'static str, error: &anyhow::Error, cx: &mut Context<Self>) {
        let error = format!("{error:#}");
        let window = self.window;
        cx.spawn(async move |_, cx| {
            let buttons = [PromptButton::ok("OK")];
            let asked = window.update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Warning, title, Some(&error), &buttons, cx)
            });
            if let Ok(answer) = asked {
                answer.await.ok();
            }
        })
        .detach();
    }

    /// Call this when mods have changed, because other actions may exist now.
    pub fn check_actions_again(&mut self, cx: &mut Context<Self>) {
        self.use_what_makes_sense(false, false, cx);
    }

    /// Replaces the menus only if they are different, because one may be open.
    fn use_what_makes_sense(
        &mut self,
        items_are_different: bool,
        is_new_version: bool,
        cx: &mut Context<Self>,
    ) {
        let mut problems = Vec::new();
        let mut unavailable = Vec::new();
        for item in self.items.tabs.iter().chain(&self.items.mods) {
            if let Err(error) = self.actions.check(&item.runs, cx) {
                let file = self
                    .file
                    .iter()
                    .map(|file| format!(" in {}", file.display()));
                let file: String = file.collect();
                problems.push(format!("Broken menu item {:?}{file}: {error}", item.title));
                unavailable.push(item.clone());
            }
        }
        let is_different = items_are_different || self.unavailable != unavailable;
        self.unavailable = unavailable;
        if is_different {
            self.show_menus(cx);
        }
        // Nobody can choose the grey ones, to find out that they work.
        let unavailable = &self.unavailable;
        self.failed.retain(|(item, _)| !unavailable.contains(item));
        let result = LoadResult {
            problems,
            is_new_version,
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Menu, result, cx);
        });
        self.tell_failures(cx);
    }

    fn show_menus(&self, cx: &mut Context<Self>) {
        let restart = match self.ignores_your_files {
            true => gpui::MenuItem::action("Restart With Your Config", RestartWithYourConfig),
            false => gpui::MenuItem::action("Restart in Safe Mode", RestartInSafeMode),
        };
        let owner = cx.entity_id();
        let mut mods = vec![
            gpui::MenuItem::action("Modify Your Browser…", OpenModifyYourBrowserPage { owner }),
            gpui::MenuItem::action("Show All Mods…", ShowAllMods { owner }),
            gpui::MenuItem::separator(),
        ];
        if !self.items.mods.is_empty() {
            mods.extend(self.describe_items(&self.items.mods, cx));
            mods.push(gpui::MenuItem::separator());
        }
        if !self.configs.is_empty() {
            let configs = Menu::new("Load Config").items(self.describe_configs(cx));
            mods.push(gpui::MenuItem::submenu(configs));
        }
        let templates = Menu::new("New Config from Template").items(self.describe_templates(cx));
        mods.push(gpui::MenuItem::submenu(templates));
        mods.push(gpui::MenuItem::separator());
        mods.push(gpui::MenuItem::action(
            "Restart Browser",
            RestartBrowser { owner },
        ));
        mods.push(restart);
        let tabs = self.describe_items(&self.items.tabs, cx);
        let mut menus = vec![
            describe_menu_of_the_app_with_check_for_updates(
                owner,
                self.permissions.read(cx).allows_terminals(),
            ),
            // macOS sends these to whatever has focus, including the page.
            Menu::new("Edit").items([
                gpui::MenuItem::os_action("Cut", Cut, OsAction::Cut),
                gpui::MenuItem::os_action("Copy", Copy, OsAction::Copy),
                gpui::MenuItem::os_action("Paste", Paste, OsAction::Paste),
                gpui::MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            ]),
        ];
        if !tabs.is_empty() {
            menus.push(Menu::new("Tabs").items(tabs));
        }
        menus.push(Menu::new("Mods").items(mods));
        cx.set_menus(menus);
    }

    fn describe_configs(&self, cx: &Context<Self>) -> Vec<gpui::MenuItem> {
        let in_use = self.mod_finder.choose_config_from_settings();
        let describe = |config: &ListedConfig| {
            let mut same_title = self.configs.iter().filter(|it| it.title == config.title);
            let title = match same_title.nth(1) {
                // Such as a copy that nobody has given a name of its own yet.
                Some(_) => format!("{} ({})", config.title, config.name),
                None => config.title.clone(),
            };
            let load = LoadConfig {
                owner: cx.entity_id(),
                name: config.name.clone(),
                title: title.clone(),
            };
            let is_in_use = config.name == in_use.name && !in_use.runs_from_the_app;
            gpui::MenuItem::action(title, load).checked(is_in_use)
        };
        self.configs.iter().map(describe).collect()
    }

    fn describe_templates(&self, cx: &Context<Self>) -> Vec<gpui::MenuItem> {
        let describe = |template: &ListedConfig| {
            let create = CreateConfigFromTemplate {
                owner: cx.entity_id(),
                name: template.name.clone(),
                title: template.title.clone(),
                description: template.description.clone(),
            };
            gpui::MenuItem::action(format!("{}…", template.title), create)
        };
        self.templates.iter().map(describe).collect()
    }

    fn describe_items(&self, items: &[MenuItem], cx: &Context<Self>) -> Vec<gpui::MenuItem> {
        let describe = |item: &MenuItem| match self.unavailable.contains(item) {
            true => gpui::MenuItem::action(item.title.clone(), NotAvailable).disabled(true),
            false => {
                let run = RunMenuItem {
                    owner: cx.entity_id(),
                    item: item.clone(),
                };
                gpui::MenuItem::action(item.title.clone(), run)
            }
        };
        items.iter().map(describe).collect()
    }

    fn run(&mut self, item: MenuItem, cx: &mut Context<Self>) {
        let outcome = self
            .actions
            .run_action(item.runs.clone(), Cause::browser(), cx);
        cx.spawn(async move |this, cx| {
            let outcome = outcome.await;
            let note =
                |this: &mut Self, cx: &mut Context<Self>| this.note_outcome(item, outcome, cx);
            this.update(cx, note).ok();
        })
        .detach();
    }

    fn note_outcome(
        &mut self,
        item: MenuItem,
        outcome: Result<Value, WhyItDidNotRun>,
        cx: &mut Context<Self>,
    ) {
        self.failed.retain(|(failed, _)| *failed != item);
        let is_there = self.items.tabs.contains(&item) || self.items.mods.contains(&item);
        if let Err(error) = outcome
            && is_there
        {
            self.failed.push((item, error.to_string()));
        }
        self.tell_failures(cx);
    }

    fn tell_failures(&self, cx: &mut Context<Self>) {
        let failed = self.failed.iter();
        let failed = failed
            .map(|(item, error)| format!("Menu item {:?} failed: {error}", item.title))
            .collect();
        self.problems.update(cx, |problems, cx| {
            problems.set_current_problems(About::Menu, failed, cx);
        });
    }
}

/// Quits, and opens the browser again with the same setup folder. Every start chooses the
/// config afresh.
fn restart(
    open_again_after_quitting: &OpenAgainAfterQuitting,
    setup_folder: &Path,
    in_safe_mode: bool,
    cx: &mut App,
) {
    match open_again_after_quitting(setup_folder, in_safe_mode) {
        Ok(()) => cx.quit(),
        Err(error) => eprintln!("{error:#}"),
    }
}

/// For a window without a browser in it. [`MenuBar::new`] replaces it.
pub fn show_only_quit(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    cx.set_menus([describe_menu_of_the_app()]);
}

fn describe_menu_of_the_app() -> Menu {
    Menu::new("Describe").items([gpui::MenuItem::action("Quit Describe", Quit)])
}

/// Once there is a browser, it can open the page in a tab. Allow Terminals is here, where no
/// mod or layout can change it, with a tick while they are allowed.
fn describe_menu_of_the_app_with_check_for_updates(
    owner: EntityId,
    allows_terminals: bool,
) -> Menu {
    let allow_terminals =
        gpui::MenuItem::action("Allow Terminals", AllowOrForbidTerminals { owner });
    Menu::new("Describe").items([
        gpui::MenuItem::action("Check for Updates…", CheckForUpdates { owner }),
        gpui::MenuItem::separator(),
        allow_terminals.checked(allows_terminals),
        gpui::MenuItem::separator(),
        gpui::MenuItem::action("Quit Describe", Quit),
    ])
}

/// In the menu bar, because no mod can break that.
fn listen_to_fixed_items(
    mod_finder: &ModFinder,
    open_again_after_quitting: &OpenAgainAfterQuitting,
    cx: &mut App,
) {
    let restart_here = |in_safe_mode: bool| {
        let setup_folder = mod_finder.setup_folder().to_path_buf();
        let open_again = open_again_after_quitting.clone();
        move |cx: &mut App| restart(&open_again, &setup_folder, in_safe_mode, cx)
    };
    let (in_safe_mode, with_your_config) = (restart_here(true), restart_here(false));
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(move |_: &RestartInSafeMode, cx| in_safe_mode(cx));
    cx.on_action(move |_: &RestartWithYourConfig, cx| with_your_config(cx));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("cmd-a", SelectAll, None),
    ]);
}
