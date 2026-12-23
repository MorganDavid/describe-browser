//! The only door between JavaScript and the browser: the functions that mods
//! import from `core/tabs` and `core/data`. Only plain data goes through. See
//! docs/03-tabs.md and docs/11-data-mods-plan.md.

mod core_data;
mod core_mac;
mod core_page;
mod core_panels;
mod decisions;
mod events;

use crate::{
    browser::{Browser, BrowserEvent, NewTab},
    causes::{Cause, Chain},
    data_mods::DataMods,
    layout::WindowLayout,
    mod_finder::ModKind,
    mod_runtime::{CallingMod, CoreApi},
    notifications::NotificationCenter,
    permissions::Permission,
    storage::Storage,
    tabs::{Live, Tab, TabId, TabStore},
};
use anyhow::Result;
use core_data::{
    CODE_THAT_STARTS_DATA_MODS, make_core_data_for_data_mods, make_core_data_for_types,
    make_core_data_for_view_mods, make_run_data_mod, to_json, with_data_mods,
};
use core_mac::{make_core_clipboard, make_core_notifications};
use core_page::make_core_page;
use core_panels::make_core_panels;
use decisions::DataModsDecide;
use gpui::{AnyWindowHandle, App, Context, Entity, WeakEntity, Window};
use gpui_shell::{
    HostArguments, HostError, HostModule, HostObject, HostResult, HostValue, with_current_app,
};
use serde_json::Value;
use std::{
    cell::Cell,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};
use url::Url;

const CORE_API_VERSION: &str = "1";

/// What WebKit can load by itself. With anything else it does nothing, and doesn't
/// say so.
const SCHEMES_OF_PAGES: [&str; 6] = ["https", "http", "file", "about", "data", "blob"];

const TYPES_FOR_CORE_TABS: &str = r#"
  /** A copy of what the browser knows about a tab. Changing it does nothing. */
  export interface Tab {
    /** A GUID. Permanent, and never used for another tab. */
    readonly id: string;
    /** Empty until the page has one. */
    readonly title: string;
    readonly url: string;
    /**
     * `none`: the tab is from before the browser was closed, and its page loads when
     * it is shown.
     */
    readonly live: "none" | "loading" | "ready";
    /** In milliseconds, like `Date.now()`. */
    readonly openedAt: number;
    /** When the tab was last on screen, in milliseconds. Missing if it never was. */
    readonly lastViewedAt?: number;
    /**
     * The `id` of the tab it was opened from, which may have closed since. Missing if
     * there is none, and after a restart.
     */
    readonly openerId?: string;
    /** How large its page is drawn. 1 is normal. See `setPageZoom` in `core/page`. */
    readonly zoom: number;
  }

  // These work anywhere. Your view draws again by itself when tabs change.

  /** Every open tab, in the order they were opened. */
  export function getOpenTabs(): readonly Tab[];
  /** The tab on screen, or `null` if none is open. */
  export function getShownTab(): Tab | null;

  // These work in clicks, and in the actions and events of a data mod, but not while
  // drawing. The change happens just after the event, so reading tabs before then shows the old
  // state. An ID of a tab that has gone does nothing. Text that isn't an ID, or
  // isn't a full address, is an error.

  /**
   * Opens a tab and shows it. `url` is a full address: "https://example.com", not "example.com".
   * Returns the tab's `id`, though `getOpenTabs()` doesn't have it until later.
   */
  export function openTab(url: string, options?: {
    /** `false` loads it in the background. Default: `true`. */
    show?: boolean,
    /** The `id` of the tab it is opened from. */
    openerId?: string | null,
  }): string;
  export function showTab(id: string, options?: {
    /** `false` leaves the keyboard where it is. Default: `true`, so the page gets it. */
    focusPage?: boolean,
  }): void;
  /** Loads the page of a tab that is `none`, without showing it. */
  export function loadTab(id: string): void;
  /** If the tab is on screen, the most recently viewed one is shown next. */
  export function closeTab(id: string): void;
  /** Loads a full address in a tab. */
  export function navigateTab(id: string, url: string): void;
  export function goBackInTab(id: string): void;
  export function goForwardInTab(id: string): void;
  export function reloadTab(id: string): void;
