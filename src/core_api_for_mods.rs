//! The only door between JavaScript and the browser: the functions that mods
//! import from `core/tabs`, `core/data`, `core/theme`, `core/panel`,
//! `core/page`, `core/downloads`, `core/setup-folder`, `core/clipboard`, `core/secrets` and
//! `core/actions`. Only plain data goes through. Also
//! `core/component-library`, which is JavaScript that uses those. See
//! plans/03-tabs.md and plans/11-data-mods-plan.md.

mod component_library;
mod core_actions;
mod core_clipboard;
mod core_data;
mod core_downloads;
mod core_page;
mod core_panel;
mod core_secrets;
mod core_setup_folder;
mod core_theme;
mod core_window;
mod decisions;
mod events;

use crate::{
    actions::{ActionToRun, LaterOutcome},
    browser::{Browser, BrowserEvent, NewTab},
    causes::{Cause, Chain},
    data_mods::DataMods,
    downloads::{DownloadEvent, Downloads},
    layout::WindowLayout,
    mod_finder::{ModKind, PermissionOfMod},
    mod_runtime::{CallingMod, CoreApi},
    secrets_of_mods::SecretsOfMods,
    storage::Storage,
    tabs::{Certificate, CertificateProblem, Live, ShownInTab, Tab, TabId, TabStore},
    theme::Theme,
};
use anyhow::Result;
use component_library::COMPONENT_LIBRARY;
use core_actions::make_core_actions;
use core_clipboard::make_core_clipboard;
use core_data::{
    CODE_THAT_STARTS_DATA_MODS, make_core_data_for_data_mods, make_core_data_for_types,
    make_core_data_for_view_mods, make_run_data_mod, to_json, with_data_mods,
};
use core_downloads::make_core_downloads;
pub use core_page::list_highlight_colors;
use core_page::make_core_page;
use core_panel::make_core_panel;
use core_secrets::make_core_secrets;
use core_setup_folder::make_core_setup_folder;
use core_theme::make_core_theme;
use core_window::make_core_window;
use decisions::DataModsDecide;
use gpui::{AnyWindowHandle, App, Context, Entity, WeakEntity, Window};
use gpui_shell::{
    HostArguments, HostError, HostModule, HostObject, HostResult, HostValue, with_current_app,
};
use serde_json::Value;
use std::{
    cell::Cell,
    path::Path,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

const CORE_API_VERSION: &str = "1";

/// What WebKit can load by itself. With anything else it does nothing, and doesn't
/// say so.
const SCHEMES_OF_PAGES: [&str; 6] = ["https", "http", "file", "about", "data", "blob"];

const TYPES_FOR_CORE_TABS: &str = include_str!("../types/core-tabs.d.ts");

/// Runs an action for whoever the cause names, just after what happens now.
pub type RunAction = Rc<dyn Fn(ActionToRun, Cause, &mut App) -> LaterOutcome>;

/// What the functions for mods act on.
pub struct WhatModsActOn<'a> {
    pub browser: &'a Entity<Browser>,
    pub data_mods: &'a Entity<DataMods>,
    pub downloads: &'a Entity<Downloads>,
    pub storage: Storage,
    pub secrets: SecretsOfMods,
    pub theme: &'a Entity<Theme>,
    pub window_layout: &'a Entity<WindowLayout>,
    pub run_action: RunAction,
    pub setup_folder: &'a Path,
    pub window: AnyWindowHandle,
}

