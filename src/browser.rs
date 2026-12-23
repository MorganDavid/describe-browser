//! Everything you can do with tabs. It keeps the tab store and the live pages
//! in step, and is the only code that changes either.

use crate::tabs::{Live, TabId, TabStore};
use anyhow::Result;
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use gpui::{Context, FocusHandle, Focusable, NativeView, Window};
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
        url: String,
        page: Box<dyn WebPage>,
    },
    /// The page closed itself.
    Closed(TabId),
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

    /// Opens a tab and shows it.
    pub fn open(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) -> Result<()> {
        let tab = TabId::new();
        let page = self.engine.open_page(tab, url)?;
        self.add_page(tab, url.into(), page, window, cx)
    }

    /// Closes a tab. If it was showing, the most recently viewed one is next.
    pub fn close(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let was_shown = self.tabs.shown() == Some(tab);
        self.tabs.remove(tab, cx);
        self.pages.remove(&tab);
        if was_shown {
            self.tabs.show(self.tabs.most_recently_viewed(), cx);
            window.focus(&self.focus_handle(cx), cx);
        }
    }

    pub fn show(&mut self, tab: TabId, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.tab(tab).is_none() {
            return;
        }
        self.tabs.show(Some(tab), cx);
        window.focus(&self.focus_handle(cx), cx);
    }

    pub fn navigate(&self, tab: TabId, url: &str) -> Result<()> {
        match self.pages.get(&tab) {
            Some(live) => live.page.load(url),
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

    pub fn reload(&self, tab: TabId) -> Result<()> {
        let (Some(live), Some(tab)) = (self.pages.get(&tab), self.tabs.tab(tab)) else {
            return Ok(());
        };
        if live.page.state().url.is_none() {
            // It never loaded, so there is nothing to reload.
            return live.page.load(&tab.url);
        }
        live.page.reload();
        Ok(())
    }

    fn add_page(
        &mut self,
        tab: TabId,
        url: String,
        page: Box<dyn WebPage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        // SAFETY: The page is new, so its view is live and in no other view
        // hierarchy. GPUI retains it and manages its frame.
        let view = unsafe { NativeView::new(page.native_view(), window, cx) }?;
        (self.prepare_view)(&view);
        self.pages.insert(tab, LivePage { view, page });
        self.tabs.add(tab, url, cx);
        self.refresh_tab(tab, cx);
        self.show(tab, window, cx);
        Ok(())
    }

    fn handle_event(&mut self, event: PageEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PageEvent::Changed(tab) => self.refresh_tab(tab, cx),
            PageEvent::Opened { tab, url, page } => {
                if let Err(error) = self.add_page(tab, url, page, window, cx) {
                    eprintln!("could not open the new tab: {error:#}");
                }
            }
            PageEvent::Closed(tab) => self.close(tab, window, cx),
        }
    }

    /// Copies what the page says about itself into the tab store.
    fn refresh_tab(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let Some(live) = self.pages.get(&tab) else {
            return;
        };
        let state = live.page.state();
        self.tabs.update(tab, cx, |tab| {
            if let Some(url) = state.url {
                tab.url = url;
            }
            tab.title = state.title;
            tab.live = state.live;
        });
    }
}
