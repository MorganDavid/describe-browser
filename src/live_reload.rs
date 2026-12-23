//! Chooses the config at the start, and then loads its themes, images, layout with its menu items,
//! shortcuts and mods: all of them at the start, and afterwards whatever you save. It decides when to load and in which order, and whether a mod
//! that froze gets another chance. Whether a new version is good enough to be used is
//! up to the boxes it asks.

use crate::{
    config_images::ConfigImages,
    data_mods::{DataMods, say_it_froze},
    installed_mods::InstalledMods,
    layout::{
        ChosenLayout, FloatingPanelClosed, Panel, PanelsInTabsChanged, WindowLayout, choose_layout,
    },
    menu_bar::MenuBar,
    mod_finder::{FilesSeen, FoundMod, ModFailure, ModFinder, ModKind},
    mod_runtime::{ModRuntime, SizeOfPanel},
    problem_list::{About, Freeze, LoadResult, ProblemList},
    shortcuts::Shortcuts,
    site_mods::SiteMods,
    theme::{Theme, choose_themes},
};
use anyhow::Result;
use gpui::{AnyView, AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Window};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

/// Files must look the same twice in a row before they are loaded, because
/// programs often save in several steps. So a change takes one or two of these
/// to be noticed.
pub(crate) const TIME_BETWEEN_LOOKS: Duration = Duration::from_secs(1);

/// How often a mod that froze is started again by itself, before it stays stopped.
const RESTARTS_AFTER_A_FREEZE: usize = 1;
/// A freeze longer ago than this doesn't count. Otherwise a mod that froze once a
/// day would stay stopped from the second day.
const FREEZES_COUNT_FOR: Duration = Duration::from_secs(10 * 60);

/// A mod that took too long.
pub struct FrozenMod {
    /// A panel or a data mod.
    pub about: About,
    /// Which loading of the mod it was. It may have been replaced since.
    pub version: String,
    pub problem: String,
    /// Whether it never worked, so that trying again makes no sense.
    pub while_loading: bool,
}

pub struct LiveReload {
    mod_finder: ModFinder,
    theme: Entity<Theme>,
    config_images: Entity<ConfigImages>,
    mod_runtime: Rc<ModRuntime>,
    window_layout: Entity<WindowLayout>,
    data_mods: Entity<DataMods>,
    site_mods: Entity<SiteMods>,
    installed_mods: Entity<InstalledMods>,
    shortcuts: Entity<Shortcuts>,
    menu_bar: Entity<MenuBar>,
    problems: Entity<ProblemList>,
    window: AnyWindowHandle,
    /// What the files looked like just before they were last loaded.
    loaded: RefCell<FilesSeen>,
    /// Whether the types in your setup folder are those of this browser.
    has_written_types: Cell<bool>,
    /// Not dealt with yet.
    frozen: RefCell<VecDeque<FrozenMod>>,
    /// When each mod froze lately, and was started again.
    restarts: RefCell<BTreeMap<About, Vec<Instant>>>,
    /// Where the config's copy froze too often, so the built-in one is used until it is
    /// saved.
    use_the_shipped_copy: RefCell<BTreeSet<About>>,
    /// What the config is called that the window offers to restart into, if any.
    offered_restart_into: RefCell<Option<String>>,
    /// Why a new user has no config of their own, or an old version of it.
    problem_with_config_of_a_new_user: RefCell<Option<String>>,
}