/// The functions for mods in one window.
pub fn core_api_for_mods(acts_on: WhatModsActOn) -> CoreApi {
    let WhatModsActOn {
        browser,
        data_mods,
        downloads,
        storage,
        secrets,
        theme,
        window_layout,
        run_action,
        setup_folder,
        window,
    } = acts_on;
    let make_caller = {
        let (browser, data_mods) = (browser.downgrade(), data_mods.downgrade());
        let (downloads, theme) = (downloads.downgrade(), theme.downgrade());
        let window_layout = window_layout.downgrade();
        let setup_folder: Rc<Path> = setup_folder.into();
        Rc::new(move |calling_mod| Caller {
            calling_mod,
            browser: browser.clone(),
            data_mods: data_mods.clone(),
            downloads: downloads.clone(),
            storage: storage.clone(),
            secrets: secrets.clone(),
            theme: theme.clone(),
            window_layout: window_layout.clone(),
            run_action: run_action.clone(),
            setup_folder: setup_folder.clone(),
            window,
            only_reads_in: Rc::default(),
            removes_highlights_at_end: Rc::default(),
        })
    };
    CoreApi {
        version: CORE_API_VERSION,
        make_modules_for: Box::new({
            let make_caller = make_caller.clone();
            move |calling_mod| {
                let caller = make_caller(calling_mod);
                let mut modules = vec![
                    make_core_tabs(caller.clone()),
                    make_core_page(caller.clone()),
                ];
                match caller.calling_mod.kind {
                    // These can't reach the core at all.
                    ModKind::Site => modules.clear(),
                    ModKind::View => modules.extend([
                        make_core_actions(caller.clone()),
                        make_core_clipboard(caller.clone()),
                        make_core_data_for_view_mods(&caller),
                        make_core_downloads(caller.clone()),
                        make_core_panel(caller.clone()),
                        make_core_secrets(caller.clone()),
                        make_core_setup_folder(caller.clone()),
                        make_core_theme(caller.clone()),
                        make_core_window(caller),
                    ]),
                    ModKind::Data => modules.extend([
                        make_core_actions(caller.clone()),
                        make_core_clipboard(caller.clone()),
                        make_core_data_for_data_mods(&caller),
                        make_core_secrets(caller.clone()),
                        make_run_data_mod(
                            &caller.calling_mod,
                            &caller.data_mods,
                            &caller.only_reads_in,
                        ),
                    ]),
                }
                modules
            }
        }),
        make_modules_for_types: Box::new(move |calling_mod| {
            let caller = make_caller(calling_mod);
            vec![
                make_core_actions(caller.clone()),
                make_core_clipboard(caller.clone()),
                make_core_data_for_types(&caller),
                make_core_downloads(caller.clone()),
                make_core_theme(caller.clone()),
                make_core_page(caller.clone()),
                make_core_panel(caller.clone()),
                make_core_secrets(caller.clone()),
                make_core_setup_folder(caller.clone()),
                make_core_window(caller.clone()),
                make_core_tabs(caller),
            ]
        }),
        code_that_starts_data_mods: CODE_THAT_STARTS_DATA_MODS,
        component_library: COMPONENT_LIBRARY,
    }
}

/// Lets data mods decide what the browser and the downloads box ask.
pub fn let_data_mods_decide(
    browser: &Entity<Browser>,
    downloads: &Entity<Downloads>,
    data_mods: &Entity<DataMods>,
    cx: &mut App,
) {
    let decider = DataModsDecide {
        browser: browser.downgrade(),
        downloads: downloads.downgrade(),
        data_mods: data_mods.downgrade(),
    };
    browser.update(cx, |browser, _| browser.set_decider(decider.clone()));
    downloads.update(cx, |downloads, _| downloads.set_decider(decider));
}

/// Tells the data mods that want to know what happened.
pub fn tell_data_mods(event: &BrowserEvent, data_mods: &Entity<DataMods>, cx: &mut App) {
    let (name, arguments) = events::describe_event(event);
    data_mods.update(cx, |data_mods, cx| {
        data_mods.tell_event(name, &to_json(&arguments), event.cause.chain(), cx);
    });
}

/// The same for a download that started or ended. A website began it, so no mod led to it.
pub fn tell_data_mods_about_download(
    event: &DownloadEvent,
    data_mods: &Entity<DataMods>,
    cx: &mut App,
) {
    let (name, arguments) = events::describe_download_event(event);
    data_mods.update(cx, |data_mods, cx| {
        data_mods.tell_event(name, &to_json(&arguments), &Chain::default(), cx);
    });
}

/// Call this once, when the tabs are back and data mods run.
pub fn tell_data_mods_that_the_browser_started(data_mods: &Entity<DataMods>, cx: &mut App) {
    data_mods.update(cx, |data_mods, cx| {
        let chain = Chain::default();
        data_mods.tell_event(events::BROWSER_STARTED, &Value::Null, &chain, cx);
    });
}

