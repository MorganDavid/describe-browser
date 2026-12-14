//! Every action there is, by its name: what the browser, data mods and view mods can do
//! when you ask for it. It knows whether an action needs arguments, and who runs it. It
//! knows no keys. See docs/15-shortcuts-plan.md.

use crate::{
    browser::{Browser, ZoomChange},
    causes::Cause,
    data_mods::DataMods,
    layout::WindowLayout,
    mod_finder::{ModFinder, ModKind, NAME_OF_THE_BROWSER},
    mod_runtime::ModRuntime,
    tabs::TabId,
};
use futures::channel::oneshot;
use gpui::{AnyWindowHandle, App, Context, Entity, Task, Window};
use serde_json::Value;
use std::{fmt, rc::Rc};

/// What the browser can do without any mod, so that you can always close a tab and go
/// back. Each is about the tab on screen, and does nothing without one.
const ACTIONS_OF_THE_BROWSER: [(&str, ActOnTab); 7] = [
    ("closeShownTab", |browser, tab, window, cx| {
        browser.close(tab, Cause::browser(), window, cx);
        Ok(())
    }),
    ("goBack", |browser, tab, _, cx| {
        browser.back(tab, Cause::browser(), cx);
        Ok(())
    }),
    ("goForward", |browser, tab, _, cx| {
        browser.forward(tab, Cause::browser(), cx);
        Ok(())
    }),
    ("reloadPage", |browser, tab, window, cx| {
        browser.reload(tab, Cause::browser(), window, cx)
    }),
    ("zoomIn", |browser, tab, _, _| {
        browser.zoom(tab, ZoomChange::In);
        Ok(())
    }),
    ("zoomOut", |browser, tab, _, _| {
        browser.zoom(tab, ZoomChange::Out);
        Ok(())
    }),
    ("resetZoom", |browser, tab, _, _| {
        browser.zoom(tab, ZoomChange::Reset);
        Ok(())
    }),
];

/// The browser gives this one to every view mod in `floating` in `layout.json`. The mod
/// can't have it itself, because its own run only while it is on screen.
pub const OPEN_FLOATING_PANEL: &str = "openFloatingPanel";
/// The browser gives this one to every view mod in a row or column in `layout.json`, for the
/// same reason.
pub const SHOW_OR_HIDE_PANEL: &str = "showOrHidePanel";

type ActOnTab = fn(&mut Browser, TabId, &mut Window, &mut Context<Browser>) -> anyhow::Result<()>;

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
type Outcome = Result<(), WhyItDidNotRun>;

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

#[derive(Clone)]
pub struct Actions {
    browser: Entity<Browser>,
    data_mods: Entity<DataMods>,
    mod_runtime: Rc<ModRuntime>,
    window_layout: Entity<WindowLayout>,
    mod_finder: ModFinder,
    window: AnyWindowHandle,
}