impl LiveReload {
    /// Loads everything, and then keeps watching for as long as the window is
    /// open. `data_mods_run` is called between the data mods and the views.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        mod_finder: ModFinder,
        theme: Entity<Theme>,
        config_images: Entity<ConfigImages>,
        mod_runtime: Rc<ModRuntime>,
        window_layout: Entity<WindowLayout>,
        data_mods: Entity<DataMods>,
        site_mods: Entity<SiteMods>,
        installed_mods: Entity<InstalledMods>,
        shortcuts: Entity<Shortcuts>,
        menu_bar: Entity<MenuBar>,
        problems: Entity<ProblemList>,
        data_mods_run: impl FnOnce(&mut App),
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Self> {
        let this = Rc::new(Self {
            mod_finder,
            theme,
            config_images,
            mod_runtime,
            window_layout,
            data_mods,
            site_mods,
            installed_mods,
            shortcuts,
            menu_bar,
            problems,
            window: window.window_handle(),
            loaded: RefCell::default(),
            has_written_types: Cell::default(),
            frozen: RefCell::default(),
            restarts: RefCell::default(),
            use_the_shipped_copy: RefCell::default(),
            offered_restart_into: RefCell::default(),
            problem_with_config_of_a_new_user: RefCell::default(),
        });
        let prepared = this.mod_finder.prepare_config_of_a_new_user();
        let problem = prepared.err().map(|error| format!("{error:#}"));
        this.problem_with_config_of_a_new_user.replace(problem);
        // Before anything is read, because everything is in it.
        this.mod_finder.choose_config_from_settings();
        this.write_types(cx);
        // After the types, because it compares the copies in `reference/` with the app's.
        this.report_config(cx);
        let mut seen = look_at_every_mod(&this.mod_finder, BTreeSet::new());
        this.describe_installed_mods(cx);
        // They start in the background, so the sooner the better.
        this.read_settings_of_site_mods(cx);
        for mod_id in this.mod_finder.list_mods() {
            this.load_if_site_mod(&mod_id, cx);
        }
        SiteMods::let_pages_load_when_ready(&this.site_mods, cx);
        this.load_themes(true, cx);
        this.load_images(cx);
        let layout = choose_layout(this.mod_finder.read_layout_files());
        let panels = this.window_layout.read(cx).panels_to_fill(&layout);
        let in_tabs = this.window_layout.read(cx).panels().cloned();
        let in_layout = panels.into_iter().chain(in_tabs);
        let in_layout: BTreeSet<_> = in_layout.map(|panel| panel.mod_id).collect();
        // First, so that views find them.
        for mod_id in this.mod_finder.list_mods() {
            this.load_if_data_mod(&mod_id, &in_layout, window, cx);
        }
        data_mods_run(cx);
        this.show_layout(layout, &mut seen, window, cx);
        this.loaded.replace(seen);
        this.start_mods_in_tabs(window, cx);
        // Last, because only a mod that runs says which actions it has.
        this.load_shortcuts(cx);

        let renewing = Rc::downgrade(&this);
        let renew = move |_, FloatingPanelClosed(panel): &FloatingPanelClosed, cx: &mut App| {
            let Some(this) = renewing.upgrade() else {
                return;
            };
            let panel = panel.clone();
            // Later, because its mod may have closed it. Fails only if the window has closed.
            cx.spawn(async move |cx| this.start_floating_panel_afresh(&panel, cx).ok())
                .detach();
        };
        cx.subscribe(&this.window_layout, renew).detach();

        let following = Rc::downgrade(&this);
        let follow_tabs = move |_, _: &PanelsInTabsChanged, cx: &mut App| {
            let Some(this) = following.upgrade() else {
                return;
            };
            // Fails only if the window has closed.
            this.window
                .update(cx, |_, window, cx| this.start_mods_in_tabs(window, cx))
                .ok();
            this.check_actions_again(cx);
        };
        cx.subscribe(&this.window_layout, follow_tabs).detach();

        let watching = this.clone();
        cx.spawn(async move |cx| watching.watch(cx).await).detach();
        this
    }

    fn describe_installed_mods(&self, cx: &mut App) {
        let mods = self.mod_finder.describe_installed_mods();
        self.installed_mods
            .update(cx, |installed, cx| installed.set(mods, cx));
    }

    /// So that a floating panel has nothing left in it when it opens again, and opens at
    /// once.
    fn start_floating_panel_afresh(&self, panel: &Panel, cx: &mut AsyncApp) -> Result<()> {
        // One that couldn't be loaded, or froze too often, waits until it is saved.
        if !self.mod_runtime.is_shown(&panel.id, cx) || !self.panels(cx).contains(panel) {
            return Ok(());
        }
        let copies = self.find_copies_to_try(&About::Panel(panel.id.clone()), &panel.mod_id);
        self.window.update(cx, |_, window, cx| {
            let view =
                self.mod_runtime
                    .start_mod_afresh(&panel.id, size_of(panel), copies, window, cx);
            self.window_layout
                .update(cx, |layout, cx| layout.replace_view(panel, view, cx));
        })
    }