/// The files in `types/` are complete, so that people and editors can read them. But
/// gpui-shell writes `declare module` itself, so this leaves it out.
fn read_types_inside_module(file: &'static str) -> &'static str {
    let types = file
        .split_once('{')
        .and_then(|(_, rest)| rest.rsplit_once('}'));
    types.expect("a file in types/ has no `declare module`").0
}

fn make_core_tabs(caller: Caller) -> HostModule {
    HostModule::new("core/tabs")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_TABS))
        .function("getOpenTabs", {
            let caller = caller.clone();
            move |_| {
                caller.read_tabs(|tabs| {
                    let tabs: Vec<_> = tabs.tabs().iter().map(plain_tab).collect();
                    tabs.into()
                })
            }
        })
        .function("getShownTab", {
            let caller = caller.clone();
            move |_| {
                caller.read_tabs(|tabs| {
                    let shown = tabs.shown().and_then(|tab| tabs.tab(tab));
                    shown.map(plain_tab).into()
                })
            }
        })
        .function("getTabInFront", {
            let caller = caller.clone();
            move |_| {
                caller.read_tabs(|tabs| {
                    let in_front = tabs.in_front().and_then(|tab| tabs.tab(tab));
                    in_front.map(plain_tab).into()
                })
            }
        })
        .function(
            "putTabInFront",
            caller.request_for_tab("putTabInFront", |browser, tab, _, window, cx| {
                browser.put_in_front(tab, window, cx);
                Ok(())
            }),
        )
        .function("openTab", {
            let caller = caller.clone();
            move |arguments| {
                let url = read_address("openTab", arguments, 0)?;
                caller.refuse_without_permission_for_address("openTab", &url)?;
                let [show, opener, hidden_tab_kind, is_left_out_of_tab_lists] = read_options(
                    "openTab",
                    arguments,
                    1,
                    ["show", "openerId", "hiddenTabKind", "isLeftOutOfTabLists"],
                )?;
                let new_tab = NewTab {
                    show: read_switch("openTab", "show", show)?.unwrap_or(true),
                    opener: match opener {
                        None | Some(HostValue::Null) => None,
                        Some(opener) => Some(understand_tab_id("openTab", opener)?),
                    },
                    hidden_tab_kind: read_hidden_tab_kind("openTab", hidden_tab_kind)?,
                    is_left_out_of_tab_lists: read_switch(
                        "openTab",
                        "isLeftOutOfTabLists",
                        is_left_out_of_tab_lists,
                    )?
                    .unwrap_or(false),
                    ..NewTab::with_url(&url)
                };
                let id = new_tab.id.to_string();
                caller.request("openTab", move |browser, cause, window, cx| {
                    browser.open(new_tab, cause, window, cx)
                })?;
                Ok(id.into())
            }
        })
        .function("setHiddenTabKind", {
            let caller = caller.clone();
            move |arguments| {
                let tab = read_tab_id("setHiddenTabKind", arguments, 0)?;
                let hidden_tab_kind = read_hidden_tab_kind("setHiddenTabKind", arguments.get(1))?;
                caller.request("setHiddenTabKind", move |browser, _, _, cx| {
                    browser.set_hidden_tab_kind(tab, hidden_tab_kind, cx);
                    Ok(())
                })
            }
        })
        .function("setTabIsLeftOutOfTabLists", {
            let caller = caller.clone();
            move |arguments| {
                const FUNCTION: &str = "setTabIsLeftOutOfTabLists";
                let tab = read_tab_id(FUNCTION, arguments, 0)?;
                let is_left_out_of_tab_lists = match arguments.get(1) {
                    Some(HostValue::Bool(is_left_out)) => *is_left_out,
                    other => {
                        return Err(HostError::new(format!(
                            "{FUNCTION}() takes true or false after the tab's `id`, but got {}",
                            other.map_or("nothing".into(), |other| other.describe())
                        )));
                    }
                };
                caller.request(FUNCTION, move |browser, _, _, cx| {
                    browser.set_tab_is_left_out_of_tab_lists(tab, is_left_out_of_tab_lists, cx);
                    Ok(())
                })
            }
        })
        .function("showTab", {
            let caller = caller.clone();
            move |arguments| {
                let tab = read_tab_id("showTab", arguments, 0)?;
                let [focus_page] = read_options("showTab", arguments, 1, ["focusPage"])?;
                let focus_page = read_switch("showTab", "focusPage", focus_page)?.unwrap_or(true);
                caller.request("showTab", move |browser, cause, window, cx| {
                    browser.show(tab, focus_page, cause, window, cx);
                    Ok(())
                })
            }
        })
        .function(
            "loadTab",
            caller.request_for_tab("loadTab", |browser, tab, _, window, cx| {
                browser.load(tab, window, cx)
            }),
        )
        .function(
            "closeTab",
            caller.request_for_tab("closeTab", |browser, tab, cause, window, cx| {
                browser.close(tab, cause, window, cx);
                Ok(())
            }),
        )
        .function("navigateTab", {
            let caller = caller.clone();
            move |arguments| {
                let tab = read_tab_id("navigateTab", arguments, 0)?;
                let url = read_address("navigateTab", arguments, 1)?;
                caller.refuse_without_permission_for_address("navigateTab", &url)?;
                caller.request("navigateTab", move |browser, cause, window, cx| {
                    browser.navigate(tab, &url, cause, window, cx)
                })
            }
        })
        .function(
            "goBackInTab",
            caller.request_for_tab("goBackInTab", |browser, tab, cause, _, cx| {
                browser.back(tab, cause, cx);
                Ok(())
            }),
        )
        .function(
            "goForwardInTab",
            caller.request_for_tab("goForwardInTab", |browser, tab, cause, _, cx| {
                browser.forward(tab, cause, cx);
                Ok(())
            }),
        )
        .function(
            "reloadTab",
            caller.request_for_tab("reloadTab", |browser, tab, cause, window, cx| {
                browser.reload(tab, cause, window, cx)
            }),
        )
}

