//! Every action there is, by its name: what the browser, data mods and view mods can do
//! when you or a view mod ask for it. It knows whether an action needs arguments, and who
//! runs it. It knows no keys. See plans/15-shortcuts-plan.md.

use crate::{
    browser::{Browser, WebsiteData, ZoomChange},
    causes::{Asker, Cause},
    data_mods::DataMods,
    layout::{DockedEntryToFind, WindowLayout},
    mod_finder::{
        ModFinder, ModKind, NAME_OF_TERMINALS, NAME_OF_THE_BROWSER, say_it_is_turned_off,
    },
    mod_runtime::ModRuntime,
    tabs::TabId,
    terminals::Terminals,
};
use futures::{channel::oneshot, future::LocalBoxFuture};
use gpui::{AnyWindowHandle, App, Context, Entity, Task, Window};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fmt,
    rc::Rc,
    time::{Duration, Instant},
};

/// What the browser can do without any mod, so that you can always close a tab and go
/// back. Each is about the tab in front: the shown tab, unless a mod draws another one's page
/// and it has the keyboard. Each does nothing without one. The names are older than that.
const ACTIONS_OF_THE_BROWSER: [(&str, ActOnTab); 8] = [
    ("closeShownTab", |browser, tab, cause, window, cx| {
        browser.close(tab, cause, window, cx);
        Ok(())
    }),
    ("goBack", |browser, tab, cause, _, cx| {
        browser.back(tab, cause, cx);
        Ok(())
    }),
    ("goForward", |browser, tab, cause, _, cx| {
        browser.forward(tab, cause, cx);
        Ok(())
    }),
    ("reloadPage", |browser, tab, cause, window, cx| {
        browser.reload(tab, cause, window, cx)
    }),
    ("zoomIn", |browser, tab, _, _, _| {
        browser.zoom(tab, ZoomChange::In);
        Ok(())
    }),
    ("zoomOut", |browser, tab, _, _, _| {
        browser.zoom(tab, ZoomChange::Out);
        Ok(())
    }),
    ("resetZoom", |browser, tab, _, _, _| {
        browser.zoom(tab, ZoomChange::Reset);
        Ok(())
    }),
    (
        "openNativePasswordManager",
        |browser, tab, _, window, cx| {
            browser.open_native_password_manager(tab, window, cx);
            Ok(())
        },
    ),
];

/// What the browser can do for every website, also without a tab. Each is done when the web
/// engine says so, which can take a while. They don't ask first: a mod that offers them
/// should.
const ACTIONS_OF_THE_BROWSER_THAT_CLEAR_WEBSITE_DATA: [(&str, WebsiteData); 2] = [
    ("clearCookies", WebsiteData::Cookies),
    ("clearSiteData", WebsiteData::Everything),
];

/// Asks macOS to make Describe the default web browser. macOS asks the user first. Done when
/// they have chosen, also if they kept the browser that they had.
const MAKE_DEFAULT_BROWSER: &str = "makeDefaultBrowser";

/// Asks macOS to make this app the default web browser. The answer comes when macOS has
/// asked the user. Only a mistake is an error: not when the user keeps their browser.
pub type MakeDefaultBrowser = Rc<dyn Fn() -> LocalBoxFuture<'static, Result<(), String>>>;

/// The browser gives this one to every view mod in `floating` in `layout.json`. The mod
/// can't have it itself, because its own run only while it is on screen.
const OPEN_FLOATING_PANEL: &str = "openFloatingPanel";
/// The browser gives these to every view mod in a row or column in `layout.json`, for the
/// same reason.
const ACTIONS_OF_DOCKED_PANELS: [(&str, ActOnDockedPanel); 3] = [
    ("showOrHidePanel", WindowLayout::show_or_hide_docked_panel),
    ("showPanel", WindowLayout::show_docked_panel),
    ("hidePanel", WindowLayout::hide_docked_panel),
];

/// What the browser does with a terminal in a row or column of `layout.json`, besides the
/// actions of docked panels, which terminals have too. Each is told `{ "terminalId": "…" }`.
const GIVE_KEYBOARD_TO_TERMINAL: &str = "giveKeyboard";
const NAME_OF_THE_ID_OF_A_TERMINAL: &str = "terminalId";

