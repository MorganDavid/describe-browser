//! Real terminals in the layout, each running your login shell. It is the only box that knows
//! the terminal library, Ghostty and shells. Nothing about a terminal can be set, and no mod can
//! read one, type into it or start one. See plans/39-terminals-plan.md.
//!
//! Goes in: the IDs of the terminals in `layout.json` each time it is used, which of them are
//! on screen, the theme, and the sites each terminal may use. Comes out: a view for each ID,
//! with a bar of those sites above the shell, and what is wrong with shells that couldn't
//! start. Hidden: the library, the secrets, which shell, and when shells start and end.

#[cfg(test)]
pub mod test_utilities_for_terminals;
mod ghostty_engine;
mod place_of_terminal;
mod start_scripts;

pub use ghostty_engine::GhosttyEngine;

use crate::{
    permissions::Permissions,
    problem_list::{About, LoadResult, ProblemList},
    reactivity::{Key, when_something_changes},
    theme::{Color, Theme},
};
use gpui::{AnyView, App, AppContext as _, Context, Entity, Window};
pub use place_of_terminal::PlaceOfTerminal;
use start_scripts::FolderOfStartScripts;
pub use start_scripts::{
    NAME_OF_THE_SECRET_IN_THE_ENVIRONMENT, NAME_OF_THE_SETUP_FOLDER_IN_THE_ENVIRONMENT,
    find_login_shell_of_the_user,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::PathBuf,
    rc::Rc,
};

/// The key context of a terminal while it has the keyboard, as GPUI knows it. The shortcuts box
/// holds back shortcuts in it. The library sets it on its own view.
pub const KEY_CONTEXT_OF_TERMINALS: &str = "Terminal";

/// The colours a shell is drawn in. They follow the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorsOfTerminal {
    pub background: Color,
    pub foreground: Color,
    /// That programs ask for by number, from black to bright white.
    pub numbered: [Color; 16],
}

impl ColorsOfTerminal {
    fn from_theme(theme: &Theme) -> Self {
        let colors = theme.colors();
        Self {
            background: colors.background,
            foreground: colors.foreground,
            numbered: colors.list_terminal_colors(),
        }
    }
}

/// What a terminal is started with.
pub struct ShellToStart {
    /// Runs the start script, which becomes your login shell.
    pub command: String,
    pub working_directory: PathBuf,
    pub colors: ColorsOfTerminal,
}

/// Draws terminals and runs their shells. Tests have a fake one.
pub trait TerminalEngine {
    /// Without the keyboard.
    fn start_shell(
        &self,
        shell: ShellToStart,
        window: &mut Window,
        cx: &mut Context<PlaceOfTerminal>,
    ) -> Result<Box<dyn RunningShell>, String>;
}

/// One shell, and the terminal that shows it. Dropping it ends the shell with the hang-up signal.
pub trait RunningShell {
    /// With the key context [`KEY_CONTEXT_OF_TERMINALS`] while it has the keyboard.
    fn view(&self) -> AnyView;
    fn has_ended(&self, cx: &App) -> bool;
    /// Hidden, it keeps running. A terminal is drawn over everything, so one that isn't drawn
    /// must be hidden, or it would stay where it was.
    fn show_or_hide(&self, is_shown: bool, cx: &mut App);
    fn recolor(&self, colors: ColorsOfTerminal, cx: &mut App) -> Result<(), String>;
    fn give_keyboard(&self, window: &mut Window, cx: &mut App);
}

/// Where terminals are, given once.
pub struct SetupOfTerminals {
    /// Only you can open it. Each shell's start script is there until the shell has started.
    pub folder_of_start_scripts: PathBuf,
    /// If it is gone by then, they start in your home folder.
    pub folder_where_shells_start: PathBuf,
    /// Given to each shell, so that programs in it can find this browser.
    pub setup_folder: PathBuf,
    /// The name of the config in use, which stays the same until the browser starts again. The
    /// sites of each terminal are kept under it.
    pub config: String,
}

/// What each place needs to start a shell.
struct WhatStartsShells {
    engine: Box<dyn TerminalEngine>,
    folder_of_start_scripts: FolderOfStartScripts,
    folder_where_shells_start: PathBuf,
    setup_folder: PathBuf,
    config: String,
}

pub struct Terminals {
    starts_shells: Rc<WhatStartsShells>,
    theme: Entity<Theme>,
    /// No shell starts until the user allows terminals.
    permissions: Entity<Permissions>,
    problems: Entity<ProblemList>,
    /// By the ID of each terminal in the layout.
    places: BTreeMap<String, Entity<PlaceOfTerminal>>,
    /// What the problem list was last told, so that it hears only of changes.
    problems_told: Vec<String>,
}

