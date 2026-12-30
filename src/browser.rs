//! Everything you can do with tabs. It keeps the tab store and the live pages
//! in step, and is the only code that changes either. A tab that shows a mod has no page:
//! the layout draws it. See plans/19-mods-in-tabs-plan.md.

mod full_page_access;
mod text_in_page;
mod tools_of_pages;
mod unloading_tabs;

pub use text_in_page::{
    FoundText, HighlightColor, TextHighlight, TextMatch, TextRange, TextSearch,
};
pub use full_page_access::{
    AnswerOfScript, ConsoleLine, LONGEST_RESULT_OF_A_SCRIPT, LaterAnswerOfScript,
    LaterPictureOfPage, OutcomeOfScript, PictureOfPage, ShownPartOfPage, THE_TAB_IS_LOADING,
    THE_TAB_WAS_NEVER_SHOWN, THE_TAB_WENT_TO_ANOTHER_SITE,
};
pub use tools_of_pages::{
    LONGEST_ANSWER_OF_A_PAGE_TOOL, LONGEST_WAIT_FOR_A_PAGE_TOOL, LaterResultOfTool,
    LaterToolsOfPage, ToolOfPage, is_allowed_name_of_tool,
};

use crate::{
    causes::Cause,
    deciding_which_tabs_to_unload::{
        HowShortMemoryIs, ReasonForUnloadingTab, SettingsForUnloadingTabs,
    },
    tabs::{Certificate, Live, ShownInTab, Tab, TabId, TabStore},
};
use anyhow::Result;
use futures::{
    FutureExt, StreamExt,
    channel::{mpsc::UnboundedReceiver, oneshot},
    select_biased,
};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, Global, Modifiers, MouseButton, NativeView,
    Subscription, WeakEntity, Window,
};
use std::{
    cell::Cell,
    collections::HashMap,
    ffi::c_void,
    ptr::NonNull,
    time::{Duration, Instant, SystemTime},
};

/// What happens in a page this long after a mod asked it to go somewhere counts as
/// caused by that mod. Nothing says for sure what a page does because of what.
const A_PAGE_REACTS_WITHIN: Duration = Duration::from_secs(10);

/// A page that is busy with itself can't answer. Then nobody should wait for it forever.
const LONGEST_SEARCH: Duration = Duration::from_secs(5);

pub trait WebEngine {
    /// Creates a page for a tab and starts loading `url`. With `saved`, it comes back as it
    /// was when it was saved instead: the same address, scroll position, back/forward list
    /// and zoom. If that doesn't work, it loads `url`.
    fn open_page(
        &self,
        tab: TabId,
        url: &str,
        saved: Option<&SavedPageState>,
    ) -> Result<Box<dyn WebPage>>;
    /// Whether websites are told that you like them dark, in open pages and in all that open
    /// later. They are light until this is called, whatever macOS says.
    fn set_dark_mode(&self, is_dark: bool);
    /// Removes what websites keep in the store that all pages share, from the beginning of
    /// time. `when_done` is called once the engine says that it has. Open pages stay, and
    /// what site mods keep isn't touched.
    fn clear_website_data(&self, kind: WebsiteData, when_done: Box<dyn FnOnce()>);
}

/// What [`WebEngine::clear_website_data`] removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WebsiteData {
    /// You are logged out everywhere. Everything else that websites keep stays.
    Cookies,
    /// Everything that websites keep: cookies, local storage, IndexedDB, caches and service
    /// workers.
    Everything,
}

/// One live page. Dropping it closes the page.
pub trait WebPage {
    /// The view to put in the window, which lives as long as the page.
    fn native_view(&self) -> NonNull<c_void>;
    fn state(&self) -> PageState;
    fn load(&self, url: &str) -> Result<()>;
    fn back(&self);
    fn forward(&self);
    fn reload(&self);
    /// How large the page is drawn. 1 is the size that the website chose.
    fn zoom(&self) -> f64;
    fn set_zoom(&self, zoom: f64);
    /// Searches the text that you can see, also in frames. The error says what is wrong with
    /// a pattern. Canceled if the page closes first.
    fn find_text(&self, search: &TextSearch) -> LaterFoundText;
    /// Colours text until the page loads another address. Skips what has changed.
    fn highlight_text(&self, highlight: &TextHighlight);
    fn remove_highlights_of(&self, owner: &str);
    /// For the highlights that are there, by the names of their colours.
    fn recolor_highlights(&self, colors: &[HighlightColor]);
    /// Does nothing if the text has changed.
    fn scroll_to_text(&self, range: &TextRange);
    /// Opens the password manager of the system on the field that you are in, or else on the
    /// first one for a password. It fills the page by itself, and we never hear what with.
    /// The page must have the keyboard. Does nothing without such a field, or if the system
    /// can't.
    fn open_native_password_manager(&self);
    /// Whether the page is drawn in the window now, anywhere: in the page area, or where a
    /// mod draws it.
    fn is_on_screen(&self) -> bool;
    /// How round its corners are, in points. 0 is square, as it is until this is called. Its
    /// corners are cut off, so what is beneath the page shows there: another page, or the
    /// window's background. Never what GPUI drew, which the page's rectangle erases.
    fn set_corner_radius(&self, radius: f64);
    /// What [`WebEngine::open_page`] needs to bring this page back, after it was dropped.
    fn save_state(&self) -> SavedPageState;
    /// Whether a `<video>` or `<audio>` of the page plays now. A paused one doesn't count.
    /// Sound that scripts make themselves isn't seen. Canceled if the page closes first.
    fn ask_whether_video_or_audio_plays(&self) -> oneshot::Receiver<bool>;
    /// The tools that the page's top frame offers to agents now, with a description and an
    /// input schema, only if the page is at `checked_address`. Gives up after
    /// [`LONGEST_WAIT_FOR_A_PAGE_TOOL`].
    fn ask_for_tools_of_page(&self, checked_address: &str) -> LaterToolsOfPage;
    /// Calls a tool of the top frame, only if the page is at `checked_address` at that
    /// moment. The arguments are JSON text. Gives up after [`LONGEST_WAIT_FOR_A_PAGE_TOOL`],
    /// and tells the tool so.
    fn call_tool_of_page(
        &self,
        checked_address: &str,
        tool: &str,
        arguments_as_json: &str,
    ) -> LaterResultOfTool;
    /// Runs this text as the body of an async function in the page's own world, only if its top
    /// frame is at `site` at that moment. Refused if the text isn't exactly one function body.
    /// Gives up after [`LONGEST_WAIT_FOR_A_PAGE_TOOL`].
    fn run_script_at_site(&self, site: &str, script: &str) -> LaterAnswerOfScript;
    /// The part of the page that it shows now, also if it isn't on screen, at most 1,280 pixels
    /// wide. Refused while the page loads, if it was never shown, and unless its top frame is at
    /// `site` before and after.
    fn take_picture_at_site(&self, site: &str) -> LaterPictureOfPage;
    /// From the next time it loads a page at one of these sites, that page keeps its console
    /// lines and errors for [`Self::run_script_at_site`]. Replaces the sites before.
    fn keep_console_lines_at_sites(&self, sites: &[String]);
}