/// A mod that asks for more than this in [`TIME_FOR_MOST_ACTIONS`] is in a loop. View mods
/// can run each other's actions, so nothing else would end one.
const MOST_ACTIONS_OF_ONE_MOD: usize = 100;
const TIME_FOR_MOST_ACTIONS: Duration = Duration::from_secs(1);
/// The mod comes between these two.
const LOOP_DETECTED: &str = "loop detected: ";
const REPEATS_CALLS: &str = " is behaving badly and keeps repeating calls";

type ActOnTab =
    fn(&mut Browser, TabId, Cause, &mut Window, &mut Context<Browser>) -> anyhow::Result<()>;
/// Returns whether there is such a docked panel.
type ActOnDockedPanel =
    fn(&mut WindowLayout, DockedEntryToFind, &mut Context<WindowLayout>) -> bool;

/// How a mod describes one of its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferedAction {
    pub name: String,
    /// Whether it can't run without any.
    pub needs_arguments: bool,
}

/// What someone chose, such as with a line in `shortcuts.json` or a menu item.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionToRun {
    /// Its full name, such as `history.reopenLastClosedTab`.
    pub action: String,
    /// An object, or `Null` if there are none.
    pub arguments: Value,
}

/// What is known about an action without running it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FoundAction {
    Exists {
        needs_arguments: bool,
    },
    /// Its mod is installed but doesn't run now, so nobody knows what it offers.
    CannotTellNow,
}

pub type LaterOutcome = Task<Outcome>;
/// With what an action of a data mod returned, and `Null` for any other.
type Outcome = Result<Value, WhyItDidNotRun>;

/// Its text is a whole sentence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhyItDidNotRun {
    /// Its view mod only floats, and is closed now. That isn't a mistake.
    NotOnScreen {
        action: String,
        mod_id: String,
    },
    Failed(String),
}

impl fmt::Display for WhyItDidNotRun {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOnScreen { action, mod_id } => {
                write!(
                    formatter,
                    "{action} can't run, because \"{mod_id}\" isn't on screen"
                )
            }
            Self::Failed(problem) => formatter.write_str(problem),
        }
    }
}

/// How many actions a mod has asked for since `since`.
struct AskedLately {
    since: Instant,
    count: usize,
}

#[derive(Clone)]
pub struct Actions {
    browser: Entity<Browser>,
    data_mods: Entity<DataMods>,
    mod_runtime: Rc<ModRuntime>,
    window_layout: Entity<WindowLayout>,
    terminals: Entity<Terminals>,
    mod_finder: ModFinder,
    window: AnyWindowHandle,
    make_default_browser: MakeDefaultBrowser,
    /// By the ID of the mod that asked.
    asked_lately: Rc<RefCell<BTreeMap<Rc<str>, AskedLately>>>,
}