impl Terminals {
    /// Deletes start scripts that earlier runs left in `folder_of_start_scripts`.
    pub fn new(
        engine: Box<dyn TerminalEngine>,
        setup: SetupOfTerminals,
        theme: Entity<Theme>,
        permissions: Entity<Permissions>,
        problems: Entity<ProblemList>,
        cx: &mut App,
    ) -> Entity<Self> {
        let this = cx.new(|_| Self {
            starts_shells: Rc::new(WhatStartsShells {
                engine,
                folder_of_start_scripts: FolderOfStartScripts::new(setup.folder_of_start_scripts),
                folder_where_shells_start: setup.folder_where_shells_start,
                setup_folder: setup.setup_folder,
                config: setup.config,
            }),
            theme,
            permissions,
            problems,
            places: BTreeMap::new(),
            problems_told: Vec::new(),
        });
        let recolored = this.downgrade();
        let follow_theme = move |key, cx: &mut App| {
            if key == Key::Theme {
                let recolored = recolored.clone();
                // The theme is still being changed now.
                cx.defer(move |cx| {
                    recolored
                        .update(cx, |this, cx| this.recolor_every_terminal(cx))
                        .ok();
                });
            }
        };
        when_something_changes(follow_theme, cx);
        this
    }

    /// Call this each time `layout.json` is used, with the ID of every terminal in it. A new ID
    /// starts a shell, one that is gone ends its shell, and the others keep theirs. Returns a
    /// view for each, to place where the layout says.
    pub fn use_terminals_with_ids(
        &mut self,
        ids: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> HashMap<String, AnyView> {
        self.places.retain(|id, _| ids.contains(id));
        let colors = ColorsOfTerminal::from_theme(self.theme.read(cx));
        for id in ids {
            if self.places.contains_key(id) {
                continue;
            }
            let (starts_shells, permissions) =
                (self.starts_shells.clone(), self.permissions.clone());
            let place = cx.new(|cx| {
                PlaceOfTerminal::new(id.clone(), starts_shells, colors, permissions, window, cx)
            });
            cx.observe(&place, |this, _, cx| this.tell_what_is_wrong(cx))
                .detach();
            self.places.insert(id.clone(), place);
        }
        self.tell_what_is_wrong(cx);
        let views = self.places.iter();
        let views = views.map(|(id, place)| (id.clone(), AnyView::from(place.clone())));
        views.collect()
    }

    /// Call this each time the window is drawn, before what is in it is placed, with the
    /// terminals that are drawn in it. The others are hidden, though their shells keep running.
    /// A new one is hidden until then.
    pub fn note_terminals_on_screen(&mut self, ids: &BTreeSet<String>, cx: &mut App) {
        for (id, place) in &self.places {
            let is_shown = ids.contains(id);
            if place.read(cx).is_shown() != is_shown {
                place.update(cx, |place, cx| place.show_or_hide(is_shown, cx));
            }
        }
    }

    /// Gives the keyboard to the terminal with this ID, or to its message if its shell has
    /// ended. Fails if there is no such terminal in the layout.
    pub fn give_keyboard_to_terminal(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let place = self
            .places
            .get(id)
            .ok_or_else(|| self.say_there_is_no_terminal(id))?;
        place.update(cx, |place, cx| place.give_keyboard(window, cx));
        Ok(())
    }

    /// Whether the layout has a terminal with this ID.
    pub fn has_terminal(&self, id: &str) -> bool {
        self.places.contains_key(id)
    }

    pub fn say_there_is_no_terminal(&self, id: &str) -> String {
        let ids: Vec<_> = self.places.keys().map(|id| format!("\"{id}\"")).collect();
        match ids.is_empty() {
            true => format!(
                "there is no terminal \"{id}\" in layout.json. It has none: add {{ \"terminalId\": \"{id}\" }} to a row or column"
            ),
            false => format!(
                "there is no terminal \"{id}\" in layout.json. It has {}",
                ids.join(", ")
            ),
        }
    }

    /// The terminal whose shell got this secret, if it still runs. For programs started from a
    /// terminal, which say who they are with it.
    pub fn find_terminal_with_secret(&self, secret: &str, cx: &App) -> Option<String> {
        let mut places = self.places.iter();
        let found = places.find(|(_, place)| place.read(cx).has_shell_with_secret(secret));
        found.map(|(id, _)| id.clone())
    }

    fn recolor_every_terminal(&mut self, cx: &mut Context<Self>) {
        let colors = ColorsOfTerminal::from_theme(self.theme.read(cx));
        for place in self.places.values() {
            place.update(cx, |place, cx| place.recolor(colors, cx));
        }
    }

    fn tell_what_is_wrong(&mut self, cx: &mut Context<Self>) {
        let wrong = self.places.iter().filter_map(|(id, place)| {
            let why = place.read(cx).why_the_shell_could_not_start()?;
            Some(format!(
                "The terminal \"{id}\" couldn't start your shell: {why}"
            ))
        });
        let wrong: Vec<_> = wrong.collect();
        if wrong == self.problems_told {
            return;
        }
        self.problems_told = wrong.clone();
        let result = LoadResult {
            name: "terminals".into(),
            problems: wrong,
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Terminals, result, cx);
        });
    }
}

#[cfg(test)]
mod tests;