/// Where a page was, so that a new page can come back there. Only the engine understands
/// the bytes. Kept in memory only, because it may hold text typed in forms.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedPageState {
    pub understood_only_by_the_engine: Vec<u8>,
    /// How large the page was drawn.
    pub zoom: f64,
}

pub type LaterFoundText = oneshot::Receiver<Result<FoundText, String>>;

/// The sizes that a page can have, in steps that are easy to see.
const ZOOM_STEPS: [f64; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3.,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomChange {
    In,
    Out,
    /// Back to the size that the website chose.
    Reset,
}

pub struct PageState {
    /// `None` until something has started to load, or if that failed.
    pub url: Option<String>,
    pub title: String,
    pub live: Live,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// Of the website at `url`, never of the one before.
    pub certificate: Option<Certificate>,
    pub is_using_camera_or_microphone: bool,
}

/// What pages report. These arrive after the fact, because the engine can call
/// us in the middle of an update.
pub enum PageEvent {
    Changed(TabId),
    /// A page asked for a new window, and the engine already made its page.
    Opened {
        tab: TabId,
        /// The tab of the page that asked.
        opener: TabId,
        url: String,
        page: Box<dyn WebPage>,
    },
    /// The page closed itself.
    Closed(TabId),
    /// You pressed the button of a floating video that puts it back in its page.
    VideoReturnsFromPictureInPicture(TabId),
    /// You clicked a link, and the page waits for what to do with it.
    LinkPressed {
        tab: TabId,
        press: LinkPress,
        link: Box<dyn HeldLink>,
    },
    /// The page is at this address now. It may have been there already.
    Reached {
        tab: TabId,
        url: String,
    },
    /// A page has finished loading.
    Loaded {
        tab: TabId,
        url: String,
        took: Duration,
    },
    LoadFailed {
        tab: TabId,
        /// What it tried to load.
        url: String,
        problem: String,
    },
}

/// A click on a link, or Enter.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkPress {
    pub url: String,
    pub modifiers: Modifiers,
    /// `None` for Enter, and for a click that a script of the website made up.
    pub mouse_button: Option<MouseButton>,
    /// Whether the website made this link to open a new tab.
    pub wants_new_tab: bool,
}

/// A link that the engine hasn't followed yet. If this is dropped, it never does.
pub trait HeldLink {
    /// Does what the website meant: opens it here, or asks for a new tab.
    fn follow(self: Box<Self>);
}