"#;

/// The functions for mods in `window`. They all act on these.
pub fn core_api_for_mods(
    browser: &Entity<Browser>,
    layout: &Entity<WindowLayout>,
    data_mods: &Entity<DataMods>,
    storage: Storage,
    notification_center: Rc<dyn NotificationCenter>,
    window: AnyWindowHandle,
) -> CoreApi {
    let make_caller = {
        let (browser, data_mods) = (browser.downgrade(), data_mods.downgrade());
        let layout = layout.downgrade();
        Rc::new(move |calling_mod| Caller {
            calling_mod,
            browser: browser.clone(),
            layout: layout.clone(),
            data_mods: data_mods.clone(),
            storage: storage.clone(),
            window,
            only_reads_in: Rc::default(),
        })
    };
    let make_modules_for_all_mods = Rc::new(move |caller: &Caller| {
        vec![
            make_core_clipboard(caller),
            make_core_notifications(caller, &notification_center),
            make_core_page(caller),
            make_core_panels(caller),
            make_core_tabs(caller.clone()),
        ]
    });
    CoreApi {
        version: CORE_API_VERSION,
        make_modules_for: Box::new({
            let make_caller = make_caller.clone();
            let make_shared = make_modules_for_all_mods.clone();
            move |calling_mod| {
                let caller = make_caller(calling_mod);
                let mut modules = make_shared(&caller);
                match caller.calling_mod.kind {
                    ModKind::View => modules.push(make_core_data_for_view_mods(&caller)),
                    ModKind::Data => modules.extend([
                        make_core_data_for_data_mods(&caller),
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
            let mut modules = make_modules_for_all_mods(&caller);
            modules.push(make_core_data_for_types(&caller));
            modules
        }),
        code_that_starts_data_mods: CODE_THAT_STARTS_DATA_MODS,
    }
}

/// Lets data mods decide what the browser asks.
pub fn let_data_mods_decide(browser: &Entity<Browser>, data_mods: &Entity<DataMods>, cx: &mut App) {
    let decider = DataModsDecide {
        browser: browser.downgrade(),
        data_mods: data_mods.downgrade(),
    };
    browser.update(cx, |browser, _| browser.set_decider(decider));
}

/// Tells the data mods that want to know what happened.
pub fn tell_data_mods(event: &BrowserEvent, data_mods: &Entity<DataMods>, cx: &mut App) {
    let (name, arguments) = events::describe_event(event);
    data_mods.update(cx, |data_mods, cx| {
        data_mods.tell_event(name, &to_json(&arguments), event.cause.chain(), cx);
    });
}

/// Call this once, when the tabs are back and data mods run.
pub fn tell_data_mods_that_the_browser_started(data_mods: &Entity<DataMods>, cx: &mut App) {
    data_mods.update(cx, |data_mods, cx| {
        let chain = Chain::default();
        data_mods.tell_event(events::BROWSER_STARTED, &Value::Null, &chain, cx);
    });
}

fn make_core_tabs(caller: Caller) -> HostModule {
    HostModule::new("core/tabs")
        .declarations(TYPES_FOR_CORE_TABS)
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
        .function("openTab", {
            let caller = caller.clone();
            move |arguments| {
                let url = read_address("openTab", arguments, 0)?;
                let [show, opener] = read_options("openTab", arguments, 1, ["show", "openerId"])?;
                let new_tab = NewTab {
                    show: read_switch("openTab", "show", show)?.unwrap_or(true),
                    opener: match opener {
                        None | Some(HostValue::Null) => None,
                        Some(opener) => Some(understand_tab_id("openTab", opener)?),
                    },
                    ..NewTab::with_url(&url)
                };
                let id = new_tab.id.to_string();
                caller.request("openTab", move |browser, cause, window, cx| {
                    browser.open(new_tab, cause, window, cx)
                })?;
                Ok(id.into())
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
    layout: WeakEntity<WindowLayout>,
    data_mods: WeakEntity<DataMods>,
    storage: Storage,
    window: AnyWindowHandle,
    /// What a data mod does now if it may only read, like `render()`: a query or a
    /// decision.
    only_reads_in: Rc<Cell<Option<OnlyReads>>>,
}

impl Caller {
    fn read_tabs(&self, read: impl FnOnce(&TabStore) -> HostValue) -> HostResult {
        self.read_facts(&self.browser, |browser| read(browser.read_tab_store()))
    }

    /// For what changes while the browser runs, so that queries that read it run again.
    fn read_facts<Owner: 'static>(
        &self,
        owner: &WeakEntity<Owner>,
        read: impl FnOnce(&Owner) -> HostValue,
    ) -> HostResult {
        with_app(|cx| {
            let owner = owner
                .upgrade()
                .ok_or_else(|| HostError::new("the browser is closing"))?;
            if self.calling_mod.kind == ModKind::Data {
                let (id, version) = (&self.calling_mod.id, self.calling_mod.version());
                let note = |data_mods: &mut DataMods, _: &mut Context<DataMods>| {
                    data_mods.note_that_facts_were_read(id, version);
                };
                self.data_mods.update(cx, note).ok();
            }
            Ok(read(owner.read(cx)))
        })
    }

    /// Refuses what you haven't allowed, and says how to ask for it.
    fn refuse_without(&self, function: &str, permission: &Permission) -> Result<(), HostError> {
        if self.calling_mod.may(permission) {
            return Ok(());
        }
        Err(HostError::new(format!(
            "{function}() works only if the mod may {permission}. Add {:?} to \"needs\" in its \
             mod.json, and allow it in the window",
            permission.as_written()
        )))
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

    /// Asks the browser for a change.
    fn request(
        &self,
        function: &'static str,
        act: impl FnOnce(&mut Browser, Cause, &mut Window, &mut Context<Browser>) -> Result<()>
        + 'static,
    ) -> HostResult {
        self.request_from(function, &self.browser, act)
    }

    /// Asks for a change. It runs just after the click or event, because it needs the
    /// window, which is in use until then.
    fn request_from<Owner: 'static>(
        &self,
        function: &'static str,
        owner: &WeakEntity<Owner>,
        act: impl FnOnce(&mut Owner, Cause, &mut Window, &mut Context<Owner>) -> Result<()> + 'static,
    ) -> HostResult {
        self.refuse_while_only_reading(function)?;
        let cause = self.find_cause(function)?;
        let (calling_mod, window, owner) = (self.calling_mod.clone(), self.window, owner.clone());
        with_app(|cx| {
            cx.defer(move |cx| {
                // Either may have gone, if the window is closing.
                let result = window.update(cx, |_, window, cx| {
                    owner.update(cx, |owner, cx| act(owner, cause, window, cx))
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

fn read_address(
    function: &str,
    arguments: &HostArguments,
    index: usize,
) -> Result<String, HostError> {
    let text = arguments.string(index)?;
    if is_address_of_page(text) {
        return Ok(text.into());
    }
    Err(HostError::new(format!(
        "{function}() needs a full address, such as \"https://example.com\", but got {text:?}"
    )))
}

fn is_address_of_page(text: &str) -> bool {
    Url::parse(text).is_ok_and(|url| SCHEMES_OF_PAGES.contains(&url.scheme()))
}

fn plain_tab(tab: &Tab) -> HostValue {
    let live = match tab.live {
        Live::NotLoadedYet => "none",
        Live::Loading => "loading",
        Live::Ready => "ready",
    };
    let plain = HostObject::new()
        .field("id", tab.id.to_string())
        .field("title", tab.title.as_str())
        .field("url", tab.url.as_str())
        .field("live", live)
        .field("openedAt", milliseconds(tab.opened_at))
        .field("zoom", tab.zoom);
    let plain = match tab.last_viewed_at {
        Some(time) => plain.field("lastViewedAt", milliseconds(time)),
        None => plain,
    };
    match tab.opener {
        Some(opener) => plain.field("openerId", opener.to_string()),
        None => plain,
    }
    .into()
}

fn milliseconds(time: SystemTime) -> f64 {
    let since_1970 = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since_1970.as_millis() as f64
}
