//! Which key, or button on the side of a mouse, runs which action. It is the only box that
//! knows keys: it understands `shortcuts.json`, yours and the shipped one, and tells GPUI
//! about them. What an action does is up to the actions box. See plans/15-shortcuts-plan.md.

mod shortcut_files;

use crate::{
    actions::{ActionToRun, Actions, WhyItDidNotRun},
    causes::Cause,
    mod_finder::{ShortcutFiles, TextFile},
    problem_list::{About, LoadResult, ProblemList},
};
use gpui::{
    Action, App, AppContext as _, Context, Entity, EntityId, KeyBinding, NativeView,
    NavigationDirection,
};
use serde_json::Value;
use shortcut_files::{MOUSE_BACK, MOUSE_FORWARD, UnderstoodFile, understand_shortcuts};
use std::{collections::BTreeMap, rc::Rc};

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

pub struct Shortcuts {
    actions: Rc<Actions>,
    problems: Entity<ProblemList>,
    yours: UsedFile,
    shipped: UsedFile,
    /// What each key runs now.
    working: BTreeMap<String, ActionToRun>,
    /// Why a key's action failed the last time, by the key.
    failed: BTreeMap<String, String>,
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
            failed: BTreeMap::new(),
        });
        let shortcuts = this.downgrade();
        cx.on_action(move |pressed: &RunShortcut, cx| {
            if pressed.owner != shortcuts.entity_id() {
                return cx.propagate();
            }
            let run = |this: &mut Self, cx: &mut Context<Self>| this.run(&pressed.key, cx);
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
            self.run(name, cx);
        }
        has_shortcut
    }

    /// Your line for a key comes before the shipped one, unless yours is wrong.
    fn use_what_makes_sense(&mut self, is_new_version: bool, cx: &mut Context<Self>) {
        let mut problems = Vec::new();
        let mut decided: BTreeMap<String, Option<ActionToRun>> = BTreeMap::new();
        for (file, is_yours) in [(&self.yours, true), (&self.shipped, false)] {
            let path = &file.path;
            let unreadable = file.unreadable.iter();
            let errors = unreadable.chain(&file.understood.errors);
            problems.extend(errors.map(|error| format!("Shortcut error in {path}: {error}")));
            for (key, line) in &file.understood.lines {
                if decided.contains_key(key) {
                    continue;
                }
                let runs = line.runs.as_ref();
                let is_for_nobody = runs.is_some_and(|runs| match is_yours {
                    // So that the line can stay while its mod is off.
                    true => self.actions.is_turned_off(runs),
                    // The built-in file is for every config, also one without this mod.
                    false => !self.actions.has_its_mod(runs),
                });
                if is_for_nobody {
                    continue;
                }
                let checked = runs.map_or(Ok(()), |runs| self.actions.check(runs, cx));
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
    /// last, because then they win, also while you type in a text field.
    fn bind_keys(&self, cx: &mut Context<Self>) {
        let owner = cx.entity_id();
        let is_ours = |binding: &&KeyBinding| binding.action().as_any().is::<RunShortcut>();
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
        let ours: Vec<_> = ours.collect();
        cx.clear_key_bindings();
        cx.bind_keys(others);
        cx.bind_keys(ours);
    }

    fn run(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(runs) = self.working.get(key).cloned() else {
            return;
        };
        let outcome = self.actions.run_action(runs, Cause::browser(), cx);
        let key = key.to_string();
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
