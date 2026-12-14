//! Asks each page which icons it names, with a small script in the browser itself. It isn't a
//! site mod, so it also runs where those may not.

use super::{PageObserver, address, settled_address};
use crate::{
    site_icons::{IconLink, PageIconEvent},
    tabs::TabId,
};
use futures::channel::mpsc::UnboundedSender;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSString, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
    WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use serde::Deserialize;
use std::cell::{Cell, RefCell};

const SCRIPT: &str = include_str!("tell_icon_links.js");

/// Lets the script into the pages of this configuration. Call this once for each. Pages that
/// a page opens have it already.
pub(super) fn let_script_into_pages_of(
    configuration: &WKWebViewConfiguration,
    main_thread: MainThreadMarker,
) {
    let world = find_world(main_thread);
    // SAFETY: We are on the main thread.
    unsafe {
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(main_thread),
            &NSString::from_str(SCRIPT),
            WKUserScriptInjectionTime::AtDocumentEnd,
            true,
            &world,
        );
        let controller = configuration.userContentController();
        controller.addUserScript(&script);
        controller.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*MessageHandler::new(main_thread)),
            &world,
            ns_string!("iconLinks"),
        );
    }
}

/// Scripts in another world, such as those of the website, can't reach ours.
fn find_world(main_thread: MainThreadMarker) -> Retained<WKContentWorld> {
    // SAFETY: We are on the main thread.
    unsafe { WKContentWorld::worldWithName(ns_string!("icon links"), main_thread) }
}

#[derive(Deserialize)]
struct Message {
    url: String,
    #[serde(rename = "isDark")]
    is_dark: bool,
    links: Vec<IconLink>,
}

define_class!(
    /// Hears the script in every page. WebKit keeps it alive.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't implement
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct MessageHandler;

    unsafe impl NSObjectProtocol for MessageHandler {}

    // SAFETY: WebKit calls this on the main thread.
    #[allow(non_snake_case)]
    unsafe impl WKScriptMessageHandler for MessageHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn userContentController_didReceiveScriptMessage(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            let delegate =
                unsafe { message.webView() }.and_then(|page| unsafe { page.navigationDelegate() });
            let body = unsafe { message.body() }.downcast::<NSString>().ok();
            let (Some(delegate), Some(body)) = (delegate, body) else {
                return; // The page has closed.
            };
            let observer: &AnyObject = (*delegate).as_ref();
            if let Some(observer) = observer.downcast_ref::<PageObserver>()
                && let Ok(Message {
                    url,
                    is_dark,
                    links,
                }) = serde_json::from_str(&body.to_string())
            {
                observer.icon_links().tell_links(url, is_dark, links);
            }
        }
    }
);

impl MessageHandler {
    fn new(main_thread: MainThreadMarker) -> Retained<Self> {
        let handler = Self::alloc(main_thread).set_ivars(());
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(handler), init] }
    }
}

/// Follows one page, and says what matters for its icon.
pub(super) struct IconLinksOfPage {
    tab: TabId,
    events: UnboundedSender<PageIconEvent>,
    /// The last one that was told.
    url: RefCell<String>,
    is_loading: Cell<bool>,
}

impl IconLinksOfPage {
    pub fn new(tab: TabId, events: UnboundedSender<PageIconEvent>) -> Self {
        Self {
            tab,
            events,
            url: RefCell::default(),
            is_loading: Cell::default(),
        }
    }

    pub fn tell_that_it_loads(&self, url: String) {
        self.url.replace(url.clone());
        self.is_loading.set(true);
        self.send(PageIconEvent::Loads { tab: self.tab, url });
    }

    pub fn tell_that_it_stopped(&self) {
        if self.is_loading.replace(false) {
            self.send(PageIconEvent::StoppedLoading(self.tab));
        }
    }

    pub fn tell_that_it_closed(&self) {
        self.send(PageIconEvent::Closed(self.tab));
    }

    /// Call this when the address changed, or whether it loads.
    pub fn look_at(&self, page: &WKWebView) {
        // SAFETY: We are on the main thread.
        let (url, is_loading) = unsafe { (page.URL(), page.isLoading()) };
        let url = url.and_then(|url| address(&url)).unwrap_or_default();
        if !url.is_empty() && *self.url.borrow() != url {
            if settled_address(page).is_some() {
                self.url.replace(url.clone());
                self.send(PageIconEvent::Moved { tab: self.tab, url });
                ask_again(page);
            } else if is_loading {
                // It was sent on to another address.
                self.tell_that_it_loads(url);
            }
        }
        if !is_loading {
            self.tell_that_it_stopped();
        }
    }

    fn tell_links(&self, url: String, is_dark: bool, links: Vec<IconLink>) {
        self.send(PageIconEvent::NamesIcons {
            tab: self.tab,
            url,
            is_dark,
            links,
        });
    }

    fn send(&self, event: PageIconEvent) {
        // This fails only while the window is closing.
        self.events.unbounded_send(event).ok();
    }
}

/// Does nothing if the script hasn't run yet, because then it will tell by itself.
fn ask_again(page: &WKWebView) {
    // SAFETY: We are on the main thread.
    unsafe {
        page.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            ns_string!("globalThis.tellIconLinks?.()"),
            None,
            &find_world(page.mtm()),
            None,
        );
    }
}