#[derive(Clone, Debug, PartialEq)]
pub enum LinkDecision {
    Nowhere,
    Open {
        place: LinkPlace,
        /// The link's own address, or another.
        url: String,
        /// The `hidden_tab_kind` of the tab that the link opens. Only with a new tab.
        new_hidden_tab_kind: Option<String>,
        /// The `is_left_out_of_tab_lists` of the tab that the link opens. Only with a new tab.
        new_tab_is_left_out_of_tab_lists: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkPlace {
    Here,
    NewTab,
    BackgroundTab,
}

impl LinkPress {
    /// Where it opens if nobody has an opinion.
    pub fn default_place(&self) -> LinkPlace {
        match self.wants_new_tab {
            true => LinkPlace::NewTab,
            false => LinkPlace::Here,
        }
    }
}

/// Who the browser asks before it goes on. `None` means that nobody wants to be asked,
/// so it goes on at once. Otherwise the answer comes soon, and has a decision or
/// leaves it to the browser.
pub trait Decider {
    fn decide_where_link_opens(
        &self,
        tab: TabId,
        press: &LinkPress,
        cx: &mut App,
    ) -> Option<LaterDecision<LinkDecision>>;

    /// The tab on screen is closing, and there are others. Which one is next?
    fn decide_next_tab(&self, closing: &Tab, cx: &mut App) -> Option<LaterDecision<TabId>>;
}

/// Canceled if nobody had an opinion after all.
pub type LaterDecision<Decision> = oneshot::Receiver<Decision>;

/// Something that happened to tabs or in them. Sent with `cx.emit`, after it happened.
/// Tabs that come back when the browser starts send nothing.
pub struct BrowserEvent {
    pub what: Happened,
    pub cause: Cause,
}

/// Each has copies of tabs from that moment.
pub enum Happened {
    TabOpened {
        tab: Tab,
    },
    /// Another tab came on screen.
    TabShown {
        tab: TabId,
        /// It may just have closed.
        previous: Option<TabId>,
    },
    TabClosed {
        tab: Tab,
        was_shown: bool,
    },
    /// You clicked a link, and it opens as `decision` says.
    LinkPressed {
        tab: TabId,
        press: LinkPress,
        decision: LinkDecision,
    },
    /// A tab has another address than before.
    PageReached {
        tab: TabId,
        url: String,
    },
    PageLoaded {
        tab: TabId,
        url: String,
        title: String,
        took: Duration,
    },
    PageFailed {
        tab: TabId,
        url: String,
        problem: String,
    },
    /// The page of a tab was dropped to save memory. It comes back when the tab is shown.
    TabUnloaded {
        tab: TabId,
        because: ReasonForUnloadingTab,
    },
}

impl EventEmitter<BrowserEvent> for Browser {}

/// How to open a tab.
pub struct NewTab {
    /// Chosen by whoever asks, so that it is known before the tab is open.
    pub id: TabId,
    pub url: String,
    /// The tab it is opened from, if any.
    pub opener: Option<TabId>,
    /// Otherwise it loads in the background, and what is on screen stays.
    pub show: bool,
    /// See `Tab::hidden_tab_kind`.
    pub hidden_tab_kind: Option<String>,
    /// See `Tab::is_left_out_of_tab_lists`.
    pub is_left_out_of_tab_lists: bool,
}

impl NewTab {
    /// One that is shown, and wasn't opened from another.
    pub fn with_url(url: &str) -> Self {
        Self {
            id: TabId::new(),
            url: url.into(),
            opener: None,
            show: true,
            hidden_tab_kind: None,
            is_left_out_of_tab_lists: false,
        }
    }
}

pub struct Browser {
    tabs: TabStore,
    pages: HashMap<TabId, LivePage>,
    engine: Box<dyn WebEngine>,
    decider: Option<Box<dyn Decider>>,
    leaving: Option<LeavingTab>,
    prepare_view: fn(&NativeView),
    /// Has the keyboard when no page is showing, also when a mod is.
    empty_focus: FocusHandle,
    /// By the IDs of the mods. Empty until someone has told them.
    titles_of_mods: HashMap<String, String>,
    /// Where the pages of unloaded tabs were. Only in memory.
    saved_states_of_unloaded_tabs: HashMap<TabId, SavedPageState>,
    /// Where pages of a tab keep their console lines and errors, also of one that is unloaded.
    sites_that_keep_console_lines: HashMap<TabId, Vec<String>>,
    settings_for_unloading_tabs: SettingsForUnloadingTabs,
    how_short_memory_is: HowShortMemoryIs,
    /// Whether the browser waits for pages to say whether they play something.
    is_deciding_which_tabs_to_unload: bool,
    /// Whether something changed meanwhile, so that it decides once more afterwards.
    must_decide_again_which_tabs_to_unload: bool,
    /// How round the corners of the page in the page area are, from the layout, in points.
    corner_radius_of_pages: Cell<f64>,
}

/// A tab that has closed, for as long as nobody knows which one is next. Its page stays
/// on screen. Otherwise you would see an empty window in between.
struct LeavingTab {
    tab: TabId,
    /// `None` if it never had one, or showed a mod.
    page: Option<LivePage>,
    /// Why it closed.
    cause: Cause,
}

struct LivePage {
    // Before `page`, so the view leaves the window before the page closes.
    view: NativeView,
    page: Box<dyn WebPage>,
    /// Whether the tab is from before the browser was closed. Then its saved title
    /// stays until the page has one.
    is_restored: bool,
    /// The address that it was last at.
    reached_url: Option<String>,
    /// What last sent this page somewhere, and when.
    sent_by: Option<(Cause, Instant)>,
    /// Puts its tab in front when the page gets the keyboard, such as by a click in it.
    _when_it_gets_the_keyboard: Subscription,
}

/// For [`look_up_page_of_tab`], because what draws a mod knows no boxes.
struct SharedBrowser(WeakEntity<Browser>);

impl Global for SharedBrowser {}

/// What a mod can draw for a tab now.
pub enum PageOfTabNow {
    Page(NativeView),
    /// The tab is unloaded, not loaded yet, shows a mod, or isn't open.
    None,
}

/// The page of a tab, to draw where a mod wants it. Draw it again when the tab changes,
/// because its page may come or go then. None for the tab on screen, which the page area
/// has, because a page drawn twice shows only where it is drawn first, and the two would
/// fight over its colour and corners.
pub fn look_up_page_of_tab(tab: TabId, cx: &App) -> PageOfTabNow {
    let Some(SharedBrowser(browser)) = cx.try_global() else {
        return PageOfTabNow::None;
    };
    let Some(browser) = browser.upgrade() else {
        return PageOfTabNow::None;
    };
    let browser = browser.read(cx);
    // So that whoever draws it is drawn again when its page comes or goes.
    let Some(known) = browser.tabs.tab(tab) else {
        return PageOfTabNow::None;
    };
    if browser.tabs.shown() == Some(tab) {
        return PageOfTabNow::None;
    }
    match (known.shows(), browser.pages.get(&tab)) {
        (ShownInTab::WebPage, Some(live)) => PageOfTabNow::Page(live.view.clone()),
        _ => PageOfTabNow::None,
    }
}

impl Browser {
    /// `prepare_view` is called once for each page's view.
    pub fn new(
        engine: Box<dyn WebEngine>,
        mut events: UnboundedReceiver<PageEvent>,
        prepare_view: fn(&NativeView),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn_in(window, async move |browser, cx| {
            while let Some(event) = events.next().await {
                let handled = browser.update_in(cx, |browser, window, cx| {
                    browser.handle_event(event, window, cx)
                });
                if handled.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self::check_every_minute_which_tabs_to_unload(cx);
        let this = cx.weak_entity();
        cx.set_global(SharedBrowser(this));
        Self {
            tabs: TabStore::default(),
            pages: HashMap::new(),
            engine,
            decider: None,
            leaving: None,
            prepare_view,
            empty_focus: cx.focus_handle(),
            titles_of_mods: HashMap::new(),
            saved_states_of_unloaded_tabs: HashMap::new(),
            sites_that_keep_console_lines: HashMap::new(),
            settings_for_unloading_tabs: SettingsForUnloadingTabs::default(),
            how_short_memory_is: HowShortMemoryIs::NotShort,
            is_deciding_which_tabs_to_unload: false,
            must_decide_again_which_tabs_to_unload: false,
            corner_radius_of_pages: Cell::new(0.),
        }
    }

    /// What to call the tabs that show mods, by the IDs of the mods. Call this again when
    /// any of them changes.
    /// See `Tab::hidden_tab_kind`. `None` removes it.
    pub fn set_hidden_tab_kind(
        &mut self,
        tab: TabId,
        hidden_tab_kind: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.tabs
            .update(tab, cx, |tab| tab.hidden_tab_kind = hidden_tab_kind);
    }

    /// See `Tab::is_left_out_of_tab_lists`.
    pub fn set_tab_is_left_out_of_tab_lists(
        &mut self,
        tab: TabId,
        is_left_out_of_tab_lists: bool,
        cx: &mut Context<Self>,
    ) {
        self.tabs.update(tab, cx, |tab| {
            tab.is_left_out_of_tab_lists = is_left_out_of_tab_lists
        });
    }

    pub fn set_titles_of_mods(&mut self, titles: HashMap<String, String>, cx: &mut Context<Self>) {
        self.titles_of_mods = titles;
        let tabs = self.tabs.tabs().iter();
        let with_mods = tabs.filter_map(|tab| match tab.shows() {
            ShownInTab::Mod(mod_id) => Some((tab.id, self.title_of_mod(mod_id))),
            ShownInTab::WebPage => None,
        });
        for (tab, title) in with_mods.collect::<Vec<_>>() {
            self.tabs.update(tab, cx, |tab| tab.title = title);
        }
    }

    /// Its ID if it isn't installed.
    fn title_of_mod(&self, mod_id: &str) -> String {
        let title = self.titles_of_mods.get(mod_id);
        title.cloned().unwrap_or_else(|| mod_id.into())
    }

    /// Without one, the browser decides everything itself.
    pub fn set_decider(&mut self, decider: impl Decider + 'static) {
        self.decider = Some(Box::new(decider));
    }

    /// For reading only. Every change to a tab goes through this type, so that
    /// tabs and pages stay in step.
    pub fn read_tab_store(&self) -> &TabStore {
        &self.tabs
    }

    /// The page of the tab that is showing. `None` if that shows a mod.
    pub fn shown_view(&self) -> Option<NativeView> {
        let page = self.pages.get(&self.tabs.shown()?)?;
        Some(page.view.clone())
    }

    /// The view of a tab that has just closed, while another is chosen. Draw it, but
    /// don't let it react to anything.
    pub fn leaving_view(&self) -> Option<NativeView> {
        let page = self.leaving.as_ref()?.page.as_ref()?;
        Some(page.view.clone())
    }

    /// The tab that has just closed, while another is chosen. Keep what it shows on screen,
    /// also if that is a mod.
    pub fn leaving_tab(&self) -> Option<TabId> {
        Some(self.leaving.as_ref()?.tab)
    }

    /// Puts a tab in front, so that shortcuts such as Cmd+R are about it, and gives its page
    /// the keyboard. Loads its page if it has none. For a tab whose page a mod draws,
    /// such as over the shown one or beside it. Does nothing if the tab has gone.
    pub fn put_in_front(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.tab(tab).is_none() {
            return;
        }
        if let Err(error) = self.load(tab, window, cx) {
            eprintln!("could not open the page of a tab: {error:#}");
        }
        self.tabs.put_in_front(Some(tab), cx);
        if let Some(live) = self.pages.get(&tab) {
            window.focus(&live.view.focus_handle(cx), cx);
        }
    }

    /// What should have the keyboard when nothing else needs it.
    pub fn focus_handle(&self, cx: &Context<Self>) -> FocusHandle {
        match self.shown_view() {
            Some(view) => view.focus_handle(cx),
            None => self.empty_focus.clone(),
        }
    }

    pub fn empty_focus(&self) -> &FocusHandle {
        &self.empty_focus
    }

    /// Puts back the tabs from before the browser was closed. Only the page of the one
    /// that is shown loads now, because loading all of them could take minutes.
    pub fn restore_tabs(
        &mut self,
        mut tabs: Vec<Tab>,
        shown: Option<TabId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for tab in &mut tabs {
            if let ShownInTab::Mod(_) = tab.shows() {
                // It has no page to load.
                tab.live = Live::Ready;
            }
        }
        self.tabs.restore(tabs, cx);
        let shown = shown.filter(|shown| self.tabs.tab(*shown).is_some());
        if let Some(shown) = shown.or_else(|| self.tabs.most_recently_viewed()) {
            self.bring_on_screen(shown, true, window, cx);
        }
    }

    /// Opens a tab. Its page loads at once. A mod starts when the tab is first shown.
    pub fn open(
        &mut self,
        new_tab: NewTab,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if let ShownInTab::WebPage = ShownInTab::at_address(&new_tab.url) {
            let page = self.engine.open_page(new_tab.id, &new_tab.url, None)?;
            self.put_in_window(new_tab.id, page, None, window, cx)?;
        }
        self.add_tab(new_tab, cause, window, cx);
        // There may be one page too many now.
        self.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
        Ok(())
    }

    /// Shows the tab that is at this address, or opens one if there is none.
    pub fn show_or_open(
        &mut self,
        url: &str,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        match self.tabs.tabs().iter().find(|tab| tab.url == url) {
            Some(open) => {
                let tab = open.id;
                self.show(tab, true, cause, window, cx);
                Ok(())
            }
            None => self.open(NewTab::with_url(url), cause, window, cx),
        }
    }

    /// Closes a tab. If it was showing, another is next: the one that the decider wants,
    /// or the most recently viewed one.
    pub fn close(&mut self, tab: TabId, cause: Cause, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.tabs.shown() == Some(tab);
        let was_in_front_of_shown = !was_shown && self.tabs.in_front() == Some(tab);
        let Some(closed) = self.tabs.remove(tab, cx) else {
            return;
        };
        let page = self.pages.remove(&tab);
        self.saved_states_of_unloaded_tabs.remove(&tab);
        self.sites_that_keep_console_lines.remove(&tab);
        let what = Happened::TabClosed {
            tab: closed.clone(),
            was_shown,
        };
        cx.emit(BrowserEvent {
            what,
            cause: cause.clone(),
        });
        if was_in_front_of_shown {
            // The page behind it is in front again, and gets the keyboard back.
            window.focus(&self.focus_handle(cx), cx);
        }
        if !was_shown {
            return;
        }
        let decider = self.decider.as_ref();
        let asked = decider.filter(|_| !self.tabs.tabs().is_empty());
        let Some(answer) = asked.and_then(|decider| decider.decide_next_tab(&closed, cx)) else {
            return self.show_next(tab, None, cause, window, cx);
        };
        self.leaving = Some(LeavingTab { tab, page, cause });
        window.focus(&self.empty_focus, cx);
        cx.notify();
        cx.spawn_in(window, async move |browser, cx| {
            let wanted = answer.await.ok();
            let show_next = |browser: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                // You may have chosen one meanwhile.
                if let Some(left) = browser.leaving.take_if(|leaving| leaving.tab == tab) {
                    cx.notify();
                    browser.show_next(tab, wanted, left.cause, window, cx);
                }
            };
            // Fails only if the window has closed.
            browser.update_in(cx, show_next).ok();
        })
        .detach();
    }

    /// Call this before you do something with the tab on screen. If the next one is still
    /// being chosen, the browser chooses it now. Otherwise a second Cmd+W would do
    /// nothing if it comes too soon.
    pub fn stop_waiting_for_next_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(left) = self.leaving.take() {
            cx.notify();
            self.show_next(left.tab, None, left.cause, window, cx);
        }
    }

    /// Shows a tab after `closed`, if any is left.
    fn show_next(
        &mut self,
        closed: TabId,
        wanted: Option<TabId>,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // It may have closed since someone wanted it.
        let wanted = wanted.filter(|wanted| self.tabs.tab(*wanted).is_some());
        match wanted.or_else(|| self.tabs.most_recently_viewed()) {
            Some(next) => self.show_after(next, Some(closed), true, cause, window, cx),
            None => window.focus(&self.empty_focus, cx),
        }
    }

    /// Loads the page of a tab from before the browser was closed, without showing it. Does
    /// nothing if the tab shows a mod.
    pub fn load(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match self.tabs.tab(tab) {
            Some(known)
                if known.shows() == ShownInTab::WebPage && !self.pages.contains_key(&tab) =>
            {
                let url = known.url.clone();
                let saved = self.saved_states_of_unloaded_tabs.remove(&tab);
                self.load_restored_page(tab, &url, saved, window, cx)
            }
            _ => Ok(()),
        }
    }

    /// With `focus_page`, the page gets the keyboard, or the area of the mod.
    pub fn show(
        &mut self,
        tab: TabId,
        focus_page: bool,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let previous = self.tabs.shown();
        self.show_after(tab, previous, focus_page, cause, window, cx);
    }

    /// `previous` is what was on screen before.
    fn show_after(
        &mut self,
        tab: TabId,
        previous: Option<TabId>,
        focus_page: bool,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let was_shown = self.tabs.shown() == Some(tab);
        self.bring_on_screen(tab, focus_page, window, cx);
        if !was_shown && self.tabs.shown() == Some(tab) {
            let what = Happened::TabShown { tab, previous };
            cx.emit(BrowserEvent { what, cause });
        }
    }

    /// Tells nobody. Does nothing if the tab has gone.
    fn bring_on_screen(
        &mut self,
        tab: TabId,
        focus_page: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tabs.tab(tab).is_none() {
            return;
        }
        if let Err(error) = self.load(tab, window, cx) {
            // The tab stays, so that another address can be tried.
            eprintln!("could not open the page of a tab: {error:#}");
        }
        self.leaving = None;
        self.give_corners_to_shown_page(tab);
        self.tabs.show(Some(tab), cx);
        if focus_page {
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    /// A mod takes the place of a page, and the other way round. Then nothing is left of
    /// what was there before, so you can't go back to it.
    pub fn navigate(
        &mut self,
        tab: TabId,
        url: &str,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let focus_before = self.focus_handle(cx);
        // It goes somewhere else, so where it was doesn't matter any more.
        self.saved_states_of_unloaded_tabs.remove(&tab);
        if let ShownInTab::Mod(mod_id) = ShownInTab::at_address(url) {
            self.pages.remove(&tab);
            let title = self.title_of_mod(mod_id);
            self.tabs.update(tab, cx, |tab| {
                tab.url = url.into();
                tab.title = title;
                tab.live = Live::Ready;
                tab.certificate = None;
            });
            self.move_focus_from(&focus_before, window, cx);
            return Ok(());
        }
        let result = match self.pages.get(&tab) {
            Some(live) => live.page.load(url),
            None if self.tabs.tab(tab).is_some() => {
                self.load_restored_page(tab, url, None, window, cx)
            }
            None => Ok(()),
        };
        self.note_who_sent_it(tab, cause, cx);
        self.move_focus_from(&focus_before, window, cx);
        result
    }

    /// Call this after the tab on screen may have got another page, or none. `before` is
    /// what [`Self::focus_handle`] was. If that has the keyboard, the new one gets it.
    fn move_focus_from(&self, before: &FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.focus_handle(cx);
        if *before != now && before.is_focused(window) {
            window.focus(&now, cx);
        }
    }

    pub fn back(&mut self, tab: TabId, cause: Cause, cx: &Context<Self>) {
        self.note_who_sent_it(tab, cause, cx);
        if let Some(live) = self.pages.get(&tab) {
            live.page.back();
        }
    }

    pub fn forward(&mut self, tab: TabId, cause: Cause, cx: &Context<Self>) {
        self.note_who_sent_it(tab, cause, cx);
        if let Some(live) = self.pages.get(&tab) {
            live.page.forward();
        }
    }

    pub fn reload(
        &mut self,
        tab: TabId,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        self.note_who_sent_it(tab, cause, cx);
        let known = self.tabs.tab(tab);
        let Some(known) = known.filter(|tab| tab.shows() == ShownInTab::WebPage) else {
            return Ok(());
        };
        let Some(live) = self.pages.get(&tab) else {
            let url = known.url.clone();
            let saved = self.saved_states_of_unloaded_tabs.remove(&tab);
            return self.load_restored_page(tab, &url, saved, window, cx);
        };
        if live.page.state().url.is_none() {
            // It never loaded, so there is nothing to reload.
            return live.page.load(&known.url);
        }
        live.page.reload();
        Ok(())
    }

    /// Makes only the page larger or smaller, and nothing around it. Lasts until the tab
    /// closes or the browser quits.
    pub fn zoom(&self, tab: TabId, change: ZoomChange) {
        let Some(live) = self.pages.get(&tab) else {
            return;
        };
        let now = live.page.zoom();
        // What comes back may differ a little from what was set.
        let next = match change {
            ZoomChange::In => ZOOM_STEPS.into_iter().find(|step| *step > now + 0.01),
            ZoomChange::Out => ZOOM_STEPS.into_iter().rfind(|step| *step < now - 0.01),
            ZoomChange::Reset => Some(1.),
        };
        if let Some(next) = next {
            live.page.set_zoom(next);
        }
    }

    /// A tab that has gone or hasn't loaded has no text.
    pub fn find_text(&self, tab: TabId, search: &TextSearch, cx: &Context<Self>) -> LaterFoundText {
        let (sender, receiver) = oneshot::channel();
        let Some(live) = self.pages.get(&tab).filter(|_| !search.text.is_empty()) else {
            sender.send(Ok(FoundText::default())).ok();
            return receiver;
        };
        let mut found = live.page.find_text(search).fuse();
        let mut too_late = cx.background_executor().timer(LONGEST_SEARCH).fuse();
        cx.background_executor()
            .spawn(async move {
                let found = select_biased! {
                    found = found => found.unwrap_or_else(|_| Ok(FoundText::default())),
                    _ = too_late => Err("the page is too busy to search it".into()),
                };
                // Fails only if nobody waits any more.
                sender.send(found).ok();
            })
            .detach();
        receiver
    }

    /// Every open tab, the one shown most recently first. The tab on screen comes first. A
    /// tab that was never shown counts from when it opened.
    pub fn list_tabs_shown_most_recently_first(&self) -> Vec<&Tab> {
        let shown = self.tabs.shown();
        let mut tabs: Vec<&Tab> = self.tabs.tabs().iter().collect();
        tabs.sort_by_key(|tab| {
            let is_shown = Some(tab.id) == shown;
            let last_seen = tab.last_viewed_at.unwrap_or(tab.opened_at);
            std::cmp::Reverse((is_shown, last_seen, tab.opened_at))
        });
        tabs
    }

    /// Whether the tab has a live page now, which can be asked for its tools.
    pub fn has_live_page(&self, tab: TabId) -> bool {
        self.pages.contains_key(&tab)
    }

    /// A tab without a live page has none. Only if its page is at `checked_address`.
    pub fn ask_for_tools_of_page(
        &self,
        tab: TabId,
        checked_address: &str,
        cx: &Context<Self>,
    ) -> LaterToolsOfPage {
        let Some(live) = self.pages.get(&tab) else {
            return answer_that_the_tab_is_not_loaded();
        };
        let asked = live.page.ask_for_tools_of_page(checked_address);
        give_up_on_a_busy_page(asked, cx)
    }

    /// Only if the tab's page is at `checked_address` when the tool is called.
    pub fn call_tool_of_page(
        &self,
        tab: TabId,
        checked_address: &str,
        tool: &str,
        arguments_as_json: &str,
        cx: &Context<Self>,
    ) -> LaterResultOfTool {
        let Some(live) = self.pages.get(&tab) else {
            return answer_that_the_tab_is_not_loaded();
        };
        let called = live
            .page
            .call_tool_of_page(checked_address, tool, arguments_as_json);
        give_up_on_a_busy_page(called, cx)
    }

    /// Reads again what the tab's page says about itself: its address, whether it loads and its
    /// certificate. Page events tell the tab store a moment later, which is too late for a
    /// decision about what an agent may do now.
    pub fn bring_tab_up_to_date(&mut self, tab: TabId, cx: &mut Context<Self>) {
        self.refresh_tab(tab, cx);
    }

    /// Only if the tab's page is at `site` when the script runs.
    pub fn run_script_in_page(
        &self,
        tab: TabId,
        site: &str,
        script: &str,
        cx: &Context<Self>,
    ) -> LaterAnswerOfScript {
        let Some(live) = self.pages.get(&tab) else {
            return answer_that_the_tab_is_not_loaded();
        };
        give_up_on_a_busy_page(live.page.run_script_at_site(site, script), cx)
    }

    /// Only if the tab's page is at `site`, before and after.
    pub fn take_picture_of_page(&self, tab: TabId, site: &str, cx: &Context<Self>) -> LaterPictureOfPage {
        let Some(live) = self.pages.get(&tab) else {
            return answer_that_the_tab_is_not_loaded();
        };
        give_up_on_a_busy_page(live.page.take_picture_at_site(site), cx)
    }

    /// Pages that the tab loads from now on at one of these sites keep their console lines and
    /// errors, also after the tab was unloaded. None of them if there are no sites.
    pub fn keep_console_lines_of_page(&mut self, tab: TabId, sites: Vec<String>) {
        if let Some(live) = self.pages.get(&tab) {
            live.page.keep_console_lines_at_sites(&sites);
        }
        match sites.is_empty() {
            true => self.sites_that_keep_console_lines.remove(&tab),
            false => self.sites_that_keep_console_lines.insert(tab, sites),
        };
    }

    /// Does nothing if the tab has gone or hasn't loaded.
    pub fn highlight_text(&self, tab: TabId, highlight: &TextHighlight) {
        if let Some(live) = self.pages.get(&tab) {
            live.page.highlight_text(highlight);
        }
    }

    /// In every tab.
    pub fn remove_highlights_of(&self, owner: &str) {
        for live in self.pages.values() {
            live.page.remove_highlights_of(owner);
        }
    }

    /// Call this when the theme has changed. Websites that can be dark follow it.
    pub fn set_dark_mode(&self, is_dark: bool) {
        self.engine.set_dark_mode(is_dark);
    }

    /// Call this when the layout has changed. 0 makes the corners of the page area square.
    pub fn set_corner_radius_of_pages(&self, radius: f64) {
        self.corner_radius_of_pages.set(radius);
        let shown = self.tabs.shown().and_then(|tab| self.pages.get(&tab));
        if let Some(live) = shown {
            live.page.set_corner_radius(radius);
        }
    }

    /// Only the page in the page area is round. Every other page is square, because where a
    /// mod draws one, its cut corners would show the page beneath, not what the mod drew.
    fn give_corners_to_shown_page(&self, tab: TabId) {
        let before = self.tabs.shown().filter(|before| *before != tab);
        if let Some(live) = before.and_then(|before| self.pages.get(&before)) {
            live.page.set_corner_radius(0.);
        }
        if let Some(live) = self.pages.get(&tab) {
            live.page
                .set_corner_radius(self.corner_radius_of_pages.get());
        }
    }

    /// For every website, and doesn't ask first. `when_done` is called once it is gone.
    pub fn clear_website_data(&self, kind: WebsiteData, when_done: Box<dyn FnOnce()>) {
        self.engine.clear_website_data(kind, when_done);
    }

    /// Call this when the theme has changed. `colors` are all that a highlight can have.
    pub fn recolor_highlights(&self, colors: &[HighlightColor]) {
        for live in self.pages.values() {
            live.page.recolor_highlights(colors);
        }
    }

    /// Does nothing if the tab has gone or hasn't loaded.
    pub fn scroll_to_text(&self, tab: TabId, range: &TextRange) {
        if let Some(live) = self.pages.get(&tab) {
            live.page.scroll_to_text(range);
        }
    }

    /// Does nothing if the tab has gone or hasn't loaded.
    pub fn open_native_password_manager(
        &self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(live) = self.pages.get(&tab) {
            // Otherwise it would fill the field of a mod, such as the address bar.
            window.focus(&self.focus_handle(cx), cx);
            live.page.open_native_password_manager();
        }
    }

    /// Its page must be in the window already, unless it shows a mod.
    fn add_tab(
        &mut self,
        new_tab: NewTab,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let NewTab {
            id,
            url,
            opener,
            show,
            hidden_tab_kind,
            is_left_out_of_tab_lists,
        } = new_tab;
        self.note_who_sent_it(id, cause.clone(), cx);
        let title = match ShownInTab::at_address(&url) {
            ShownInTab::Mod(mod_id) => Some(self.title_of_mod(mod_id)),
            ShownInTab::WebPage => None,
        };
        self.tabs.add(
            id,
            url,
            opener,
            hidden_tab_kind,
            is_left_out_of_tab_lists,
            cx,
        );
        if let Some(title) = title {
            self.tabs.update(id, cx, |tab| {
                tab.title = title;
                tab.live = Live::Ready;
                tab.certificate = None;
            });
        }
        self.refresh_tab(id, cx);
        if let Some(tab) = self.tabs.tab(id).cloned() {
            cx.emit(BrowserEvent {
                what: Happened::TabOpened { tab },
                cause: cause.clone(),
            });
        }
        if show {
            self.show(id, true, cause, window, cx);
        }
    }

    /// For a tab that has had no page since the browser was opened, whose page was
    /// unloaded, or that has shown a mod until now. With `saved`, the page comes back where
    /// it was when it was unloaded.
    fn load_restored_page(
        &mut self,
        tab: TabId,
        url: &str,
        saved: Option<SavedPageState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // A page can open a window without an address, and write in it.
        let url = if url.is_empty() { "about:blank" } else { url };
        let page = self.engine.open_page(tab, url, saved.as_ref())?;
        if let Some(sites) = self.sites_that_keep_console_lines.get(&tab) {
            page.keep_console_lines_at_sites(sites);
        }
        // It was there before, so coming back there isn't news.
        let last_page = self.tabs.tab(tab);
        let last_page = last_page.filter(|tab| tab.shows() == ShownInTab::WebPage);
        let last_url = last_page.map(|tab| tab.url.clone());
        self.put_in_window(tab, page, last_url, window, cx)?;
        self.tabs.update(tab, cx, |tab| tab.url = url.into());
        self.refresh_tab(tab, cx);
        // There may be one page too many now.
        self.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
        Ok(())
    }

    /// `restored_url` is where a tab was that is from before the browser was closed.
    fn put_in_window(
        &mut self,
        tab: TabId,
        page: Box<dyn WebPage>,
        restored_url: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // SAFETY: The page is new, so its view is live and in no other view
        // hierarchy. GPUI retains it and manages its frame.
        let view = unsafe { NativeView::new(page.native_view(), window, cx) }?;
        (self.prepare_view)(&view);
        let put_in_front = move |browser: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
            browser.tabs.put_in_front(Some(tab), cx);
        };
        let when_it_gets_the_keyboard = cx.on_focus(&view.focus_handle(cx), window, put_in_front);
        let page = LivePage {
            view,
            page,
            is_restored: restored_url.is_some(),
            reached_url: restored_url,
            sent_by: None,
            _when_it_gets_the_keyboard: when_it_gets_the_keyboard,
        };
        self.pages.insert(tab, page);
        Ok(())
    }

    fn handle_event(&mut self, event: PageEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PageEvent::Changed(tab) => self.refresh_tab(tab, cx),
            PageEvent::Opened {
                tab: id,
                opener,
                url,
                page,
            } => {
                if let ShownInTab::Mod(_) = ShownInTab::at_address(&url) {
                    // Only you and mods can open one. The page would never load, and after a
                    // restart the tab would really have the mod.
                    return;
                }
                let new_tab = NewTab {
                    id,
                    url,
                    opener: Some(opener),
                    show: true,
                    hidden_tab_kind: None,
                    is_left_out_of_tab_lists: false,
                };
                match self.put_in_window(id, page, None, window, cx) {
                    Ok(()) => {
                        self.add_tab(new_tab, Cause::page(), window, cx);
                        // There may be one page too many now.
                        self.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
                    }
                    Err(error) => eprintln!("could not open the new tab: {error:#}"),
                }
            }
            PageEvent::Closed(tab) => {
                // Otherwise a mod has taken its place since.
                if self.pages.contains_key(&tab) {
                    self.close(tab, Cause::page(), window, cx);
                }
            }
            PageEvent::VideoReturnsFromPictureInPicture(tab) => {
                // Otherwise the video would go back to a page that you can't see.
                if self.pages.contains_key(&tab) {
                    self.show(tab, false, Cause::page(), window, cx);
                    window.activate_window();
                }
            }
            PageEvent::LinkPressed { tab, press, link } => {
                self.decide_about_link(tab, press, link, window, cx);
            }
            PageEvent::Reached { tab, url } => {
                self.refresh_tab(tab, cx);
                if let Some(live) = self.pages.get_mut(&tab)
                    && live.reached_url.as_ref() != Some(&url)
                {
                    live.reached_url = Some(url.clone());
                    self.tell_about_page(tab, Happened::PageReached { tab, url }, cx);
                }
            }
            PageEvent::Loaded { tab, url, took } => {
                self.refresh_tab(tab, cx);
                let known = self.tabs.tab(tab);
                let what = Happened::PageLoaded {
                    tab,
                    url,
                    title: known.map(|tab| tab.title.clone()).unwrap_or_default(),
                    took,
                };
                self.tell_about_page(tab, what, cx);
            }
            PageEvent::LoadFailed { tab, url, problem } => {
                self.refresh_tab(tab, cx);
                self.tell_about_page(tab, Happened::PageFailed { tab, url, problem }, cx);
            }
        }
    }

    /// Does nothing if the tab has closed.
    fn tell_about_page(&mut self, tab: TabId, what: Happened, cx: &mut Context<Self>) {
        let Some(live) = self.pages.get(&tab) else {
            return;
        };
        let now = cx.background_executor().now();
        let sent_by = live.sent_by.as_ref();
        let sent_by = sent_by.filter(|(_, when)| now - *when < A_PAGE_REACTS_WITHIN);
        let cause = sent_by.map_or_else(Cause::page, |(cause, _)| cause.clone());
        cx.emit(BrowserEvent { what, cause });
    }

    fn note_who_sent_it(&mut self, tab: TabId, cause: Cause, cx: &Context<Self>) {
        if let Some(live) = self.pages.get_mut(&tab) {
            live.sent_by = Some((cause, cx.background_executor().now()));
        }
    }

    fn decide_about_link(
        &mut self,
        tab: TabId,
        press: LinkPress,
        link: Box<dyn HeldLink>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let ShownInTab::Mod(_) = ShownInTab::at_address(&press.url) {
            return; // A website can't open one. Dropping the link refuses it.
        }
        if press.mouse_button.is_some() {
            // What happens now is because of you, and not of what a mod did before.
            self.note_who_sent_it(tab, Cause::page(), cx);
        }
        let decider = self.decider.as_ref();
        let answer = decider.and_then(|decider| decider.decide_where_link_opens(tab, &press, cx));
        let Some(answer) = answer else {
            return self.open_link(tab, press, link, None, window, cx);
        };
        cx.spawn_in(window, async move |browser, cx| {
            let decision = answer.await.ok();
            let open_link = |browser: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                browser.open_link(tab, press, link, decision, window, cx);
            };
            // Fails only if the window has closed.
            browser.update_in(cx, open_link).ok();
        })
        .detach();
    }

    /// Does nothing if the tab has closed.
    fn open_link(
        &mut self,
        tab: TabId,
        press: LinkPress,
        link: Box<dyn HeldLink>,
        decision: Option<LinkDecision>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.pages.contains_key(&tab) {
            return;
        }
        let as_the_website_meant = LinkDecision::Open {
            place: press.default_place(),
            url: press.url.clone(),
            new_hidden_tab_kind: None,
            new_tab_is_left_out_of_tab_lists: false,
        };
        let decision = decision.unwrap_or_else(|| as_the_website_meant.clone());
        let what = Happened::LinkPressed {
            tab,
            press,
            decision: decision.clone(),
        };
        self.tell_about_page(tab, what, cx);
        if decision == as_the_website_meant {
            return link.follow();
        }
        drop(link);
        let LinkDecision::Open {
            place,
            url,
            new_hidden_tab_kind,
            new_tab_is_left_out_of_tab_lists,
        } = decision
        else {
            return;
        };
        let opened = match place {
            LinkPlace::Here => self.navigate(tab, &url, Cause::page(), window, cx),
            LinkPlace::NewTab | LinkPlace::BackgroundTab => {
                let new_tab = NewTab {
                    opener: Some(tab),
                    show: place == LinkPlace::NewTab,
                    hidden_tab_kind: new_hidden_tab_kind,
                    is_left_out_of_tab_lists: new_tab_is_left_out_of_tab_lists,
                    ..NewTab::with_url(&url)
                };
                self.open(new_tab, Cause::page(), window, cx)
            }
        };
        if let Err(error) = opened {
            eprintln!("could not open a link: {error:#}");
        }
    }

    /// Copies what the page says about itself into the tab store.
    fn refresh_tab(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let Some(live) = self.pages.get_mut(&tab) else {
            return;
        };
        let state = live.page.state();
        // Without a connection it never loads, and then the title is still useful.
        let has_loaded = state.url.is_some() && state.live == Live::Ready;
        live.is_restored &= !has_loaded && state.title.is_empty();
        let keeps_title = live.is_restored;
        self.tabs.update(tab, cx, |tab| {
            // No page ever gets to a mod, though it can say so while it tries.
            let is_page = |url: &String| ShownInTab::at_address(url) == ShownInTab::WebPage;
            if let Some(url) = state.url.filter(is_page) {
                tab.url = url;
            }
            if !keeps_title {
                tab.title = state.title;
            }
            tab.live = state.live;
            tab.can_go_back = state.can_go_back;
            tab.can_go_forward = state.can_go_forward;
            tab.certificate = state.certificate;
        });
    }
}

fn answer_that_the_tab_is_not_loaded<Answer>() -> oneshot::Receiver<Result<Answer, String>> {
    let (sender, receiver) = oneshot::channel();
    sender.send(Err("the tab isn't loaded".into())).ok();
    receiver
}

/// The page gives up by itself after [`LONGEST_WAIT_FOR_A_PAGE_TOOL`]. One that is too busy
/// to run any script never does, so this gives up a second later.
fn give_up_on_a_busy_page<Answer: Send + 'static>(
    asked: oneshot::Receiver<Result<Answer, String>>,
    cx: &Context<Browser>,
) -> oneshot::Receiver<Result<Answer, String>> {
    let (sender, receiver) = oneshot::channel();
    let mut asked = asked.fuse();
    let longest = LONGEST_WAIT_FOR_A_PAGE_TOOL + Duration::from_secs(1);
    let mut too_late = cx.background_executor().timer(longest).fuse();
    cx.background_executor()
        .spawn(async move {
            let answer = select_biased! {
                answer = asked => answer.unwrap_or_else(|_| Err("the tab closed".into())),
                _ = too_late => Err("the page is too busy to answer".into()),
            };
            // Fails only if nobody waits any more.
            sender.send(answer).ok();
        })
        .detach();
    receiver
}