    /// Starts those that came into a tab, and forgets those that have gone from one.
    fn start_mods_in_tabs(&self, window: &mut Window, cx: &mut App) {
        let panels = self.window_layout.read(cx).panels_in_tabs_to_fill();
        let mut seen = self.loaded.take();
        let mut views = self.start_mods_in(panels.clone(), &mut seen, window, cx);
        self.loaded.replace(seen);
        self.window_layout.update(cx, |layout, cx| {
            for panel in &panels {
                if let Some(view) = views.remove(&panel.id) {
                    layout.replace_view(panel, view, cx);
                }
            }
        });
        self.forget_panels_that_have_gone(cx);
    }

    /// Returns a view for each panel, by its ID. Notes what the files of the mods looked like
    /// before that.
    fn start_mods_in(
        &self,
        panels: Vec<Panel>,
        seen: &mut FilesSeen,
        window: &mut Window,
        cx: &mut App,
    ) -> HashMap<String, AnyView> {
        let mod_ids = panels.iter().map(|panel| panel.mod_id.clone());
        let seen_now = self.mod_finder.look_at_files(mod_ids).mods;
        // What is on screen already keeps its older note, so that it is loaded
        // again if it changed.
        for (mod_id, stamps) in seen_now {
            seen.mods.entry(mod_id).or_insert(stamps);
        }
        let start = |panel: Panel| {
            // This panel may have had a mod that froze.
            self.forget_freezes(&About::Panel(panel.id.clone()));
            let copies = self.mod_finder.find_mod_folders(&panel.mod_id);
            let size = size_of(&panel);
            let view = self
                .mod_runtime
                .start_mod(&panel.id, size, copies, window, cx);
            (panel.id, view)
        };
        panels.into_iter().map(start).collect()
    }

    /// Call this when mods may offer other actions than before.
    fn check_actions_again(&self, cx: &mut App) {
        self.shortcuts.update(cx, Shortcuts::check_actions_again);
        self.menu_bar.update(cx, MenuBar::check_actions_again);
    }

