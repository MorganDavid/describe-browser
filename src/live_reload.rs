//! Loads the layout and the mods: all of them at the start, and afterwards
//! whatever you save. Data mods only load at the start so far. It decides when to
//! load and in which order. Whether a new version is good enough to be shown is up
//! to the boxes it asks.

use crate::{
    data_mods::DataMods,
    layout::{ChosenLayout, WindowLayout, choose_layout},
    mod_finder::{FilesSeen, ModFinder, ModKind},
    mod_runtime::ModRuntime,
    problem_list::{About, LoadResult, ProblemList},
};
use anyhow::Result;
use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, Entity, Window};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

/// Files must look the same twice in a row before they are loaded, because
/// programs often save in several steps. So a change takes one or two of these
/// to be noticed.
const TIME_BETWEEN_LOOKS: Duration = Duration::from_millis(150);

pub struct LiveReload {
    mod_finder: ModFinder,
    mod_runtime: Rc<ModRuntime>,
    window_layout: Entity<WindowLayout>,
    data_mods: Entity<DataMods>,
    problems: Entity<ProblemList>,
    window: AnyWindowHandle,
    /// What the files looked like just before they were last loaded.
    loaded: RefCell<FilesSeen>,
}

impl LiveReload {
    /// Loads everything, and then keeps watching for as long as the window is
    /// open.
    pub fn start(
        mod_finder: ModFinder,
        mod_runtime: Rc<ModRuntime>,
        window_layout: Entity<WindowLayout>,
        data_mods: Entity<DataMods>,
        problems: Entity<ProblemList>,
        window: &mut Window,
        cx: &mut App,
    ) -> Rc<Self> {
        let this = Rc::new(Self {
            mod_finder,
            mod_runtime,
            window_layout,
            data_mods,
            problems,
            window: window.window_handle(),
            loaded: RefCell::default(),
        });
        let mut seen = this.mod_finder.look_at_files([]);
        let layout = choose_layout(this.mod_finder.read_layout_files());
        // First, so that views find them.
        this.start_data_mods(&layout, window, cx);
        this.show_layout(layout, &mut seen, window, cx);
        this.loaded.replace(seen);

        let watching = this.clone();
        cx.spawn(async move |cx| watching.watch(cx).await).detach();
        this
    }

    /// Starts every installed data mod, whether or not a view uses it.
    fn start_data_mods(&self, layout: &ChosenLayout, window: &mut Window, cx: &mut App) {
        let places = self.window_layout.read(cx).places_to_fill(layout);
        for mod_id in self.mod_finder.list_mods() {
            let copies = self.mod_finder.find_mod_folders(&mod_id);
            let is_data_mod = match copies.iter().find_map(|copy| copy.as_ref().ok()) {
                Some(found_mod) => found_mod.kind == ModKind::Data,
                // Nobody knows what it is. A view mod's problem is told by its place.
                None => !places.iter().any(|place| place.mod_id == mod_id),
            };
            if !is_data_mod {
                continue;
            }
            let running = self.mod_runtime.start_data_mod(&mod_id, copies, window, cx);
            self.data_mods.update(cx, |data_mods, _| match running {
                Some(running) => data_mods.set_running(&mod_id, Box::new(running)),
                None => data_mods.set_broken(&mod_id),
            });
        }
    }

    async fn watch(&self, cx: &mut AsyncApp) {
        let mut last_seen = None;
        loop {
            cx.background_executor().timer(TIME_BETWEEN_LOOKS).await;
            let mod_finder = self.mod_finder.clone();
            let mod_ids = cx.update(|cx| self.mod_ids(cx));
            let look = async move { mod_finder.look_at_files(mod_ids) };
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
        let mut seen = self
            .mod_finder
            .look_at_files(cx.update(|cx| self.mod_ids(cx)));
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
        let places = self
            .window_layout
            .read_with(cx, |layout, _| layout.places().cloned().collect::<Vec<_>>());
        // Mods that weren't there before have only just been loaded.
        let changed = places.into_iter().filter(|place| {
            let old = before.mods.get(&place.mod_id);
            old.is_some_and(|old| Some(old) != seen.mods.get(&place.mod_id))
        });
        let changed: Vec<_> = changed
            .map(|place| (place.id, self.mod_finder.find_mod_folders(&place.mod_id)))
            .collect();
        self.loaded.replace(seen);
        if changed.is_empty() {
            return Ok(());
        }
        self.mod_runtime.reload_mods(changed, self.window, cx)
    }

    /// Loads what was saved and draws it, even if the window is covered. Then the
    /// list of problems has everything. Fails only if the window has closed.
    pub fn bring_problems_up_to_date(&self, cx: &mut AsyncApp) -> Result<()> {
        self.load_what_changed(cx)?;
        self.mod_runtime.draw_now(self.window, cx)
    }

    fn mod_ids(&self, cx: &App) -> Vec<String> {
        let places = self.window_layout.read(cx).places();
        places.map(|place| place.mod_id.clone()).collect()
    }

    /// For when your new layout was refused: says why, and changes nothing else.
    fn keep_layout(&self, refused: ChosenLayout, your_file: Option<PathBuf>, cx: &mut App) {
        let in_use = self.window_layout.read(cx).file_in_use();
        let used_instead = if in_use.is_some() && in_use == your_file.as_deref() {
            "Your change failed, so the previous layout is still showing.".into()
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
        let places = self.window_layout.read(cx).places_to_fill(&layout);
        let mod_ids = places.iter().map(|place| place.mod_id.clone());
        let seen_now = self.mod_finder.look_at_files(mod_ids).mods;
        // What is on screen already keeps its older note, so that it is loaded
        // again if it changed.
        for (mod_id, stamps) in seen_now {
            seen.mods.entry(mod_id).or_insert(stamps);
        }
        let new_views = places.into_iter().map(|place| {
            let copies = self.mod_finder.find_mod_folders(&place.mod_id);
            let view = self.mod_runtime.start_mod(&place.id, copies, window, cx);
            (place.id, view)
        });
        let new_views = new_views.collect();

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
        self.window_layout.update(cx, |window_layout, cx| {
            window_layout.set_layout(layout, new_views, cx);
        });
        let place_ids: Vec<_> = {
            let places = self.window_layout.read(cx).places();
            places.map(|place| place.id.clone()).collect()
        };
        self.problems.update(cx, |problems, cx| {
            problems.keep_only_places(|id| place_ids.iter().any(|place| place == id), cx);
        });
    }

    fn tell_about_layout(&self, result: LoadResult, cx: &mut App) {
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Layout, result, cx);
        });
    }
}

fn say_which_layout_is_used(file: Option<&Path>) -> String {
    match file {
        Some(file) => format!("Using the layout in {} instead.", file.display()),
        None => "No layout could be used, so only the page is shown.".into(),
    }
}