impl Actions {
    pub fn new(
        browser: Entity<Browser>,
        data_mods: Entity<DataMods>,
        mod_runtime: Rc<ModRuntime>,
        window_layout: Entity<WindowLayout>,
        mod_finder: ModFinder,
        window: AnyWindowHandle,
    ) -> Self {
        Self {
            browser,
            data_mods,
            mod_runtime,
            window_layout,
            mod_finder,
            window,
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

    fn find_action(&self, name: &str, cx: &App) -> Result<FoundAction, String> {
        let (mod_id, action) = split_name(name)?;
        if mod_id == NAME_OF_THE_BROWSER {
            let names = ACTIONS_OF_THE_BROWSER.map(|(known, _)| known.to_string());
            return match names.iter().any(|known| known == action) {
                true => Ok(FoundAction::Exists {
                    needs_arguments: false,
                }),
                false => Err(say_what_there_is("the browser", action, &names)),
            };
        }
        let data_mods = self.data_mods.read(cx);
        let is_data_mod = data_mods.installed().any(|installed| installed == mod_id);
        if action == OPEN_FLOATING_PANEL && self.window_layout.read(cx).can_float(mod_id) {
            return Ok(FoundAction::Exists {
                needs_arguments: false,
            });
        }
        if action == SHOW_OR_HIDE_PANEL {
            let layout = self.window_layout.read(cx);
            if layout.has_docked_panel(mod_id) {
                return Ok(FoundAction::Exists {
                    needs_arguments: false,
                });
            }
            if layout.can_float(mod_id) {
                return Err(say_it_only_floats(mod_id));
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
        let kind = self.find_kind(mod_id);
        if action == OPEN_FLOATING_PANEL && kind == Some(ModKind::View) {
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
        let installed = self.mod_finder.list_mods();
        if !installed.contains(mod_id) {
            let installed: Vec<_> = installed.into_iter().collect();
            return Err(format!(
                "there is no mod \"{mod_id}\". Installed: {}",
                installed.join(", ")
            ));
        }
        match kind {
            Some(ModKind::Site) => Err(format!(
                "\"{mod_id}\" is a site mod, and those have no actions"
            )),
            _ => Ok(FoundAction::CannotTellNow),
        }
    }

    fn find_kind(&self, mod_id: &str) -> Option<ModKind> {
        let copies = self.mod_finder.find_mod_folders(mod_id);
        Some(copies.iter().flatten().next()?.kind)
    }

    /// Runs an action just after what happens now, because that is using the window. Keep
    /// what this returns, or detach it.
    pub fn run_action(&self, runs: ActionToRun, cx: &mut App) -> LaterOutcome {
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
                    // Whatever it does should be about the tab that is really next.
                    this.browser.update(cx, |browser, cx| {
                        browser.stop_waiting_for_next_tab(window, cx);
                    });
                    this.pass_on(&name, arguments, sender, window, cx);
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

    fn pass_on(
        &self,
        name: &str,
        arguments: Value,
        sender: oneshot::Sender<Outcome>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Nobody may be listening any more.
        let tell_outcome = move |outcome| {
            sender.send(outcome).ok();
        };
        let is_closed = split_name(name).is_ok_and(|(mod_id, action)| {
            let is_about_its_panel = [OPEN_FLOATING_PANEL, SHOW_OR_HIDE_PANEL].contains(&action);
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
        let tell = move |outcome: Result<(), String>| {
            tell_outcome(outcome.map_err(WhyItDidNotRun::Failed));
        };
        let (mod_id, action) = match split_name(name) {
            Ok(parts) => parts,
            Err(error) => return tell(Err(error)),
        };
        if mod_id == NAME_OF_THE_BROWSER {
            return tell(self.run_action_of_browser(action, window, cx));
        }
        let is_data_mod = {
            let mut installed = self.data_mods.read(cx).installed();
            installed.any(|installed| installed == mod_id)
        };
        if is_data_mod {
            let when_done = move |answer: Result<Value, String>| tell(answer.map(|_| ()));
            return self.data_mods.update(cx, |data_mods, cx| {
                data_mods.run_action(mod_id, action, arguments, when_done, cx);
            });
        }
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
            format!("{name} can't run, because \"{mod_id}\" isn't on screen. Add it to layout.json")
        };
        if action == SHOW_OR_HIDE_PANEL {
            let is_there = self.window_layout.update(cx, |layout, cx| {
                layout.show_or_hide_docked_panel(mod_id, cx)
            });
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
            tell(answer.map_err(|error| format!("{name} failed: {error}")));
        };
        self.mod_runtime
            .run_action_of_view(&panel, action, arguments, Box::new(when_done), cx);
    }

    fn run_action_of_browser(
        &self,
        action: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<(), String> {
        let mut known = ACTIONS_OF_THE_BROWSER.iter();
        let Some((_, act)) = known.find(|(known, _)| *known == action) else {
            let names = ACTIONS_OF_THE_BROWSER.map(|(known, _)| known.to_string());
            return Err(say_what_there_is("the browser", action, &names));
        };
        let acted = self.browser.update(cx, |browser, cx| {
            let shown = browser.read_tab_store().shown();
            shown.map_or(Ok(()), |tab| act(browser, tab, window, cx))
        });
        acted.map_err(|error| format!("{NAME_OF_THE_BROWSER}.{action} failed: {error:#}"))
    }

    /// An action of a view is about what you see, so a hidden panel is shown first. Returns
    /// whether the mod is on screen now. A floating panel stays closed.
    fn bring_on_screen(&self, mod_id: &str, cx: &mut App) -> bool {
        self.find_panel_on_screen(mod_id, cx).is_some()
            || self
                .window_layout
                .update(cx, |layout, cx| layout.show_docked_panel(mod_id, cx))
    }

    /// If it is in several panels, the first in `layout.json`.
    fn find_panel_on_screen(&self, mod_id: &str, cx: &App) -> Option<String> {
        let mut panels = self.window_layout.read(cx).panels_on_screen().into_iter();
        Some(panels.find(|panel| panel.mod_id == mod_id)?.id.clone())
    }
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

fn say_it_only_floats(mod_id: &str) -> String {
    format!(
        "\"{mod_id}\" only floats, and {SHOW_OR_HIDE_PANEL} is for a panel in a row or column. Use \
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