/// What a data mod may do without changing anything.
#[derive(Clone, Copy)]
enum OnlyReads {
    Query,
    Decision,
}

/// A mod, and what its calls act on.
#[derive(Clone)]
struct Caller {
    calling_mod: CallingMod,
    browser: WeakEntity<Browser>,
    data_mods: WeakEntity<DataMods>,
    downloads: WeakEntity<Downloads>,
    storage: Storage,
    secrets: SecretsOfMods,
    theme: WeakEntity<Theme>,
    window_layout: WeakEntity<WindowLayout>,
    run_action: RunAction,
    setup_folder: Rc<Path>,
    window: AnyWindowHandle,
    /// What a data mod does now if it may only read, like `render()`: a query or a
    /// decision.
    only_reads_in: Rc<Cell<Option<OnlyReads>>>,
    /// Whether something waits for this view mod to stop, to remove its highlights.
    removes_highlights_at_end: Rc<Cell<bool>>,
}

impl Caller {
    fn read_tabs(&self, read: impl FnOnce(&TabStore) -> HostValue) -> HostResult {
        with_app(|cx| {
            let browser = self
                .browser
                .upgrade()
                .ok_or_else(|| HostError::new("the browser is closing"))?;
            if self.calling_mod.kind == ModKind::Data {
                let (id, version) = (&self.calling_mod.id, self.calling_mod.version());
                let note = |data_mods: &mut DataMods, _: &mut Context<DataMods>| {
                    data_mods.note_that_facts_were_read(id, version);
                };
                self.data_mods.update(cx, note).ok();
            }
            Ok(read(browser.read(cx).read_tab_store()))
        })
    }

    /// Refuses a change while the mod is only meant to read, because it could cause
    /// the same reading again, forever.
    fn refuse_while_only_reading(&self, function: &str) -> Result<(), HostError> {
        let error = match self.only_reads_in.get() {
            _ if self.calling_mod.is_drawing() => {
                "while drawing. Call it from a click or another event."
            }
            Some(OnlyReads::Query) => "in a query. Call it from an action or event.",
            Some(OnlyReads::Decision) => {
                "in a decision. Call it from the event that comes after it."
            }
            None => return Ok(()),
        };
        Err(HostError::new(format!(
            "{function}() can't be used {error}"
        )))
    }

    /// The error says which line is missing, because an agent has to add it.
    fn refuse_without(&self, permission: PermissionOfMod, function: &str) -> Result<(), HostError> {
        if self.calling_mod.has_permission(permission) {
            return Ok(());
        }
        Err(HostError::new(format!(
            "{function}() needs \"{}\" in \"permissions\" of this mod's mod.json",
            permission.name()
        )))
    }

    /// Mods in a tab, at `mod://`, can be opened by every mod.
    fn refuse_without_permission_for_address(
        &self,
        function: &str,
        address: &str,
    ) -> Result<(), HostError> {
        match ShownInTab::at_address(address) {
            ShownInTab::Mod(_) => Ok(()),
            _ => self.refuse_without(PermissionOfMod::OpenAnyPage, function),
        }
    }