impl Actions {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        browser: Entity<Browser>,
        data_mods: Entity<DataMods>,
        mod_runtime: Rc<ModRuntime>,
        window_layout: Entity<WindowLayout>,
        terminals: Entity<Terminals>,
        mod_finder: ModFinder,
        window: AnyWindowHandle,
        make_default_browser: MakeDefaultBrowser,
    ) -> Self {
        Self {
            browser,
            data_mods,
            mod_runtime,
            window_layout,
            terminals,
            mod_finder,
            window,
            make_default_browser,
            asked_lately: Rc::default(),
        }
    }

    /// Whether this could run: there is such an action, and it is told what it needs. The
    /// error says what there is instead.
    pub fn check(&self, runs: &ActionToRun, cx: &App) -> Result<(), String> {
        let found = self.find_action(&runs.action, cx)?;
        let needs_arguments = matches!(
            found,
            FoundAction::Exists {
                needs_arguments: true
            }
        );
        if needs_arguments && runs.arguments.is_null() {
            return Err(format!(
                "{} must be told something. Write {{ \"action\": {:?}, \"arguments\": {{ … }} }}",
                runs.action, runs.action
            ));
        }
        Ok(())
    }

    /// Whether the config has the mod with this action, and it isn't turned off. Also if it is
    /// the browser's own, or if the name makes no sense, which [`Self::check`] explains.
    pub fn has_its_mod(&self, runs: &ActionToRun) -> bool {
        self.mod_of(runs).is_none_or(|mod_id| {
            !self.mod_finder.is_turned_off(mod_id) && self.mod_finder.list_mods().contains(mod_id)
        })
    }

    /// Whether the mod with this action is turned off, so that nobody expects it to work.
    pub fn is_turned_off(&self, runs: &ActionToRun) -> bool {
        self.mod_of(runs)
            .is_some_and(|mod_id| self.mod_finder.is_turned_off(mod_id))
    }

    /// `None` if it is the browser's own, of a terminal, or if the name makes no sense.
    fn mod_of<'a>(&self, runs: &'a ActionToRun) -> Option<&'a str> {
        let (mod_id, _) = split_name(&runs.action).ok()?;
        (![NAME_OF_THE_BROWSER, NAME_OF_TERMINALS].contains(&mod_id)).then_some(mod_id)
    }

    fn find_action(&self, name: &str, cx: &App) -> Result<FoundAction, String> {
        let (mod_id, action) = split_name(name)?;
        if mod_id == NAME_OF_THE_BROWSER {
            let names = list_names_of_browser_actions();
            return match names.iter().any(|known| known == action) {
                true => Ok(FoundAction::Exists {
                    needs_arguments: false,
                }),
                false => Err(say_what_there_is("the browser", action, &names)),
            };
        }
        if mod_id == NAME_OF_TERMINALS {
            let names = list_names_of_terminal_actions();
            return match names.iter().any(|known| known == action) {
                true => Ok(FoundAction::Exists {
                    needs_arguments: true,
                }),
                false => Err(say_what_there_is("a terminal", action, &names)),
            };
        }
        let data_mods = self.data_mods.read(cx);
        let is_data_mod = data_mods.installed().any(|installed| installed == mod_id);
        if action == OPEN_FLOATING_PANEL && self.window_layout.read(cx).can_float(mod_id) {
            return Ok(FoundAction::Exists {
                needs_arguments: false,
            });
        }
        if find_action_of_docked_panel(action).is_some() {
            let layout = self.window_layout.read(cx);
            if layout.has_docked_panel(mod_id) {
                return Ok(FoundAction::Exists {
                    needs_arguments: false,
                });
            }
            if layout.can_float(mod_id) {
                return Err(say_it_only_floats(mod_id, action));
            }
        }
        let offered = match is_data_mod {
            true => data_mods.offered_actions(mod_id),
            // Any panel will do, because the mod is the same.
            false => {
                let mut panels = self.window_layout.read(cx).panels();
                panels.find_map(|panel| {
                    let is_its_panel = panel.mod_id == mod_id;
                    is_its_panel
                        .then(|| self.mod_runtime.offered_actions_of_view(&panel.id, cx))
                        .flatten()
                })
            }
        };
        // It reads a file, so only if there is something to explain.
        let find_kind = || self.find_kind(mod_id);
        if action == OPEN_FLOATING_PANEL && find_kind() == Some(ModKind::View) {
            return Err(say_it_does_not_float(mod_id));
        }
        if let Some(offered) = offered {
            let found = offered.iter().find(|offered| offered.name == action);
            let found = found.ok_or_else(|| {
                let names: Vec<_> = offered.iter().map(|it| it.name.clone()).collect();
                say_what_there_is(&format!("the mod \"{mod_id}\""), action, &names)
            })?;
            return Ok(FoundAction::Exists {
                needs_arguments: found.needs_arguments,
            });
        }
        if self.mod_finder.is_turned_off(mod_id) {
            return Err(say_it_is_turned_off(mod_id));
        }
        let installed = self.mod_finder.list_mods();
        if !installed.contains(mod_id) {
            let installed: Vec<_> = installed.into_iter().collect();
            return Err(format!(
                "there is no mod \"{mod_id}\". Installed: {}",
                installed.join(", ")
            ));
        }
        match find_kind() {
            Some(ModKind::Site) => Err(format!(
                "\"{mod_id}\" is a site mod, and those have no actions"
            )),
            _ => Ok(FoundAction::CannotTellNow),
        }
    }

    fn find_kind(&self, mod_id: &str) -> Option<ModKind> {
        Some(self.mod_finder.find_mod(mod_id).ok()?.kind)
    }

    /// Runs an action just after what happens now, because that is using the window. Keep
    /// what this returns, or detach it. `cause` says who asks. A mod is refused if it seems
    /// to be in a loop, and hears at once if there is no such action.
    pub fn run_action(&self, runs: ActionToRun, cause: Cause, cx: &mut App) -> LaterOutcome {
        if let Asker::Mod(asking_mod) = &cause.asker {
            let may_run = self.count_action_of_mod(asking_mod, cx.background_executor().now());
            let found = may_run.and_then(|()| self.find_action(&runs.action, cx));
            if let Err(error) = found {
                return Task::ready(Err(WhyItDidNotRun::Failed(error)));
            }
        }
        let (sender, outcome) = oneshot::channel();
        let ActionToRun {
            action: name,
            arguments,
        } = runs;
        let this = self.clone();
        let name_for_later = name.clone();
        cx.defer(move |cx| {
            let window = this.window;
            // Fails only if the window has closed.
            window
                .update(cx, |_, window, cx| {
                    // Whatever you ask for should be about the tab that is really next. A mod
                    // may ask at any time, so only what is about the tab on screen matters.
                    let is_from_mod = matches!(cause.asker, Asker::Mod(_));
                    let is_about_shown_tab =
                        split_name(&name).is_ok_and(|(owner, _)| owner == NAME_OF_THE_BROWSER);
                    if !is_from_mod || is_about_shown_tab {
                        this.browser.update(cx, |browser, cx| {
                            browser.stop_waiting_for_next_tab(window, cx);
                        });
                    }
                    this.pass_on(&name, arguments, cause, sender, window, cx);
                })
                .ok();
        });
        cx.spawn(async move |_| {
            // Canceled if its mod stopped first.
            let outcome = outcome.await;
            outcome.unwrap_or_else(|_| {
                Err(WhyItDidNotRun::Failed(format!(
                    "{name_for_later} was stopped before it was done"
                )))
            })
        })
    }

    fn count_action_of_mod(&self, asking_mod: &Rc<str>, now: Instant) -> Result<(), String> {
        let mut asked_lately = self.asked_lately.borrow_mut();
        let new = || AskedLately {
            since: now,
            count: 0,
        };
        let asked = asked_lately.entry(asking_mod.clone()).or_insert_with(new);
        if now.duration_since(asked.since) >= TIME_FOR_MOST_ACTIONS {
            *asked = new();
        }
        if asked.count == MOST_ACTIONS_OF_ONE_MOD {
            return Err(format!("{LOOP_DETECTED}{asking_mod}{REPEATS_CALLS}"));
        }
        asked.count += 1;
        Ok(())
    }

    fn pass_on(
        &self,
        name: &str,
        arguments: Value,
        cause: Cause,
        sender: oneshot::Sender<Outcome>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Nobody may be listening any more.
        let tell_outcome = move |outcome| {
            sender.send(outcome).ok();
        };
        if let Ok((NAME_OF_TERMINALS, action)) = split_name(name) {
            let acted = self.run_action_of_terminal(action, &arguments, window, cx);
            return tell_outcome(acted.map(|()| Value::Null).map_err(WhyItDidNotRun::Failed));
        }
        let is_closed = split_name(name).is_ok_and(|(mod_id, action)| {
            let is_about_its_panel =
                action == OPEN_FLOATING_PANEL || find_action_of_docked_panel(action).is_some();
            !is_about_its_panel && !self.bring_on_screen(mod_id, cx) && {
                let mut panels = self.window_layout.read(cx).panels();
                panels.any(|panel| panel.mod_id == mod_id)
            }
        });
        if is_closed && let Ok((mod_id, _)) = split_name(name) {
            return tell_outcome(Err(WhyItDidNotRun::NotOnScreen {
                action: name.into(),
                mod_id: mod_id.into(),
            }));
        }
        let tell_answer = move |answer: Result<Value, String>| {
            tell_outcome(answer.map_err(WhyItDidNotRun::Failed));
        };
        let (mod_id, action) = match split_name(name) {
            Ok(parts) => parts,
            Err(error) => return tell_answer(Err(error)),
        };
        // Before any mod, so that none can take its place.
        if mod_id == NAME_OF_THE_BROWSER {
            if let Some(kind) = find_website_data_to_clear(action) {
                let when_done = Box::new(move || tell_answer(Ok(Value::Null)));
                return self.browser.read(cx).clear_website_data(kind, when_done);
            }
            if action == MAKE_DEFAULT_BROWSER {
                let asked = (self.make_default_browser)();
                return cx
                    .spawn(async move |_| tell_answer(asked.await.map(|()| Value::Null)))
                    .detach();
            }
            let acted = self.run_action_of_browser(action, cause, window, cx);
            return tell_answer(acted.map(|()| Value::Null));
        }
        let is_data_mod = {
            let mut installed = self.data_mods.read(cx).installed();
            installed.any(|installed| installed == mod_id)
        };
        if is_data_mod {
            return self.data_mods.update(cx, |data_mods, cx| {
                data_mods.run_action(mod_id, action, arguments, cause.chain(), tell_answer, cx);
            });
        }
        let tell = move |outcome: Result<(), String>| tell_answer(outcome.map(|()| Value::Null));
        if action == OPEN_FLOATING_PANEL {
            let opened = self.window_layout.update(cx, |layout, cx| {
                layout.open_floating_panel(mod_id, window, cx)
            });
            return tell(match opened {
                true => Ok(()),
                false => Err(say_it_does_not_float(mod_id)),
            });
        }
        let say_it_is_nowhere = || {
            format!(
                "{name} can't run, because \"{mod_id}\" isn't on screen. Add it to layout.json, or \
                 open mod://{mod_id} in a tab"
            )
        };
        if let Some(act) = find_action_of_docked_panel(action) {
            let wanted = DockedEntryToFind::WithMod(mod_id);
            let is_there = self
                .window_layout
                .update(cx, |layout, cx| act(layout, wanted, cx));
            return tell(match is_there {
                true => Ok(()),
                false => Err(say_it_is_nowhere()),
            });
        }
        let Some(panel) = self.find_panel_on_screen(mod_id, cx) else {
            return tell(Err(say_it_is_nowhere()));
        };
        let name = name.to_string();
        let when_done = move |answer: Result<(), String>| {
            tell(answer.map_err(|error| {
                find_loop_error(&error).unwrap_or_else(|| format!("{name} failed: {error}"))
            }));
        };
        self.mod_runtime
            .run_action_of_view(&panel, action, arguments, Box::new(when_done), cx);
    }

    fn run_action_of_browser(
        &self,
        action: &str,
        cause: Cause,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let mut known = ACTIONS_OF_THE_BROWSER.iter();
        let Some((_, act)) = known.find(|(known, _)| *known == action) else {
            let names = list_names_of_browser_actions();
            return Err(say_what_there_is("the browser", action, &names));
        };
        let acted = self.browser.update(cx, |browser, cx| {
            // The shown tab, or one that a mod draws over it or beside it, which was clicked.
            let in_front = browser.read_tab_store().in_front();
            in_front.map_or(Ok(()), |tab| act(browser, tab, cause, window, cx))
        });
        acted.map_err(|error| format!("{NAME_OF_THE_BROWSER}.{action} failed: {error:#}"))
    }

    fn run_action_of_terminal(
        &self,
        action: &str,
        arguments: &Value,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let name = format!("{NAME_OF_TERMINALS}.{action}");
        let id = arguments[NAME_OF_THE_ID_OF_A_TERMINAL]
            .as_str()
            .ok_or_else(|| {
                format!(
                    "{name} must be told which terminal. Write {{ \"action\": \"{name}\", \
                 \"arguments\": {{ \"{NAME_OF_THE_ID_OF_A_TERMINAL}\": \"main\" }} }}"
                )
            })?;
        let terminals = self.terminals.read(cx);
        if !terminals.has_terminal(id) {
            return Err(format!(
                "{name} failed: {}",
                terminals.say_there_is_no_terminal(id)
            ));
        }
        let wanted = DockedEntryToFind::WithTerminal(id);
        if action == GIVE_KEYBOARD_TO_TERMINAL {
            // You can only type into what you see.
            self.window_layout
                .update(cx, |layout, cx| layout.show_docked_panel(wanted, cx));
            return self.terminals.update(cx, |terminals, cx| {
                terminals.give_keyboard_to_terminal(id, window, cx)
            });
        }
        let Some(act) = find_action_of_docked_panel(action) else {
            let names = list_names_of_terminal_actions();
            return Err(say_what_there_is("a terminal", action, &names));
        };
        let is_shown = self.window_layout.update(cx, |layout, cx| {
            act(layout, wanted, cx);
            layout.is_docked_panel_shown(wanted)
        });
        // You show a terminal to type into it.
        if is_shown && action != "hidePanel" {
            self.terminals.update(cx, |terminals, cx| {
                terminals.give_keyboard_to_terminal(id, window, cx)
            })?;
        }
        Ok(())
    }

    /// An action of a view is about what you see, so a hidden panel is shown first. Returns
    /// whether the mod is on screen now. A floating panel stays closed.
    fn bring_on_screen(&self, mod_id: &str, cx: &mut App) -> bool {
        self.find_panel_on_screen(mod_id, cx).is_some()
            || self.window_layout.update(cx, |layout, cx| {
                layout.show_docked_panel(DockedEntryToFind::WithMod(mod_id), cx)
            })
    }

    /// If it is in several panels, the first in `layout.json`. One in a tab counts while that
    /// is on screen.
    fn find_panel_on_screen(&self, mod_id: &str, cx: &App) -> Option<String> {
        let mut panels = self.window_layout.read(cx).panels_on_screen(cx).into_iter();
        Some(panels.find(|panel| panel.mod_id == mod_id)?.id.clone())
    }
}

