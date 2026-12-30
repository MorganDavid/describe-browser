//! Which key, or button on the side of a mouse, runs which action. It is the only box that
//! knows keys: it understands `shortcuts.json`, yours and the shipped one, and tells GPUI
//! about them. What an action does is up to the actions box. See plans/15-shortcuts-plan.md,
//! and plans/37-ctrl-tab-in-recently-viewed-order-plan.md for the actions that run when keys
//! are let go.

mod shortcut_files;

use crate::{
    actions::{ActionToRun, Actions, WhyItDidNotRun},
    causes::Cause,
    mod_finder::{ShortcutFiles, TextFile},
    problem_list::{About, LoadResult, ProblemList},
    terminals::KEY_CONTEXT_OF_TERMINALS,
};
use gpui::{
    Action, App, AppContext as _, Context, Div, Entity, EntityId, InteractiveElement as _,
    KeyBinding, KeyBindingContextPredicate, Modifiers, NativeView, NavigationDirection, NoAction,
};
use serde_json::Value;
use shortcut_files::{
    MOUSE_BACK, MOUSE_FORWARD, UnderstoodFile, WhatAKeyRuns, split_into_modifiers_and_key,
    understand_shortcuts,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// What GPUI runs for every shortcut. There is only one kind, because a page leaves us
/// whole kinds of actions, whatever their keys are.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = describe_browser, no_json)]
struct RunShortcut {
    /// The [`Shortcuts`] it belongs to.
    owner: EntityId,
    key: String,
}

/// For [`crate::browser::Browser::new`]. Pages see keys first, so without this a page
/// could keep our shortcuts.
pub fn reserve_shortcuts(view: &NativeView) {
    view.reserve_action::<RunShortcut>();
}

/// For a window of the browser's own beside the one with the pages, such as the list of mods.
/// Every shortcut is about the pages, so there none does anything. Cmd+W and Escape close it.
/// `everything_in_window` must have the focus in it.
pub fn keep_shortcuts_out_of_window(everything_in_window: Div) -> Div {
    everything_in_window
        .on_action(|pressed: &RunShortcut, window, _| {
            if pressed.key == "cmd-w" {
                window.remove_window();
            }
        })
        // If nothing else is on these keys.
        .on_key_down(|event, window, _| {
            let (key, modifiers) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
            let is_cmd_w = key == "w" && modifiers == Modifiers::command();
            if is_cmd_w || key == "escape" && !modifiers.modified() {
                window.remove_window();
            }
        })
}

pub struct Shortcuts {
    actions: Rc<Actions>,
    problems: Entity<ProblemList>,
    yours: UsedFile,
    shipped: UsedFile,
    /// What each key runs now.
    working: BTreeMap<String, WhatAKeyRuns>,
    /// Keys without Cmd that run their shortcut also while you type in a terminal. The shell
    /// gets the others.
    working_inside_terminals: BTreeSet<String>,
    /// The lines that were pressed and still wait for their keys to be let go. What they run
    /// then is kept from the press, so that a change of the files meanwhile changes nothing.
    held: Vec<HeldLine>,
    /// Why a key's action failed the last time, by the key.
    failed: BTreeMap<String, String>,
}

/// A line whose keys are still held, as far as its actions for letting go know.
struct HeldLine {
    /// As in `shortcuts.json`, such as `ctrl-tab`. For failures.
    key: String,
    /// Those of the line, and not those held now.
    modifiers: Modifiers,
    /// The key that isn't a modifier, as GPUI names it when it comes up.
    key_without_modifiers: String,
    /// `None` once it ran, or if the line has none.
    waiting_for_modifiers: Option<ActionToRun>,
    waiting_for_key: Option<ActionToRun>,
}

impl HeldLine {
    fn is_done(&self) -> bool {
        self.waiting_for_modifiers.is_none() && self.waiting_for_key.is_none()
    }
}

/// The last version of a file that was JSON.
#[derive(Default)]
struct UsedFile {
    /// For problems.
    path: String,
    understood: UnderstoodFile,
    /// Why the version that is there now can't be read, if it can't.
    unreadable: Option<String>,
    /// Whether there was an earlier version to keep.
    was_understood: bool,
}

impl UsedFile {
    fn read(&mut self, file: TextFile) {
        self.path = file.path.display().to_string();
        match file.text.and_then(|text| understand_shortcuts(&text)) {
            Ok(understood) => {
                self.understood = understood;
                self.unreadable = None;
                self.was_understood = true;
            }
            Err(error) => self.unreadable = Some(error),
        }
    }
}

impl Shortcuts {
    /// No key does anything until [`Self::read_files`] is called.
    pub fn new(actions: Rc<Actions>, problems: Entity<ProblemList>, cx: &mut App) -> Entity<Self> {
        let this = cx.new(|_| Self {
            actions,
            problems,
            yours: UsedFile::default(),
            shipped: UsedFile::default(),
            working: BTreeMap::new(),
            working_inside_terminals: BTreeSet::new(),
            held: Vec::new(),
            failed: BTreeMap::new(),
        });
        let shortcuts = this.downgrade();
        cx.on_action(move |pressed: &RunShortcut, cx| {
            if pressed.owner != shortcuts.entity_id() {
                return cx.propagate();
            }
            let run = |this: &mut Self, cx: &mut Context<Self>| this.press(&pressed.key, cx);
            shortcuts.update(cx, run).ok();
        });
        this
    }

    /// Call this at the start, once mods run, and when either file has changed.
    pub fn read_files(&mut self, files: ShortcutFiles, cx: &mut Context<Self>) {
        match files.yours {
            Some(yours) => self.yours.read(yours),
            None => self.yours = UsedFile::default(),
        }
        self.shipped.read(files.shipped);
        self.failed.clear();
        self.use_what_makes_sense(true, cx);
    }

    /// Call this when mods or the layout have changed, because other actions may exist now.
    pub fn check_actions_again(&mut self, cx: &mut Context<Self>) {
        self.use_what_makes_sense(false, cx);
    }

    /// Call this when a button on the side of the mouse is pressed. Returns whether it has a
    /// shortcut. If so, nobody else should get the press.
    pub fn press_side_button_of_mouse(
        &mut self,
        button: NavigationDirection,
        cx: &mut Context<Self>,
    ) -> bool {
        let name = match button {
            NavigationDirection::Back => MOUSE_BACK,
            NavigationDirection::Forward => MOUSE_FORWARD,
        };
        let has_shortcut = self.working.contains_key(name);
        if has_shortcut {
            self.press(name, cx);
        }
        has_shortcut
    }

    /// Call this whenever a modifier is pressed or let go, with those held now. Lines whose
    /// modifiers are all let go run their `whenModifiersAreReleased`.
    pub fn modifiers_are_held_now(&mut self, held_now: Modifiers, cx: &mut Context<Self>) {
        let is_still_held = |line: &HeldLine| {
            let of_line = line.modifiers;
            (of_line.control && held_now.control)
                || (of_line.alt && held_now.alt)
                || (of_line.shift && held_now.shift)
                || (of_line.platform && held_now.platform)
                || (of_line.function && held_now.function)
        };
        let ends = |line: &HeldLine| !is_still_held(line);
        self.let_go(ends, |line| &mut line.waiting_for_modifiers, cx);
    }

    /// Call this when a key that isn't a modifier comes up, with its name as GPUI gives it,
    /// such as `"tab"`. Lines with this key run their `whenKeyIsReleased`.
    pub fn key_came_up(&mut self, key: &str, cx: &mut Context<Self>) {
        let ends = |line: &HeldLine| line.key_without_modifiers == key;
        self.let_go(ends, |line| &mut line.waiting_for_key, cx);
    }

    /// Call this when the window loses the keyboard, such as when another app comes in front.
    /// Whatever is let go then is never heard, so everything that waits runs now.
    pub fn window_lost_the_keyboard(&mut self, cx: &mut Context<Self>) {
        self.let_go(|_| true, |line| &mut line.waiting_for_key, cx);
        self.let_go(|_| true, |line| &mut line.waiting_for_modifiers, cx);
    }

    /// Runs what the lines that `ends` waits for, once. Two lines that wait for the same action
    /// run it once, when the last of them ends.
    fn let_go(
        &mut self,
        ends: impl Fn(&HeldLine) -> bool,
        waiting: impl Fn(&mut HeldLine) -> &mut Option<ActionToRun>,
        cx: &mut Context<Self>,
    ) {
        let mut ended = Vec::new();
        for line in &mut self.held {
            if waiting(line).is_some() && ends(line) {
                let runs = waiting(line).take();
                ended.extend(runs.map(|runs| (line.key.clone(), runs)));
            }
        }
        let is_waiting_still = |runs: &ActionToRun| {
            self.held.iter().any(|line| {
                let waits = [&line.waiting_for_modifiers, &line.waiting_for_key];
                waits.into_iter().flatten().any(|waits| waits == runs)
            })
        };
        let mut to_run: Vec<(String, ActionToRun)> = Vec::new();
        for (key, runs) in ended {
            let is_there = to_run.iter().any(|(_, there)| *there == runs);
            if !is_there && !is_waiting_still(&runs) {
                to_run.push((key, runs));
            }
        }
        self.held.retain(|line| !line.is_done());
        for (key, runs) in to_run {
            self.run_action(key, runs, cx);
        }
    }

    /// Your line for a key comes before the shipped one, unless yours is wrong.
    fn use_what_makes_sense(&mut self, is_new_version: bool, cx: &mut Context<Self>) {
        let mut problems = Vec::new();
        let mut decided: BTreeMap<String, Option<WhatAKeyRuns>> = BTreeMap::new();
        for (file, is_yours) in [(&self.yours, true), (&self.shipped, false)] {
            let path = &file.path;
            let unreadable = file.unreadable.iter();
            let errors = unreadable.chain(&file.understood.errors);
            problems.extend(errors.map(|error| format!("Shortcut error in {path}: {error}")));
            for (key, line) in &file.understood.lines {
                if decided.contains_key(key) {
                    continue;
                }
                let actions: Vec<_> = line
                    .runs
                    .iter()
                    .flat_map(WhatAKeyRuns::every_action)
                    .collect();
                let is_for_nobody = actions.iter().any(|runs| match is_yours {
                    // So that the line can stay while its mod is off.
                    true => self.actions.is_turned_off(runs),
                    // The built-in file is for every config, also one without this mod.
                    false => !self.actions.has_its_mod(runs),
                });
                if is_for_nobody {
                    continue;
                }
                let mut checked = actions.into_iter().map(|runs| self.actions.check(runs, cx));
                let checked = checked.find(Result::is_err).unwrap_or(Ok(()));
                match checked {
                    Ok(()) => {
                        decided.insert(key.clone(), line.runs.clone());
                    }
                    Err(error) => problems.push(format!(
                        "Shortcut error in {path}: {:?}: {error}",
                        line.written_key
                    )),
                }
            }
        }
        let working = decided.into_iter();
        self.working = working
            .filter_map(|(key, runs)| Some((key, runs?)))
            .collect();
        // Yours, if it says; a wrong list still says.
        let inside_terminals = [&self.yours, &self.shipped].into_iter().find_map(|file| {
            file.understood
                .shortcuts_that_also_work_inside_terminals
                .as_ref()
        });
        self.working_inside_terminals = inside_terminals.into_iter().flatten().cloned().collect();
        self.bind_keys(cx);
        // Nobody can press the others any more, to find out that they work.
        self.failed.retain(|key, _| self.working.contains_key(key));

        let used_instead = self.yours.unreadable.as_ref().map(|_| {
            match self.yours.was_understood {
                true => "Your previous shortcuts stay active until this is fixed.",
                false => "The default shortcuts are active until this is fixed.",
            }
            .to_string()
        });
        let result = LoadResult {
            problems,
            used_instead,
            is_new_version,
            ..Default::default()
        };
        self.problems.update(cx, |problems, cx| {
            problems.set_load_result(About::Shortcuts, result, cx);
        });
        self.tell_failures(cx);
    }

    /// GPUI can only forget all keys at once, so everyone else's are put back. Ours come
    /// last, because then they win, also while you type in a text field. In a terminal,
    /// keys without Cmd are the shell's: there they do nothing, unless they are listed in
    /// `shortcutsThatAlsoWorkInsideTerminals`. GPUI lets a binding in a deeper context win.
    fn bind_keys(&self, cx: &mut Context<Self>) {
        let owner = cx.entity_id();
        let inside_terminals: Rc<_> = KeyBindingContextPredicate::parse(KEY_CONTEXT_OF_TERMINALS)
            .expect("it is one name")
            .into();
        let is_ours = |binding: &&KeyBinding| {
            let action = binding.action().as_any();
            action.is::<RunShortcut>()
                || action.is::<NoAction>()
                    && binding.predicate().as_deref() == Some(&*inside_terminals)
        };
        let keymap = cx.key_bindings();
        let others: Vec<_> = {
            let keymap = keymap.borrow();
            let others = keymap.bindings().filter(|binding| !is_ours(binding));
            others.cloned().collect()
        };
        let is_key = |name: &&String| ![MOUSE_BACK, MOUSE_FORWARD].contains(&name.as_str());
        let ours = self.working.keys().filter(is_key).filter_map(|key| {
            let action = Box::new(RunShortcut {
                owner,
                key: key.clone(),
            });
            // It never fails, because GPUI understands more keys than we accept.
            KeyBinding::load(key, action, None, false, None, cx).ok()
        });
        let for_the_shell = self.working.keys().filter(is_key).filter(|key| {
            !split_into_modifiers_and_key(key).0.platform
                && !self.working_inside_terminals.contains(*key)
        });
        let for_the_shell = for_the_shell.filter_map(|key| {
            let context = Some(inside_terminals.clone());
            KeyBinding::load(key, Box::new(NoAction), context, false, None, cx).ok()
        });
        let ours: Vec<_> = ours.chain(for_the_shell).collect();
        cx.clear_key_bindings();
        cx.bind_keys(others);
        cx.bind_keys(ours);
    }

    fn press(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(runs) = self.working.get(key).cloned() else {
            return;
        };
        let is_held = |line: &&mut HeldLine| line.key == key;
        // The key repeats. The line waits for it to come up instead.
        let is_repeat = |line: &HeldLine| line.key == key && line.waiting_for_key.is_some();
        if runs.when_key_is_released.is_some() && self.held.iter().any(is_repeat) {
            return;
        }
        self.run_action(key.to_string(), runs.when_pressed, cx);
        match self.held.iter_mut().find(is_held) {
            // Pressed again, while its modifiers were held all along.
            Some(line) => {
                line.waiting_for_key = runs.when_key_is_released;
                if line.waiting_for_modifiers.is_none() {
                    line.waiting_for_modifiers = runs.when_modifiers_are_released;
                }
            }
            None => {
                let (modifiers, key_without_modifiers) = split_into_modifiers_and_key(key);
                let line = HeldLine {
                    key: key.to_string(),
                    modifiers,
                    key_without_modifiers: key_without_modifiers.to_string(),
                    waiting_for_modifiers: runs.when_modifiers_are_released,
                    waiting_for_key: runs.when_key_is_released,
                };
                if !line.is_done() {
                    self.held.push(line);
                }
            }
        }
    }

    fn run_action(&mut self, key: String, runs: ActionToRun, cx: &mut Context<Self>) {
        let outcome = self.actions.run_action(runs, Cause::browser(), cx);
        cx.spawn(async move |this, cx| {
            let outcome = outcome.await;
            let note =
                |this: &mut Self, cx: &mut Context<Self>| this.note_outcome(key, outcome, cx);
            this.update(cx, note).ok();
        })
        .detach();
    }

    fn note_outcome(
        &mut self,
        key: String,
        outcome: Result<Value, WhyItDidNotRun>,
        cx: &mut Context<Self>,
    ) {
        match outcome {
            Ok(_) => self.failed.remove(&key),
            // Such as the key for the next match, while the box for that is closed.
            Err(WhyItDidNotRun::NotOnScreen { mod_id, .. }) => {
                let message = format!(
                    "{key} was pressed, but \"{mod_id}\" isn't on screen, so nothing happened"
                );
                self.problems
                    .update(cx, |problems, _| problems.add_message(message));
                self.failed.remove(&key)
            }
            Err(WhyItDidNotRun::Failed(error)) => self.failed.insert(key, error),
        };
        self.tell_failures(cx);
    }

    fn tell_failures(&self, cx: &mut Context<Self>) {
        let failed = self.failed.iter();
        let failed = failed.map(|(key, error)| format!("Shortcut {key} failed: {error}"));
        let failed = failed.collect();
        self.problems.update(cx, |problems, cx| {
            problems.set_current_problems(About::Shortcuts, failed, cx);
        });
    }
}
