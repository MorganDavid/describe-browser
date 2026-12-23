//! Everything you can do with tabs. It keeps the tab store and the live pages
//! in step, and is the only code that changes either.

use crate::{
    causes::Cause,
    tabs::{Live, Tab, TabId, TabStore},
};
use anyhow::Result;
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use gpui::{Context, EventEmitter, FocusHandle, Focusable, NativeView, Window};
use std::{collections::HashMap, ffi::c_void, ptr::NonNull};

pub trait WebEngine {
    /// Creates a page for a tab and starts loading `url`.
    fn open_page(&self, tab: TabId, url: &str) -> Result<Box<dyn WebPage>>;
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
}

pub struct PageState {
    /// `None` until something has started to load, or if that failed.
    pub url: Option<String>,
    pub title: String,
    pub live: Live,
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
}

/// Something that happened to tabs. Sent with `cx.emit`, after it happened. Tabs that
/// come back when the browser starts send nothing.
pub struct BrowserEvent {
    pub what: Happened,
    pub cause: Cause,
}

/// Each has copies of tabs from that moment.
#[allow(clippy::enum_variant_names)]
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
    prepare_view: fn(&NativeView),
    /// Has the keyboard when no page is showing.
    empty_focus: FocusHandle,
}

struct LivePage {
    // Before `page`, so the view leaves the window before the page closes.
    view: NativeView,
    page: Box<dyn WebPage>,
    /// Whether the tab is from before the browser was closed. Then its saved title
    /// stays until the page has one.
    is_restored: bool,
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
            prepare_view,
            empty_focus: cx.focus_handle(),
        }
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

    /// Closes a tab. If it was showing, the most recently viewed one is next.
    pub fn close(&mut self, tab: TabId, cause: Cause, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.tabs.shown() == Some(tab);
        let Some(closed) = self.tabs.remove(tab, cx) else {
            return;
        };
        self.pages.remove(&tab);
        let what = Happened::TabClosed {
            tab: closed,
            was_shown,
        };
        cx.emit(BrowserEvent {
            what,
            cause: cause.clone(),
        });
        if was_shown {
            match self.tabs.most_recently_viewed() {
                Some(next) => self.show_after(next, Some(tab), true, cause, window, cx),
                None => window.focus(&self.empty_focus, cx),
            }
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
        self.tabs.show(Some(tab), cx);
        if focus_page {
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    pub fn navigate(
        &mut self,
        tab: TabId,
        url: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        match self.pages.get(&tab) {
            Some(live) => live.page.load(url),
            None if self.tabs.tab(tab).is_some() => self.load_restored_page(tab, url, window, cx),
            None => Ok(()),
        }
    }

    pub fn back(&self, tab: TabId) {
        if let Some(live) = self.pages.get(&tab) {
            live.page.back();
        }
    }

    pub fn forward(&self, tab: TabId) {
        if let Some(live) = self.pages.get(&tab) {
            live.page.forward();
        }
    }

    pub fn reload(
        &mut self,
        tab: TabId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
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
        self.put_in_window(id, page, false, window, cx)?;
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
        self.put_in_window(tab, page, true, window, cx)?;
        self.tabs.update(tab, cx, |tab| tab.url = url.into());
        self.refresh_tab(tab, cx);
        Ok(())
    }

    fn put_in_window(
        &mut self,
        tab: TabId,
        page: Box<dyn WebPage>,
        is_restored: bool,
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
            is_restored,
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
        });
    }
}
