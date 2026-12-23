//! Every action there is, by its name: what the browser, data mods and view mods can do
//! when you ask for it. It knows whether an action needs arguments, and who runs it. It
//! knows no keys. See docs/15-shortcuts-plan.md.

use crate::{
    browser::Browser,
    causes::Cause,
    data_mods::DataMods,
    layout::WindowLayout,
    mod_finder::{ModFinder, ModKind, NAME_OF_THE_BROWSER},
    mod_runtime::ModRuntime,
    tabs::TabId,
};
use futures::channel::oneshot;
use gpui::{AnyWindowHandle, App, Context, Entity, Window};
use serde_json::Value;
use std::rc::Rc;

/// What the browser can do without any mod, so that you can always close a tab and go
/// back. Each is about the tab on screen, and does nothing without one.
const ACTIONS_OF_THE_BROWSER: [(&str, ActOnTab); 4] = [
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
];

type ActOnTab = fn(&mut Browser, TabId, &mut Window, &mut Context<Browser>) -> anyhow::Result<()>;

/// How a mod describes one of its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferedAction {
    pub name: String,
    /// Whether it can't run without any.
    pub needs_arguments: bool,
}

/// What is known about an action without running it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoundAction {
    Exists {
        needs_arguments: bool,
    },
    /// Its mod is installed but doesn't run now, so nobody knows what it offers.
    CannotTellNow,
}

/// `Err` says why it didn't work. Canceled if its mod stopped before it was done.
pub type LaterOutcome = oneshot::Receiver<Result<(), String>>;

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

    /// Looks for an action by its full name, such as `history.reopenLastClosedTab`. The
    /// error says what there is instead.
    pub fn find_action(&self, name: &str, cx: &App) -> Result<FoundAction, String> {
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
        let copies = self.mod_finder.find_mod_folders(mod_id);
        match copies.iter().flatten().next() {
            Some(found_mod) if found_mod.kind == ModKind::Site => Err(format!(
                "\"{mod_id}\" is a site mod, and those have no actions"
            )),
            _ => Ok(FoundAction::CannotTellNow),
        }
    }

    /// Runs an action just after what happens now, because that is using the window.
    /// `arguments` is an object, or `Null` for none.
    pub fn run_action(&self, name: &str, arguments: Value, cx: &mut App) -> LaterOutcome {
        let (sender, outcome) = oneshot::channel();
        let (this, name) = (self.clone(), name.to_string());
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
        outcome
    }

    fn pass_on(
        &self,
        name: &str,
        arguments: Value,
        sender: oneshot::Sender<Result<(), String>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Nobody may be listening any more.
        let tell = move |outcome| {
            sender.send(outcome).ok();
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
        let Some(panel) = self.find_panel_on_screen(mod_id, cx) else {
            return tell(Err(format!(
                "{name} can't run, because \"{mod_id}\" isn't on screen. Add it to layout.json"
            )));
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

fn say_what_there_is(owner: &str, action: &str, names: &[String]) -> String {
    let names = match names.is_empty() {
        true => "none".into(),
        false => names.join(", "),
    };
    format!("{owner} has no action \"{action}\". It has: {names}")
}