    /// Who asks, and what that came from. Fails if a data mod has nothing to do now, or
    /// if mods seem to set each other off without end.
    fn find_cause(&self, function: &str) -> Result<Cause, HostError> {
        let (id, version) = (&self.calling_mod.id, self.calling_mod.version());
        if self.calling_mod.kind == ModKind::View {
            return Ok(Cause::view_mod(id));
        }
        let chain = with_data_mods(&self.data_mods, |data_mods, _| {
            data_mods.what_may_change_things(id, version).cloned()
        })?;
        let chain = chain.ok_or_else(|| {
            HostError::new(format!(
                "{function}() works only until an action or event has finished. Call it in one, \
                 and `await` everything that it does"
            ))
        })?;
        chain
            .count_change()
            .map_err(|error| HostError::new(format!("{function}() failed: {error}")))?;
        Ok(Cause::data_mod(id, chain))
    }

    /// Asks the browser for a change. It runs just after the click or event,
    /// because it needs the window, which is in use until then.
    fn request(
        &self,
        function: &'static str,
        act: impl FnOnce(&mut Browser, Cause, &mut Window, &mut Context<Browser>) -> Result<()>
        + 'static,
    ) -> HostResult {
        self.refuse_while_only_reading(function)?;
        let cause = self.find_cause(function)?;
        let Self {
            calling_mod,
            browser,
            window,
            ..
        } = self.clone();
        with_app(|cx| {
            cx.defer(move |cx| {
                // Either may have gone, if the window is closing.
                let result = window.update(cx, |_, window, cx| {
                    browser.update(cx, |browser, cx| act(browser, cause, window, cx))
                });
                if let Ok(Ok(Err(error))) = result {
                    calling_mod.report_failure(format!("{function}() failed: {error:#}"));
                }
            });
            Ok(HostValue::Null)
        })
    }

    /// A function whose only argument is a tab's ID.
    fn request_for_tab(
        &self,
        function: &'static str,
        act: fn(&mut Browser, TabId, Cause, &mut Window, &mut Context<Browser>) -> Result<()>,
    ) -> impl Fn(&HostArguments) -> HostResult + 'static {
        let caller = self.clone();
        move |arguments| {
            let tab = read_tab_id(function, arguments, 0)?;
            caller.request(function, move |browser, cause, window, cx| {
                act(browser, tab, cause, window, cx)
            })
        }
    }
}

/// The likely reason comes first. Nothing here works while a file loads.
const BUSY: &str = "this can't be used outside a function, while a file loads. Call it in a \
                    function, such as an action or render()";

fn with_app(act: impl FnOnce(&mut App) -> HostResult) -> HostResult {
    with_current_app(act).unwrap_or_else(|| Err(HostError::new(BUSY)))
}

/// These two refuse nonsense at once, while the file and line that asked are still
/// known. Whether the tab is still open is up to the browser.
fn read_tab_id(
    function: &str,
    arguments: &HostArguments,
    index: usize,
) -> Result<TabId, HostError> {
    understand_tab_id(function, arguments.value(index)?)
}

fn understand_tab_id(function: &str, id: &HostValue) -> Result<TabId, HostError> {
    let text = id.as_str();
    text.and_then(TabId::from_text).ok_or_else(|| {
        let got = text.map_or(id.describe().to_string(), |text| format!("{text:?}"));
        HostError::new(format!(
            "{function}() needs the `id` of a tab, but got {got}"
        ))
    })
}

/// The optional object with options, in the order of `names`. Refuses other names,
/// because nobody would notice a misspelled one.
fn read_options<'a, const COUNT: usize>(
    function: &str,
    arguments: &'a HostArguments,
    index: usize,
    names: [&str; COUNT],
) -> Result<[Option<&'a HostValue>; COUNT], HostError> {
    let options = match arguments.get(index) {
        None | Some(HostValue::Null) => return Ok([None; COUNT]),
        Some(HostValue::Object(options)) => options,
        Some(other) => {
            return Err(HostError::new(format!(
                "{function}() takes its options as one object, but got {}",
                other.describe()
            )));
        }
    };
    let mut given = options.iter().map(|(name, _)| name);
    if let Some(unknown) = given.find(|name| !names.contains(&name.as_str())) {
        return Err(HostError::new(format!(
            "{function}() has no option \"{unknown}\". It has: {}",
            names.join(", ")
        )));
    }
    Ok(names.map(|name| {
        let option = options.iter().find(|(known, _)| known == name);
        option.map(|(_, value)| value)
    }))
}

