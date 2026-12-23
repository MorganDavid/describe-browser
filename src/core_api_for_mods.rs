//! The only door between JavaScript and the browser: the functions that mods
//! import from `core/tabs` and `core/data`. Only plain data goes through. See
//! docs/03-tabs.md and docs/11-data-mods-plan.md.

mod core_data;

use crate::{
    browser::Browser,
    data_mods::DataMods,
    mod_finder::ModKind,
    mod_runtime::{CallingMod, CoreApi},
    storage::Storage,
    tabs::{Live, Tab, TabId, TabStore},
};
use anyhow::Result;
use core_data::{
    CODE_THAT_STARTS_DATA_MODS, make_core_data_for_data_mods, make_core_data_for_types,
    make_core_data_for_view_mods, make_run_data_mod,
};
use gpui::{AnyWindowHandle, App, Context, Entity, WeakEntity, Window};
use gpui_shell::{
    HostArguments, HostError, HostModule, HostObject, HostResult, HostValue, with_current_app,
};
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
  }

  // These work anywhere. Your view draws again by itself when tabs change.

  /** Every open tab, in the order they were opened. */
  export function getOpenTabs(): readonly Tab[];
  /** The tab on screen, or `null` if none is open. */
  export function getShownTab(): Tab | null;

  // These work in clicks and other events, but not while drawing. The change
  // happens just after the event, so reading tabs before then shows the old
  // state. An ID of a tab that has gone does nothing. Text that isn't an ID, or
  // isn't a full address, is an error.

  /** Opens a tab and shows it. `url` is a full address: "https://example.com", not "example.com". */
  export function openTab(url: string): void;
  export function showTab(id: string): void;
  /** If the tab is on screen, the most recently viewed one is shown next. */
  export function closeTab(id: string): void;
  /** Loads a full address in a tab. */
  export function navigateTab(id: string, url: string): void;
  export function goBackInTab(id: string): void;
  export function goForwardInTab(id: string): void;
  export function reloadTab(id: string): void;
"#;

/// The functions for mods in `window`. They all act on these three.
pub fn core_api_for_mods(
    browser: &Entity<Browser>,
    data_mods: &Entity<DataMods>,
    storage: Storage,
    window: AnyWindowHandle,
) -> CoreApi {
    let make_caller = {
        let (browser, data_mods) = (browser.downgrade(), data_mods.downgrade());
        Rc::new(move |calling_mod| Caller {
            calling_mod,
            browser: browser.clone(),
            data_mods: data_mods.clone(),
            storage: storage.clone(),
            window,
            is_in_query: Rc::default(),
        })
    };
    CoreApi {
        version: CORE_API_VERSION,
        make_modules_for: Box::new({
            let make_caller = make_caller.clone();
            move |calling_mod| {
                let caller = make_caller(calling_mod);
                let mut modules = vec![make_core_tabs(caller.clone())];
                match caller.calling_mod.kind {
                    ModKind::View => modules.push(make_core_data_for_view_mods(&caller)),
                    ModKind::Data => modules.extend([
                        make_core_data_for_data_mods(&caller),
                        make_run_data_mod(
                            &caller.calling_mod,
                            &caller.data_mods,
                            &caller.is_in_query,
                        ),
                    ]),
                }
                modules
            }
        }),
        make_modules_for_types: Box::new(move |calling_mod| {
            let caller = make_caller(calling_mod);
            vec![make_core_data_for_types(&caller), make_core_tabs(caller)]
        }),
        code_that_starts_data_mods: CODE_THAT_STARTS_DATA_MODS,
    }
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
                caller.request("openTab", move |browser, window, cx| {
                    browser.open(&url, window, cx)
                })
            }
        })
        .function(
            "showTab",
            caller.request_for_tab("showTab", |browser, tab, window, cx| {
                browser.show(tab, window, cx);
                Ok(())
            }),
        )
        .function(
            "closeTab",
            caller.request_for_tab("closeTab", |browser, tab, window, cx| {
                browser.close(tab, window, cx);
                Ok(())
            }),
        )
        .function("navigateTab", {
            let caller = caller.clone();
            move |arguments| {
                let tab = read_tab_id("navigateTab", arguments, 0)?;
                let url = read_address("navigateTab", arguments, 1)?;
                caller.request("navigateTab", move |browser, window, cx| {
                    browser.navigate(tab, &url, window, cx)
                })
            }
        })
        .function(
            "goBackInTab",
            caller.request_for_tab("goBackInTab", |browser, tab, _, _| {
                browser.back(tab);
                Ok(())
            }),
        )
        .function(
            "goForwardInTab",
            caller.request_for_tab("goForwardInTab", |browser, tab, _, _| {
                browser.forward(tab);
                Ok(())
            }),
        )
        .function(
            "reloadTab",
            caller.request_for_tab("reloadTab", |browser, tab, window, cx| {
                browser.reload(tab, window, cx)
            }),
        )
}

/// A mod, and what its calls act on.
#[derive(Clone)]
struct Caller {
    calling_mod: CallingMod,
    browser: WeakEntity<Browser>,
    data_mods: WeakEntity<DataMods>,
    storage: Storage,
    window: AnyWindowHandle,
    /// Whether one of a data mod's queries runs now. Like `render()`, it may only
    /// read.
    is_in_query: Rc<Cell<bool>>,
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
        let error = if self.calling_mod.is_drawing() {
            "while drawing. Call it from a click or another event."
        } else if self.is_in_query.get() {
            "in a query. Call it from an action."
        } else {
            return Ok(());
        };
        Err(HostError::new(format!(
            "{function}() can't be used {error}"
        )))
    }

    /// Asks the browser for a change. It runs just after the click or event,
    /// because it needs the window, which is in use until then.
    fn request(
        &self,
        function: &'static str,
        act: impl FnOnce(&mut Browser, &mut Window, &mut Context<Browser>) -> Result<()> + 'static,
    ) -> HostResult {
        self.refuse_while_only_reading(function)?;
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
                    browser.update(cx, |browser, cx| act(browser, window, cx))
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
        act: fn(&mut Browser, TabId, &mut Window, &mut Context<Browser>) -> Result<()>,
    ) -> impl Fn(&HostArguments) -> HostResult + 'static {
        let caller = self.clone();
        move |arguments| {
            let tab = read_tab_id(function, arguments, 0)?;
            caller.request(function, move |browser, window, cx| {
                act(browser, tab, window, cx)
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
    let text = arguments.string(index)?;
    TabId::from_text(text).ok_or_else(|| {
        HostError::new(format!(
            "{function}() needs the `id` of a tab, but got {text:?}"
        ))
    })
}

fn read_address(
    function: &str,
    arguments: &HostArguments,
    index: usize,
) -> Result<String, HostError> {
    let text = arguments.string(index)?;
    match Url::parse(text) {
        Ok(url) if SCHEMES_OF_PAGES.contains(&url.scheme()) => Ok(text.into()),
        _ => Err(HostError::new(format!(
            "{function}() needs a full address, such as \"https://example.com\", but got {text:?}"
        ))),
    }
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
        .field("openedAt", milliseconds(tab.opened_at));
    match tab.last_viewed_at {
        Some(time) => plain.field("lastViewedAt", milliseconds(time)),
        None => plain,
    }
    .into()
}

fn milliseconds(time: SystemTime) -> f64 {
    let since_1970 = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    since_1970.as_millis() as f64
}
