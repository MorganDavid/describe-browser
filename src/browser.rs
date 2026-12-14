//! Everything you can do with tabs. It keeps the tab store and the live pages
//! in step, and is the only code that changes either.

mod text_in_page;

pub use text_in_page::{
    FoundText, HighlightColor, TextHighlight, TextMatch, TextRange, TextSearch,
};

use crate::{
    causes::Cause,
    tabs::{Live, Tab, TabId, TabStore},
};
use anyhow::Result;
use futures::{
    FutureExt, StreamExt,
    channel::{mpsc::UnboundedReceiver, oneshot},
    select_biased,
};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, Modifiers, MouseButton, NativeView, Window,
};
use std::{
    collections::HashMap,
    ffi::c_void,
    ptr::NonNull,
    time::{Duration, Instant},
};

/// What happens in a page this long after a mod asked it to go somewhere counts as
/// caused by that mod. Nothing says for sure what a page does because of what.
const A_PAGE_REACTS_WITHIN: Duration = Duration::from_secs(10);

/// A page that is busy with itself can't answer. Then nobody should wait for it forever.
const LONGEST_SEARCH: Duration = Duration::from_secs(5);

pub trait WebEngine {
    /// Creates a page for a tab and starts loading `url`.
    fn open_page(&self, tab: TabId, url: &str) -> Result<Box<dyn WebPage>>;
    /// Whether websites are told that you like them dark, in open pages and in all that open
    /// later. They are light until this is called, whatever macOS says.
    fn set_dark_mode(&self, is_dark: bool);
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
}

impl NewTab {
    /// One that is shown, and wasn't opened from another.
    pub fn with_url(url: &str) -> Self {
        Self {
            id: TabId::new(),
            url: url.into(),
            opener: None,
            show: true,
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
    /// Has the keyboard when no page is showing.
    empty_focus: FocusHandle,
}

/// A tab that has closed, for as long as nobody knows which one is next. Its page stays
/// on screen. Otherwise you would see an empty window in between.
struct LeavingTab {
    tab: TabId,
    /// `None` if it never had one.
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
        Self {
            tabs: TabStore::default(),
            pages: HashMap::new(),
            engine,
            decider: None,
            leaving: None,
            prepare_view,
            empty_focus: cx.focus_handle(),
        }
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

    /// The view of the tab that is showing.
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
        tabs: Vec<Tab>,
        shown: Option<TabId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tabs.restore(tabs, cx);
        let shown = shown.filter(|shown| self.tabs.tab(*shown).is_some());
        if let Some(shown) = shown.or_else(|| self.tabs.most_recently_viewed()) {
            self.bring_on_screen(shown, true, window, cx);
        }
    }

    /// Opens a tab. Its page loads at once.
    pub fn open(
        &mut self,
        new_tab: NewTab,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let page = self.engine.open_page(new_tab.id, &new_tab.url)?;
        self.add_page(new_tab, page, cause, window, cx)
    }

    /// Closes a tab. If it was showing, another is next: the one that the decider wants,
    /// or the most recently viewed one.
    pub fn close(&mut self, tab: TabId, cause: Cause, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.tabs.shown() == Some(tab);
        let Some(closed) = self.tabs.remove(tab, cx) else {
            return;
        };
        let page = self.pages.remove(&tab);
        let what = Happened::TabClosed {
            tab: closed.clone(),
            was_shown,
        };
        cx.emit(BrowserEvent {
            what,
            cause: cause.clone(),
        });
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

    /// Loads the page of a tab from before the browser was closed, without showing it.
    pub fn load(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        match self.tabs.tab(tab) {
            Some(known) if !self.pages.contains_key(&tab) => {
                let url = known.url.clone();
                self.load_restored_page(tab, &url, window, cx)
            }
            _ => Ok(()),
        }
    }

    /// With `focus_page`, the page gets the keyboard.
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
        self.tabs.show(Some(tab), cx);
        if focus_page {
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    pub fn navigate(
        &mut self,
        tab: TabId,
        url: &str,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let result = match self.pages.get(&tab) {
            Some(live) => live.page.load(url),
            None if self.tabs.tab(tab).is_some() => self.load_restored_page(tab, url, window, cx),
            None => Ok(()),
        };
        self.note_who_sent_it(tab, cause, cx);
        result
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
        let Some(known) = self.tabs.tab(tab) else {
            return Ok(());
        };
        let Some(live) = self.pages.get(&tab) else {
            let url = known.url.clone();
            return self.load_restored_page(tab, &url, window, cx);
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

    fn add_page(
        &mut self,
        new_tab: NewTab,
        page: Box<dyn WebPage>,
        cause: Cause,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let NewTab {
            id,
            url,
            opener,
            show,
        } = new_tab;
        self.put_in_window(id, page, None, window, cx)?;
        self.note_who_sent_it(id, cause.clone(), cx);
        self.tabs.add(id, url, opener, cx);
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
        Ok(())
    }

    /// For a tab that has had no page since the browser was opened.
    fn load_restored_page(
        &mut self,
        tab: TabId,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // A page can open a window without an address, and write in it.
        let url = if url.is_empty() { "about:blank" } else { url };
        let page = self.engine.open_page(tab, url)?;
        // It was there before, so coming back there isn't news.
        let last_url = self.tabs.tab(tab).map(|tab| tab.url.clone());
        self.put_in_window(tab, page, last_url, window, cx)?;
        self.tabs.update(tab, cx, |tab| tab.url = url.into());
        self.refresh_tab(tab, cx);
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
        let page = LivePage {
            view,
            page,
            is_restored: restored_url.is_some(),
            reached_url: restored_url,
            sent_by: None,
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
                let new_tab = NewTab {
                    id,
                    url,
                    opener: Some(opener),
                    show: true,
                };
                let opened = self.add_page(new_tab, page, Cause::page(), window, cx);
                if let Err(error) = opened {
                    eprintln!("could not open the new tab: {error:#}");
                }
            }
            PageEvent::Closed(tab) => self.close(tab, Cause::page(), window, cx),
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
        let LinkDecision::Open { place, url } = decision else {
            return;
        };
        let opened = match place {
            LinkPlace::Here => self.navigate(tab, &url, Cause::page(), window, cx),
            LinkPlace::NewTab | LinkPlace::BackgroundTab => {
                let new_tab = NewTab {
                    opener: Some(tab),
                    show: place == LinkPlace::NewTab,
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
            if let Some(url) = state.url {
                tab.url = url;
            }
            if !keeps_title {
                tab.title = state.title;
            }
            tab.live = state.live;
            tab.can_go_back = state.can_go_back;
            tab.can_go_forward = state.can_go_forward;
        });
    }
}