    /// Which config runs, and what is wrong with `settings.json` or the setup folder. A change
    /// of the config in `settings.json` is only used at the next start.
    fn report_config(&self, cx: &mut App) {
        let in_use = self.mod_finder.choose_config_from_settings();
        let named = self.mod_finder.read_config_named_in_settings();
        let is_waiting = named.name != in_use.name && named.problems.is_empty();
        let waiting = is_waiting.then(|| named.title.clone());
        self.offer_restart(waiting, cx);
        self.menu_bar.update(cx, MenuBar::show_configs);
        let mut warnings = named.warnings;
        warnings.extend(self.mod_finder.find_files_that_never_run());
        let place = match in_use.runs_from_the_app {
            true => format!("{}, from the app", in_use.name),
            false => format!("configs/{}", in_use.name),
        };
        let mut problems = named.problems;
        problems.extend(self.problem_with_config_of_a_new_user.borrow().clone());
        let result = LoadResult {
            problems,
            warnings,
            is_new_version: true,
            running_from: Some(format!(
                "{} ({place}). `check` looks only at this config",
                in_use.title
            )),
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Config, result, cx);
        });
    }

    /// In the window, while another config waits for the next start. `config` is what it is
    /// called.
    fn offer_restart(&self, config: Option<String>, cx: &mut App) {
        if *self.offered_restart_into.borrow() == config {
            return;
        }
        self.offered_restart_into.replace(config.clone());
        self.problems.update(cx, |problems, cx| match &config {
            Some(config) => problems.set_notice(
                format!(
                    "Config switch detected: looks like you switched to {config}. To use it, \
                     choose Mods → Restart Browser."
                ),
                cx,
            ),
            None => problems.clear_notice(cx),
        });
    }

    /// Always before the mods, because it says where they must never run.
    fn read_settings_of_site_mods(&self, cx: &mut App) {
        let settings = self.mod_finder.read_settings_file();
        self.site_mods.update(cx, |site_mods, cx| {
            site_mods.read_settings(settings.as_ref(), cx);
        });
    }

    /// With a mistake in any of the files, what was shown before stays. `at_start`
    /// there is nothing before, so whatever can be used is.
    fn load_themes(&self, at_start: bool, cx: &mut App) {
        let themes = choose_themes(&self.mod_finder.read_theme_files());
        let is_used = at_start || themes.errors.is_empty();
        let names = format!("{} and {}", themes.light.name, themes.dark.name);
        let mut warnings = themes.warnings.clone();
        warnings.extend(themes.describe_missing_fonts(&cx.text_system().all_font_names()));
        let result = LoadResult {
            problems: themes.errors.clone(),
            used_instead: Some(match is_used {
                true => format!("Using {names} until this is fixed."),
                false => "Your previous themes stay active until this is fixed.".into(),
            }),
            warnings,
            is_new_version: is_used,
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Theme, result, cx);
        });
        if is_used {
            self.theme
                .update(cx, |theme, cx| theme.set_themes(themes, cx));
        }
    }

    /// A mod that shows one which can't be used says so itself.
    fn load_images(&self, cx: &mut App) {
        let folder = self.mod_finder.images_folder();
        self.config_images
            .update(cx, |images, cx| images.read_folder(folder, cx));
    }

    fn load_shortcuts(&self, cx: &mut App) {
        let files = self.mod_finder.read_shortcut_files();
        self.shortcuts
            .update(cx, |shortcuts, cx| shortcuts.read_files(files, cx));
    }

    /// Starts or reloads this mod if it is a data mod, whether or not a view uses it.
    /// If it was one and is gone, it is stopped. Without a working `mod.json`, it
    /// counts as a data mod if it isn't `in_layout`, because someone must say what is
    /// wrong.
    fn load_if_data_mod(
        &self,
        mod_id: &str,
        in_layout: &BTreeSet<String>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let about = About::DataMod(mod_id.into());
        let was_data_mod = self.data_mods.read(cx).installed().any(|id| id == mod_id);
        let copies = self.find_copies_to_try(&about, mod_id);
        let is_installed = self.mod_finder.list_mods().contains(mod_id);
        let is_data_mod = is_installed
            && match copies.iter().find_map(|copy| copy.as_ref().ok()) {
                Some(found_mod) => found_mod.kind == ModKind::Data,
                // Its box tells what is wrong.
                None if self.mod_finder.looks_like_a_site_mod(mod_id) => false,
                // A view mod's problem is told by its panel.
                None => was_data_mod || !in_layout.contains(mod_id),
            };
        if !is_data_mod {
            if was_data_mod {
                self.data_mods
                    .update(cx, |data_mods, cx| data_mods.remove(mod_id, cx));
                self.problems
                    .update(cx, |problems, cx| problems.forget(&about, cx));
            }
            return;
        }
        let running = self.mod_runtime.start_data_mod(mod_id, copies, window, cx);
        self.data_mods.update(cx, |data_mods, cx| match running {
            Some(running) => {
                let version = running.version().to_string();
                let is_yours = self.mod_finder.is_in_your_folder(running.folder());
                data_mods.set_running(mod_id, &version, is_yours, Box::new(running), cx);
            }
            None if data_mods.is_running(mod_id) => {} // The old version stays.
            None => data_mods.set_broken(mod_id, cx),
        });
    }

    /// Starts or reloads this mod if it is a site mod, and stops it if it was one. Yours is
    /// never replaced by another copy, because that could change other sites.
    fn load_if_site_mod(&self, mod_id: &str, cx: &mut App) {
        let was_site_mod = self.site_mods.read(cx).installed().any(|id| id == mod_id);
        let is_installed = self.mod_finder.list_mods().contains(mod_id);
        let first_copy = self.mod_finder.find_mod_folders(mod_id).swap_remove(0);
        let is_site_mod = is_installed
            && match &first_copy {
                Ok(found_mod) => found_mod.kind == ModKind::Site,
                Err(_) => was_site_mod || self.mod_finder.looks_like_a_site_mod(mod_id),
            };
        self.site_mods.update(cx, |site_mods, cx| {
            if is_site_mod {
                site_mods.load(mod_id, first_copy, cx);
            } else if was_site_mod {
                site_mods.remove(mod_id, cx);
            }
        });
    }

    fn find_copies_to_try(&self, about: &About, mod_id: &str) -> Vec<Result<FoundMod, ModFailure>> {
        let use_the_shipped_copy = self.use_the_shipped_copy.borrow().contains(about);
        let shipped = use_the_shipped_copy
            .then(|| {
                self.mod_finder
                    .find_built_in_copy_behind_the_configs(mod_id)
            })
            .flatten();
        match shipped {
            Some(shipped) => vec![shipped],
            None => self.mod_finder.find_mod_folders(mod_id),
        }
    }

    /// Its files are different now, so it gets every chance again.
    fn forget_freezes(&self, about: &About) {
        self.restarts.borrow_mut().remove(about);
        self.use_the_shipped_copy.borrow_mut().remove(about);
    }

    /// Call this when a mod took too long. It is dealt with soon.
    pub fn note_freeze(self: &Rc<Self>, frozen_mod: FrozenMod, cx: &App) {
        self.frozen.borrow_mut().push_back(frozen_mod);
        let this = self.clone();
        // Fails only if the window has closed.
        cx.spawn(async move |cx| this.deal_with_freezes(cx).ok())
            .detach();
    }

    /// Stops what froze, and starts it again if it may, or else the shipped copy. Returns whether anything had
    /// frozen. Fails only if the window has closed.
    fn deal_with_freezes(&self, cx: &mut AsyncApp) -> Result<bool> {
        let mut any = false;
        loop {
            let next = self.frozen.borrow_mut().pop_front();
            let Some(frozen_mod) = next else {
                return Ok(any);
            };
            any = true;
            self.deal_with_freeze(frozen_mod, cx)?;
        }
    }

    fn deal_with_freeze(&self, frozen_mod: FrozenMod, cx: &mut AsyncApp) -> Result<()> {
        let FrozenMod {
            about,
            version,
            problem,
            while_loading,
        } = frozen_mod;
        let mut details = format!("it froze, so it was stopped: {problem}");
        let mod_id = match &about {
            About::DataMod(mod_id) => Some(mod_id.clone()),
            About::Panel(panel_id) => self.find_mod_in(panel_id, cx),
            _ => None,
        };
        if let About::DataMod(mod_id) = &about {
            let was_doing = self.data_mods.update(cx, |data_mods, cx| {
                data_mods.stop_frozen(mod_id, &version, cx)
            });
            let Some(was_doing) = was_doing else {
                return Ok(()); // It has been replaced or stopped already.
            };
            if !was_doing.is_empty() {
                let was_doing = was_doing.join(", ");
                details.push_str(&format!("\nIt hadn't answered: {was_doing}"));
            }
        } else if let About::Panel(panel_id) = &about
            && self.mod_runtime.is_shown(panel_id, cx)
        {
            return Ok(()); // It has been replaced already.
        }
        let now = cx.background_executor().now();
        let start_again = !while_loading && self.may_start_again(&about, now);
        let mut runs_again = false;
        if start_again {
            runs_again = self.start_again(&about, cx)?;
        }
        let mut in_window = None;
        if !runs_again {
            let name = mod_id.clone().unwrap_or_else(|| "It".into());
            in_window = Some(say_it_froze(&name));
        }
        let shipped_runs = match &mod_id {
            Some(mod_id) if !runs_again => self.use_shipped_copy(&about, mod_id, cx)?,
            _ => false,
        };
        let whose = self.say_whose_copy();
        if let Some(mod_id) = mod_id.filter(|_| shipped_runs) {
            in_window = Some(say_the_shipped_copy_runs(&mod_id, &whose));
        }
        let built_in_runs = format!(
            "\nThe built-in copy runs instead, until {whose} is saved or the browser starts again."
        );
        details.push_str(match (runs_again, start_again) {
            _ if shipped_runs => &built_in_runs,
            (true, _) => "\nIt was started again. If it freezes again soon, it stays stopped.",
            (false, true) => "\nIt couldn't be started again.",
            (false, false) => {
                "\nIt stays stopped until its code is saved or the browser starts again."
            }
        });
        let freeze = Freeze {
            details,
            in_window,
            runs_again: runs_again || shipped_runs,
        };
        self.problems
            .update(cx, |problems, cx| problems.set_freeze(about, freeze, cx));
        // The shipped copy may have other ones.
        cx.update(|cx| self.check_actions_again(cx));
        Ok(())
    }

    /// "your copy", or the copy in a default config, which isn't yours.
    fn say_whose_copy(&self) -> String {
        let config = self.mod_finder.choose_config_from_settings();
        match config.runs_from_the_app {
            true => format!("the copy in {}", config.name),
            false => "your copy".into(),
        }
    }

    /// Runs the built-in copy instead of the config's. Returns whether it runs now, which it
    /// can't if there is none, or if it is the one that froze.
    fn use_shipped_copy(&self, about: &About, mod_id: &str, cx: &mut AsyncApp) -> Result<bool> {
        let shipped = self
            .mod_finder
            .find_built_in_copy_behind_the_configs(mod_id);
        if shipped.is_none() || !self.use_the_shipped_copy.borrow_mut().insert(about.clone()) {
            return Ok(false);
        }
        // Those were about yours.
        self.restarts.borrow_mut().remove(about);
        self.start_again(about, cx)
    }

    fn find_mod_in(&self, panel_id: &str, cx: &AsyncApp) -> Option<String> {
        let mut panels = self.panels(cx).into_iter();
        Some(panels.find(|panel| panel.id == panel_id)?.mod_id)
    }

    /// Counts this freeze too.
    fn may_start_again(&self, about: &About, now: Instant) -> bool {
        let mut restarts = self.restarts.borrow_mut();
        let restarts = restarts.entry(about.clone()).or_default();
        restarts.retain(|restart| now.duration_since(*restart) < FREEZES_COUNT_FOR);
        let may_start_again = restarts.len() < RESTARTS_AFTER_A_FREEZE;
        if may_start_again {
            restarts.push(now);
        }
        may_start_again
    }

    /// Returns whether it runs now.
    fn start_again(&self, about: &About, cx: &mut AsyncApp) -> Result<bool> {
        match about {
            About::DataMod(mod_id) => self.window.update(cx, |_, window, cx| {
                self.load_if_data_mod(mod_id, &BTreeSet::new(), window, cx);
                self.data_mods.read(cx).is_running(mod_id)
            }),
            About::Panel(panel_id) => {
                let Some(mod_id) = self.find_mod_in(panel_id, cx) else {
                    return Ok(false);
                };
                let copies = self.find_copies_to_try(about, &mod_id);
                let mods = vec![(panel_id.clone(), copies)];
                self.mod_runtime.reload_mods(mods, self.window, cx)?;
                Ok(self.mod_runtime.is_shown(panel_id, cx))
            }
            _ => Ok(false),
        }
    }

    async fn watch(&self, cx: &mut AsyncApp) {
        let mut last_seen = None;
        loop {
            cx.background_executor().timer(TIME_BETWEEN_LOOKS).await;
            let mod_finder = self.mod_finder.clone();
            let known_mods = cx.update(|cx| self.known_mods(cx));
            let look = async move { look_at_every_mod(&mod_finder, known_mods) };
            let seen = cx.background_spawn(look).await;
            if seen == *self.loaded.borrow() {
                last_seen = None;
            } else if last_seen.as_ref() == Some(&seen) {
                last_seen = None;
                if self.load_what_changed(cx).is_err() {
                    return; // The window has closed.
                }
            } else {
                last_seen = Some(seen);
            }
        }
    }

    /// Loads everything that was saved since the last time, however recently. Fails
    /// only if the window has closed.
    fn load_what_changed(&self, cx: &mut AsyncApp) -> Result<()> {
        let before = self.loaded.borrow().clone();
        let known_mods = cx.update(|cx| self.known_mods(cx));
        let mut seen = look_at_every_mod(&self.mod_finder, known_mods);
        let have_changed: BTreeSet<_> = {
            let mod_ids = before.mods.keys().chain(seen.mods.keys());
            mod_ids
                .filter(|mod_id| before.mods.get(*mod_id) != seen.mods.get(*mod_id))
                .cloned()
                .collect()
        };
        if seen.themes != before.themes {
            cx.update(|cx| self.load_themes(false, cx));
        }
        // Before the mods, which may show a new one.
        if seen.images != before.images {
            cx.update(|cx| self.load_images(cx));
        }
        if seen.settings != before.settings {
            cx.update(|cx| self.read_settings_of_site_mods(cx));
        }
        // Also when nothing was saved, because an edit in `reference/` isn't watched.
        cx.update(|cx| self.report_config(cx));
        cx.update(|cx| {
            if !have_changed.is_empty() {
                self.describe_installed_mods(cx);
            }
            for mod_id in &have_changed {
                self.load_if_site_mod(mod_id, cx);
            }
        });
        let panels_before = self.panels(cx);
        self.load_changed_data_mods(&have_changed, cx)?;
        if seen.layout != before.layout {
            let files = self.mod_finder.read_layout_files();
            let first_choice = files.first().map(|file| file.path.clone());
            let layout = choose_layout(files);
            self.window.update(cx, |_, window, cx| {
                if layout.errors.is_empty() {
                    self.show_layout(layout, &mut seen, window, cx);
                } else {
                    self.keep_layout(layout, first_choice, cx);
                }
            })?;
        }
        // Those that weren't there before have only just been loaded.
        let panels = self.panels(cx).into_iter();
        let changed = panels.filter(|panel| panels_before.contains(panel));
        let changed = changed.filter(|panel| have_changed.contains(&panel.mod_id));
        let changed: Vec<_> = changed
            .map(|panel| {
                let about = About::Panel(panel.id.clone());
                self.forget_freezes(&about);
                (panel.id, self.mod_finder.find_mod_folders(&panel.mod_id))
            })
            .collect();
        let shortcuts_have_changed = seen.shortcuts != before.shortcuts;
        let actions_may_have_changed = !have_changed.is_empty() || seen.layout != before.layout;
        self.loaded.replace(seen);
        if !changed.is_empty() {
            self.mod_runtime.reload_mods(changed, self.window, cx)?;
        }
        // Last, as at the start.
        if shortcuts_have_changed {
            cx.update(|cx| self.load_shortcuts(cx));
        }
        if actions_may_have_changed {
            cx.update(|cx| self.check_actions_again(cx));
        }
        Ok(())
    }

    /// Before views, so that they find them.
    fn load_changed_data_mods(
        &self,
        have_changed: &BTreeSet<String>,
        cx: &mut AsyncApp,
    ) -> Result<()> {
        let panels = self.panels(cx).into_iter();
        let in_layout: BTreeSet<_> = panels.map(|panel| panel.mod_id).collect();
        for mod_id in have_changed {
            self.forget_freezes(&About::DataMod(mod_id.clone()));
            self.window.update(cx, |_, window, cx| {
                self.load_if_data_mod(mod_id, &in_layout, window, cx);
            })?;
        }
        if !have_changed.is_empty() {
            cx.update(|cx| self.write_types(cx));
        }
        Ok(())
    }

    /// What mods can use, for editors and `check`, and the guide for agents. Once those
    /// are written, only the list of mods can change.
    fn write_types(&self, cx: &mut App) {
        let mod_finder = &self.mod_finder;
        let had_failed = !self.has_written_types.get();
        let mut written = Ok(());
        if had_failed {
            let types = self.mod_runtime.type_declarations();
            written = types
                .and_then(|types| {
                    let library = self.mod_runtime.component_library();
                    mod_finder.write_reference_folder(&types, library.files)
                })
                .and_then(|()| mod_finder.write_guide_for_agents());
        }
        let written = written.and_then(|()| mod_finder.describe_installed_mods_for_editors());
        self.has_written_types.set(written.is_ok());
        if written.is_ok() && !had_failed {
            return;
        }
        let problem = written.err().map(|error| {
            format!(
                "could not write the reference folder and the guide for agents, so `check` and \
                 your agent may use old ones: {error:#}"
            )
        });
        let result = LoadResult {
            is_new_version: problem.is_none(),
            problems: problem.into_iter().collect(),
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Types, result, cx);
        });
    }

    /// Loads what was saved and draws it, even if the window is covered. Then the
    /// list of problems has everything, except about site mods, which are still starting.
    /// Fails only if the window has closed.
    pub fn bring_problems_up_to_date(&self, cx: &mut AsyncApp) -> Result<()> {
        self.load_what_changed(cx)?;
        self.mod_runtime.draw_now(self.window, cx)?;
        // Each mod can only freeze a few times before it stays stopped.
        while self.deal_with_freezes(cx)? {
            self.mod_runtime.draw_now(self.window, cx)?;
        }
        Ok(())
    }

    fn panels(&self, cx: &AsyncApp) -> Vec<Panel> {
        self.window_layout
            .read_with(cx, |layout, _| layout.panels().cloned().collect())
    }

    /// Those that matter even if their files have gone.
    fn known_mods(&self, cx: &App) -> BTreeSet<String> {
        let panels = self.window_layout.read(cx).panels();
        let in_layout = panels.map(|panel| panel.mod_id.clone());
        let data_mods = self.data_mods.read(cx).installed().cloned();
        let site_mods = self.site_mods.read(cx).installed().cloned();
        in_layout.chain(data_mods).chain(site_mods).collect()
    }

    /// For when your new layout was refused: says why, and changes nothing else.
    fn keep_layout(&self, refused: ChosenLayout, your_file: Option<PathBuf>, cx: &mut App) {
        let in_use = self.window_layout.read(cx).file_in_use();
        let used_instead = if in_use.is_some() && in_use == your_file.as_deref() {
            "Your previous layout stays active until this is fixed.".into()
        } else {
            say_which_layout_is_used(in_use)
        };
        let in_use = in_use.map(Path::to_path_buf);
        let result = LoadResult {
            problems: refused.errors,
            used_instead: Some(used_instead),
            warnings: refused.warnings,
            running_from: in_use.map(|file| file.display().to_string()),
            ..Default::default()
        };
        self.tell_about_layout(result, cx);
    }

    /// Also starts the mods that weren't on screen yet, and notes what their files
    /// looked like before that.
    fn show_layout(
        &self,
        layout: ChosenLayout,
        seen: &mut FilesSeen,
        window: &mut Window,
        cx: &mut App,
    ) {
        let panels = self.window_layout.read(cx).panels_to_fill(&layout);
        let new_views = self.start_mods_in(panels, seen, window, cx);

        let was_refused = !layout.errors.is_empty();
        let used_instead = was_refused.then(|| say_which_layout_is_used(layout.file.as_deref()));
        let running_from = layout.file.as_ref().map(|file| file.display().to_string());
        let result = LoadResult {
            problems: layout.errors.clone(),
            used_instead,
            warnings: layout.warnings.clone(),
            is_new_version: true,
            running_from,
            ..Default::default()
        };
        self.tell_about_layout(result, cx);
        let (menu, file) = (layout.menu.clone(), layout.file.clone());
        self.window_layout.update(cx, |window_layout, cx| {
            window_layout.set_layout(layout, new_views, cx);
        });
        // After the panels, because only a mod that runs says which actions it has.
        self.menu_bar
            .update(cx, |menu_bar, cx| menu_bar.set_items(menu, file, cx));
        self.forget_panels_that_have_gone(cx);
    }

    fn forget_panels_that_have_gone(&self, cx: &mut App) {
        let panel_ids: Vec<_> = {
            let panels = self.window_layout.read(cx).panels();
            panels.map(|panel| panel.id.clone()).collect()
        };
        let is_there = |about: &About| match about {
            About::Panel(panel) => panel_ids.contains(panel),
            _ => true,
        };
        self.restarts
            .borrow_mut()
            .retain(|about, _| is_there(about));
        self.use_the_shipped_copy.borrow_mut().retain(is_there);
        self.problems.update(cx, |problems, cx| {
            problems.keep_only_panels(|id| panel_ids.iter().any(|panel| panel == id), cx);
        });
    }

    fn tell_about_layout(&self, result: LoadResult, cx: &mut App) {
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Layout, result, cx);
        });
    }
}

fn size_of(panel: &Panel) -> SizeOfPanel {
    match panel.is_frameless {
        true => SizeOfPanel::OfTheMod,
        false => SizeOfPanel::Given,
    }
}

/// Also at those that nothing uses yet.
fn look_at_every_mod(mod_finder: &ModFinder, mut mod_ids: BTreeSet<String>) -> FilesSeen {
    mod_ids.extend(mod_finder.list_mods());
    mod_finder.look_at_files(mod_ids)
}

fn say_the_shipped_copy_runs(mod_id: &str, whose: &str) -> String {
    format!(
        "Mod frozen: {whose} of {mod_id} stopped responding. The built-in version runs until you \
         save a fix. For details, ask your agent to run `change-browse config-problems`."
    )
}

fn say_which_layout_is_used(file: Option<&Path>) -> String {
    match file {
        Some(file) => format!(
            "Using the layout in {} until this is fixed.",
            file.display()
        ),
        None => "No working layout found: only the page is shown.".into(),
    }
}
