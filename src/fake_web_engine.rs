//! For tests: stands in for WebKit, which they can't use off the main thread.

use crate::{
    browser::{PageEvent, PageState, WebEngine, WebPage},
    tabs::{Live, TabId},
};
use anyhow::Result;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::VisualTestContext;
use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr::NonNull, rc::Rc};

#[derive(Clone)]
pub struct FakeWeb {
    events: UnboundedSender<PageEvent>,
    /// The open pages, with what each was asked to do.
    pages: Rc<RefCell<HashMap<TabId, FakeState>>>,
}

#[derive(Default)]
struct FakeState {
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
        self.pages.borrow().contains_key(&tab)
    }

    /// In the order they were opened.
    pub fn open_tabs(&self) -> Vec<TabId> {
        let mut tabs: Vec<_> = self.pages.borrow().keys().copied().collect();
        tabs.sort_by_key(|tab| tab.as_number());
        tabs
    }

    pub fn page(&self, tab: TabId) -> Box<dyn WebPage> {
        self.pages.borrow_mut().insert(tab, FakeState::default());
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
        self.pages.borrow_mut().get_mut(&tab).unwrap().title = title.into();
        self.send(PageEvent::Changed(tab), cx);
    }

    pub fn calls(&self, tab: TabId) -> Vec<String> {
        self.pages.borrow()[&tab].calls.clone()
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
        let mut pages = self.web.pages.borrow_mut();
        pages.get_mut(&self.tab).unwrap().calls.push(call);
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
            title: self.web.pages.borrow()[&self.tab].title.clone(),
            live: Live::Ready,
        }
    }
    fn load(&self, url: &str) -> Result<()> {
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
        self.web.pages.borrow_mut().remove(&self.tab);
    }
}