/// The name of each action that a view mod can't have itself, and which mods the browser
/// gives it to.
pub fn list_actions_given_to_panels() -> impl Iterator<Item = (&'static str, &'static str)> {
    let of_docked =
        ACTIONS_OF_DOCKED_PANELS.map(|(name, _)| (name, "every mod in a row or column"));
    [(OPEN_FLOATING_PANEL, "every mod in \"floating\"")]
        .into_iter()
        .chain(of_docked)
}

fn list_names_of_browser_actions() -> Vec<String> {
    let about_tab = ACTIONS_OF_THE_BROWSER.iter().map(|(name, _)| name);
    let clearing = ACTIONS_OF_THE_BROWSER_THAT_CLEAR_WEBSITE_DATA
        .iter()
        .map(|(name, _)| name);
    let others = about_tab.chain(clearing).chain([&MAKE_DEFAULT_BROWSER]);
    others.map(|name| name.to_string()).collect()
}

fn list_names_of_terminal_actions() -> Vec<String> {
    let of_docked = ACTIONS_OF_DOCKED_PANELS.iter().map(|(name, _)| name);
    let names = [&GIVE_KEYBOARD_TO_TERMINAL].into_iter().chain(of_docked);
    names.map(|name| name.to_string()).collect()
}

fn find_website_data_to_clear(action: &str) -> Option<WebsiteData> {
    let mut known = ACTIONS_OF_THE_BROWSER_THAT_CLEAR_WEBSITE_DATA.into_iter();
    Some(known.find(|(known, _)| *known == action)?.1)
}

