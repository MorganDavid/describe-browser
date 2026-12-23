//! For tests: stands in for WebKit, which they can't use off the main thread.

use crate::{
    browser::{HeldLink, LinkPress, PageEvent, PageState, Search, WebEngine, WebPage},
    tabs::{Live, TabId},
};
use anyhow::{Result, ensure};
use futures::channel::{
    mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
    oneshot,
};
use gpui::VisualTestContext;
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::NonNull,
    rc::Rc,
};

/// Loading this fails at once.
pub const REFUSED_ADDRESS: &str = "https://refused.example/";

#[derive(Clone)]
pub struct FakeWeb {
    events: UnboundedSender<PageEvent>,
    /// The open pages, in the order they were opened.
    pages: Rc<RefCell<Vec<FakeState>>>,
    /// Whether new pages load until their title is set. Otherwise they are done at
    /// once.
    pub pages_keep_loading: Rc<Cell<bool>>,
}

/// One page, with what it was asked to do.
struct FakeState {
    tab: TabId,
    title: String,
    is_loading: bool,
    calls: Vec<String>,
}

struct FakePage {
    tab: TabId,
    web: FakeWeb,
}

impl FakeWeb {
    pub fn new() -> (Self, UnboundedReceiver<PageEvent>) {
        let (events, receiver) = unbounded();
        let web = Self {
            events,
            pages: Rc::default(),
            pages_keep_loading: Rc::default(),
        };
        (web, receiver)
    }

    pub fn is_open(&self, tab: TabId) -> bool {
        self.pages.borrow().iter().any(|page| page.tab == tab)
    }

    /// In the order they were opened.
    pub fn open_tabs(&self) -> Vec<TabId> {
        self.pages.borrow().iter().map(|page| page.tab).collect()
    }

    pub fn page(&self, tab: TabId) -> Box<dyn WebPage> {
        self.pages.borrow_mut().push(FakeState {
            tab,
            title: String::new(),
            is_loading: self.pages_keep_loading.get(),
            calls: Vec::new(),
        });
        Box::new(FakePage {
            tab,
            web: self.clone(),
        })
    }

    pub fn send(&self, event: PageEvent, cx: &mut VisualTestContext) {
        self.events.unbounded_send(event).unwrap();
        cx.run_until_parked();
    }

    pub fn set_title(&self, tab: TabId, title: &str, cx: &mut VisualTestContext) {
        self.with_page(tab, |page| {
            page.title = title.into();
            page.is_loading = false;
        });
        self.send(PageEvent::Changed(tab), cx);
    }

    /// Clicks a link. The page's calls say whether it was followed or refused.
    pub fn press_link(&self, tab: TabId, press: LinkPress, cx: &mut VisualTestContext) {
        let link = Box::new(FakeLink {
            tab,
            web: self.clone(),
            url: press.url.clone(),
            is_followed: false,
        });
        self.send(PageEvent::LinkPressed { tab, press, link }, cx);
    }

    pub fn reach(&self, tab: TabId, url: &str, cx: &mut VisualTestContext) {
        let url = url.into();
        self.send(PageEvent::Reached { tab, url }, cx);
    }

    pub fn calls(&self, tab: TabId) -> Vec<String> {
        self.with_page(tab, |page| page.calls.clone())
    }

    fn with_page<Output>(&self, tab: TabId, act: impl FnOnce(&mut FakeState) -> Output) -> Output {
        let mut pages = self.pages.borrow_mut();
        act(pages.iter_mut().find(|page| page.tab == tab).unwrap())
    }
}

impl WebEngine for FakeWeb {
    fn open_page(&self, tab: TabId, url: &str) -> Result<Box<dyn WebPage>> {
        let page = self.page(tab);
        page.load(url)?;
        Ok(page)
    }
}

impl FakePage {
    fn call(&self, call: String) {
        self.web.with_page(self.tab, |page| page.calls.push(call));
    }
}

impl WebPage for FakePage {
    fn native_view(&self) -> NonNull<c_void> {
        // Test windows never read the pointer.
        NonNull::dangling()
    }
    fn state(&self) -> PageState {
        PageState {
            url: Some("https://example.com/".into()),
            title: self.web.with_page(self.tab, |page| page.title.clone()),
            live: match self.web.with_page(self.tab, |page| page.is_loading) {
                true => Live::Loading,
                false => Live::Ready,
            },
        }
    }
    fn load(&self, url: &str) -> Result<()> {
        ensure!(url != REFUSED_ADDRESS, "refused");
        self.call(format!("load {url}"));
        Ok(())
    }
    fn back(&self) {
        self.call("back".into());
    }
    fn forward(&self) {
        self.call("forward".into());
    }
    fn reload(&self) {
        self.call("reload".into());
    }
    /// Finds only "here".
    fn find(&self, search: Search, found: oneshot::Sender<bool>) {
        found.send(search.text == "here").ok();
        self.call(format!("find {search:?}"));
    }
    fn set_zoom(&self, zoom: f64) {
        self.call(format!("zoom {zoom}"));
    }
}

struct FakeLink {
    tab: TabId,
    web: FakeWeb,
    url: String,
    is_followed: bool,
}

impl HeldLink for FakeLink {
    fn follow(mut self: Box<Self>) {
        self.is_followed = true;
    }
}

impl Drop for FakeLink {
    fn drop(&mut self) {
        let what = if self.is_followed { "follow" } else { "refuse" };
        let mut pages = self.web.pages.borrow_mut();
        // It may have closed.
        if let Some(page) = pages.iter_mut().find(|page| page.tab == self.tab) {
            page.calls.push(format!("{what} {}", self.url));
        }
    }
}

impl Drop for FakePage {
    fn drop(&mut self) {
        let mut pages = self.web.pages.borrow_mut();
        pages.retain(|page| page.tab != self.tab);
    }
}
