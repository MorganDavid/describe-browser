//! For tests: stands in for WebKit, which they can't use off the main thread.

use crate::{
    browser::{PageEvent, PageState, WebEngine, WebPage},
    tabs::{Live, TabId},
};
use anyhow::{Result, ensure};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::VisualTestContext;
use std::{cell::RefCell, ffi::c_void, ptr::NonNull, rc::Rc};

/// Loading this fails at once.
pub const REFUSED_ADDRESS: &str = "https://refused.example/";

#[derive(Clone)]
pub struct FakeWeb {
    events: UnboundedSender<PageEvent>,
    /// The open pages, in the order they were opened.
    pages: Rc<RefCell<Vec<FakeState>>>,
}

/// One page, with what it was asked to do.
struct FakeState {
    tab: TabId,
    title: String,
    calls: Vec<String>,
}

struct FakePage {
    tab: TabId,
    web: FakeWeb,
}

impl FakeWeb {
    pub fn new() -> (Self, UnboundedReceiver<PageEvent>) {
        let (events, receiver) = unbounded();
        let pages = Rc::default();
        (Self { events, pages }, receiver)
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
        self.with_page(tab, |page| page.title = title.into());
        self.send(PageEvent::Changed(tab), cx);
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
            live: Live::Ready,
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
}

impl Drop for FakePage {
    fn drop(&mut self) {
        let mut pages = self.web.pages.borrow_mut();
        pages.retain(|page| page.tab != self.tab);
    }
}
