//! The menus of the app. It is the only box that sets them: the fixed items, which no mod
//! or layout can change, and those that `layout.json` adds. What an item does is up to the
//! actions box. See docs/16-installed-mods-list-plan.md#menu-items. It also restarts the
//! browser into another config, when `settings.json` names one: see docs/22-configs-plan.md.

use crate::{
    actions::{Actions, WhyItDidNotRun},
    causes::Cause,
    layout::{MenuItem, MenuItems},
    mod_finder::ModFinder,
    problem_list::{About, LoadResult, ProblemList},
    restart::open_again_after_quitting,
};
use gpui::{
    Action, AnyWindowHandle, App, AppContext as _, Context, Entity, EntityId, KeyBinding, Menu,
    OsAction, PromptButton, PromptLevel, actions,
};
use gpui_base::input::{Copy, Cut, Paste, SelectAll};
use serde_json::Value;
use std::{path::PathBuf, rc::Rc};

/// How many downloads run now.
pub type CountRunningDownloads = Box<dyn Fn(&App) -> usize>;

actions!(
    change_browse,
    [
        Quit,
        RestartWithoutYourMods,
        RestartWithYourMods,
        /// Nothing listens to this one, and that is what makes an item grey. macOS asks
        /// whether someone does, and ignores that GPUI turned the item off.
        NotAvailable
    ]
);

/// What GPUI runs for every item of yours. It has the whole item, so that what runs is what
/// the menu showed, even if the layout was saved in between.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = change_browse, no_json)]
struct RunMenuItem {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
    item: MenuItem,
}

/// Restarts the browser, so that it uses the config that `settings.json` names now.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = change_browse, no_json)]
struct RestartToUseConfig {
    /// The [`MenuBar`] it belongs to.
    owner: EntityId,
}

pub struct MenuBar {
    actions: Rc<Actions>,
    problems: Entity<ProblemList>,
    ignores_your_files: bool,
    items: MenuItems,
    /// The layout that they came from, for problems.
    file: Option<PathBuf>,
    /// Those that are grey now.
    unavailable: Vec<MenuItem>,
    /// Why an item failed the last time.
    failed: Vec<(MenuItem, String)>,
    /// What the config is called that `settings.json` names now, if it isn't the one in use.
    config_to_restart_into: Option<String>,
    count_running_downloads: CountRunningDownloads,
    setup_folder: PathBuf,
    /// For the question about downloads.
    window: AnyWindowHandle,
}

impl MenuBar {
    /// Has only the fixed items until [`Self::set_items`] is called.
    pub fn new(
        actions: Rc<Actions>,
        problems: Entity<ProblemList>,
        mod_finder: &ModFinder,
        count_running_downloads: CountRunningDownloads,
        window: AnyWindowHandle,
        cx: &mut App,
    ) -> Entity<Self> {
        listen_to_fixed_items(mod_finder, cx);
        let this = cx.new(|_| Self {
            actions,
            problems,
            ignores_your_files: mod_finder.ignores_your_files(),
            items: MenuItems::default(),
            file: None,
            unavailable: Vec::new(),
            failed: Vec::new(),
            config_to_restart_into: None,
            count_running_downloads,
            setup_folder: mod_finder.setup_folder().to_path_buf(),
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
        cx.on_action(move |chosen: &RestartToUseConfig, cx| {
            if chosen.owner != menu_bar.entity_id() {
                return cx.propagate();
            }
            menu_bar.update(cx, Self::restart_to_use_config).ok();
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

    /// Offers to restart into this config, which `settings.json` names now, or offers nothing.
    /// `config` is what it is called.
    pub fn offer_restart_into(&mut self, config: Option<String>, cx: &mut Context<Self>) {
        if self.config_to_restart_into != config {
            self.config_to_restart_into = config;
            self.show_menus(cx);
        }
    }

    /// Asks first if downloads would stop.
    fn restart_to_use_config(&mut self, cx: &mut Context<Self>) {
        let Some(config) = self.config_to_restart_into.clone() else {
            return;
        };
        let setup_folder = self.setup_folder.clone();
        let running = (self.count_running_downloads)(cx);
        if running == 0 {
            return restart(&setup_folder, false, cx);
        }
        let message = match running {
            1 => "1 download will stop.".to_string(),
            running => format!("{running} downloads will stop."),
        };
        let title = format!("Restart to use {config}?");
        let window = self.window;
        // Later, because a menu item may be chosen while the window is busy.
        cx.spawn(async move |_, cx| {
            let buttons = [PromptButton::ok("Restart"), PromptButton::cancel("Cancel")];
            let asked = window.update(cx, |_, window, cx| {
                window.prompt(PromptLevel::Warning, &title, Some(&message), &buttons, cx)
            });
            let Ok(answer) = asked else {
                return; // The window has closed.
            };
            if answer.await == Ok(0) {
                cx.update(|cx| restart(&setup_folder, false, cx));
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
            true => gpui::MenuItem::action("Restart With Your Mods", RestartWithYourMods),
            false => gpui::MenuItem::action("Restart Without Your Mods", RestartWithoutYourMods),
        };
        let mut mods = self.describe_items(&self.items.mods, cx);
        if !mods.is_empty() {
            mods.push(gpui::MenuItem::separator());
        }
        if let Some(config) = &self.config_to_restart_into {
            let chosen = RestartToUseConfig {
                owner: cx.entity_id(),
            };
            mods.push(gpui::MenuItem::action(
                format!("Restart to Use {config}"),
                chosen,
            ));
        }
        mods.push(restart);
        let tabs = self.describe_items(&self.items.tabs, cx);
        let mut menus = vec![
            Menu::new("change-browse").items([gpui::MenuItem::action("Quit change-browse", Quit)]),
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
fn restart(setup_folder: &std::path::Path, without_your_mods: bool, cx: &mut App) {
    match open_again_after_quitting(setup_folder, without_your_mods) {
        Ok(()) => cx.quit(),
        Err(error) => eprintln!("{error:#}"),
    }
}

/// In the menu bar, because no mod can break that.
fn listen_to_fixed_items(mod_finder: &ModFinder, cx: &mut App) {
    let setup_folder = mod_finder.setup_folder().to_path_buf();
    let setup_folder_too = setup_folder.clone();
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(move |_: &RestartWithoutYourMods, cx| restart(&setup_folder, true, cx));
    cx.on_action(move |_: &RestartWithYourMods, cx| restart(&setup_folder_too, false, cx));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("cmd-a", SelectAll, None),
    ]);
}