/// An option that is `true` or `false`. `None` if it was left out.
fn read_switch(
    function: &str,
    name: &str,
    option: Option<&HostValue>,
) -> Result<Option<bool>, HostError> {
    match option {
        None | Some(HostValue::Null) => Ok(None),
        Some(HostValue::Bool(is_on)) => Ok(Some(*is_on)),
        Some(other) => Err(HostError::new(format!(
            "`{name}` of {function}() is true or false, but got {}",
            other.describe()
        ))),
    }
}

/// Of something that a tab can show: a page, or a mod, such as `mod://bookmarks-page`.
fn read_address(
    function: &str,
    arguments: &HostArguments,
    index: usize,
) -> Result<String, HostError> {
    let text = arguments.string(index)?;
    if is_address_of_page(text) || matches!(ShownInTab::at_address(text), ShownInTab::Mod(_)) {
        return Ok(text.into());
    }
    Err(HostError::new(format!(
        "{function}() needs a full address, such as \"https://example.com\", but got {text:?}"
    )))
}

/// A website may lead there too.
fn is_address_of_page(text: &str) -> bool {
    Url::parse(text).is_ok_and(|url| SCHEMES_OF_PAGES.contains(&url.scheme()))
}

fn plain_tab(tab: &Tab) -> HostValue {
    let live = match tab.live {
        Live::NotLoadedYet => "none",
        Live::Loading => "loading",
        Live::Ready => "ready",
        Live::Unloaded => "unloaded",
    };
    let plain = HostObject::new()
        .field("id", tab.id.to_string())
        .field("title", tab.title.as_str())
        .field("url", tab.url.as_str())
        .field("live", live)
        .field("canGoBack", tab.can_go_back)
        .field("canGoForward", tab.can_go_forward)
        .field("openedAt", milliseconds(tab.opened_at))
        .field("isLeftOutOfTabLists", tab.is_left_out_of_tab_lists);
    let plain = match tab.last_viewed_at {
        Some(time) => plain.field("lastViewedAt", milliseconds(time)),
        None => plain,
    };
    let plain = match tab.opener {
        Some(opener) => plain.field("openerId", opener.to_string()),
        None => plain,
    };
    let plain = match &tab.certificate {
        Some(certificate) => plain.field("certificate", plain_certificate(certificate)),
        None => plain,
    };
    match &tab.hidden_tab_kind {
        Some(hidden_tab_kind) => plain.field("hiddenTabKind", hidden_tab_kind.as_str()),
        None => plain,
    }
    .into()
}

fn plain_certificate(certificate: &Certificate) -> HostValue {
    let problem = certificate.problem.map(|problem| match problem {
        CertificateProblem::Expired => "expired",
        CertificateProblem::NotYetValid => "notYetValid",
        CertificateProblem::WrongWebsite => "wrongWebsite",
        CertificateProblem::NotTrusted => "notTrusted",
        CertificateProblem::Revoked => "revoked",
        CertificateProblem::Other => "other",
    });
    let websites = certificate.websites.iter();
    let websites = websites.map(|website| HostValue::from(website.as_str()));
    let time =
        |time: Option<SystemTime>| time.map_or(HostValue::Null, |time| milliseconds(time).into());
    HostObject::new()
        .field("problem", problem.map_or(HostValue::Null, HostValue::from))
        .field("issuedTo", certificate.issued_to.as_str())
        .field("issuedBy", certificate.issued_by.as_str())
        .field("websites", HostValue::Array(websites.collect()))
        .field("validFrom", time(certificate.valid_from))
        .field("validUntil", time(certificate.valid_until))
        .into()
}

/// A tab's `hiddenTabKind`: text, or `null` or nothing for none.
pub(crate) fn read_hidden_tab_kind(
    function: &str,
    hidden_tab_kind: Option<&HostValue>,
) -> Result<Option<String>, HostError> {
    match hidden_tab_kind {
        None | Some(HostValue::Null) => Ok(None),
        Some(HostValue::Str(hidden_tab_kind)) => Ok(Some(hidden_tab_kind.to_string())),
        Some(other) => Err(HostError::new(format!(
            "{function}() takes a hiddenTabKind as text, or null for none, but got {}",
            other.describe()
        ))),
    }
}

fn milliseconds(time: SystemTime) -> f64 {
    let since_1970 = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since_1970.as_millis() as f64
}