fn find_action_of_docked_panel(action: &str) -> Option<ActOnDockedPanel> {
    let mut known = ACTIONS_OF_DOCKED_PANELS.into_iter();
    Some(known.find(|(known, _)| *known == action)?.1)
}

/// Each action of a loop fails because the one that it ran did. Without this, each would add
/// its own words, and the window would list them all.
fn find_loop_error(error: &str) -> Option<String> {
    let (_, rest) = error.split_once(LOOP_DETECTED)?;
    let (asking_mod, _) = rest.split_once(REPEATS_CALLS)?;
    Some(format!("{LOOP_DETECTED}{asking_mod}{REPEATS_CALLS}"))
}

/// A mod's folder can have a dot in its name, but the name of a function can't.
fn split_name(name: &str) -> Result<(&str, &str), String> {
    let parts = name.rsplit_once('.');
    let parts = parts.filter(|(mod_id, action)| !mod_id.is_empty() && !action.is_empty());
    parts.ok_or_else(|| {
        format!(
            "{name:?} isn't an action. Write the name of a mod, a dot and the action, such as \
             \"history.reopenLastClosedTab\""
        )
    })
}

fn say_it_does_not_float(mod_id: &str) -> String {
    format!(
        "\"{mod_id}\" can't float yet. Add {{ \"mod\": \"{mod_id}\", \"width\": 440, \"height\": \
         520 }} to \"floating\" in layout.json"
    )
}

fn say_it_only_floats(mod_id: &str, action: &str) -> String {
    format!(
        "\"{mod_id}\" only floats, and {action} is for a panel in a row or column. Use \
         {mod_id}.{OPEN_FLOATING_PANEL}, or add {{ \"mod\": \"{mod_id}\", \"size\": 240 }} to a row \
         in layout.json"
    )
}

fn say_what_there_is(owner: &str, action: &str, names: &[String]) -> String {
    let names = match names.is_empty() {
        true => "none".into(),
        false => names.join(", "),
    };
    format!("{owner} has no action \"{action}\". It has: {names}")
}
