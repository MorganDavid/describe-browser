//! Everything that touches WebKit. No WebKit type leaves this file.

use crate::{
    browser::{PageEvent, PageState, WebEngine, WebPage},
    tabs::{Live, TabId},
};
use anyhow::{Context as _, Result};
use futures::channel::mpsc::UnboundedSender;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, ProtocolObject},
};
use objc2_foundation::{
    NSDictionary, NSKeyValueChangeKey, NSKeyValueObservingOptions, NSObject,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSRect, NSString, NSURL,
    NSURLRequest, ns_string,
};
use objc2_web_kit::{
    WKNavigationAction, WKUIDelegate, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
    WKWindowFeatures,
};
use std::{
    cell::RefCell,
    ffi::c_void,
    ptr::{self, NonNull},
};

/// Creates pages that share cookies and site data. WebKit saves those itself, in your
/// Library folder, under the app's bundle ID. We never read them.
pub struct WebKit {
    data_store: Retained<WKWebsiteDataStore>,
    events: UnboundedSender<PageEvent>,
    main_thread: MainThreadMarker,
    /// The pages it made. They may have closed.
    pages: RefCell<Vec<Weak<WKWebView>>>,
}

impl WebKit {
    pub fn new(events: UnboundedSender<PageEvent>) -> Self {
        let main_thread = MainThreadMarker::new().expect("WebKit must run on the main thread");
        // SAFETY: We are on the main thread.
        let data_store = unsafe { WKWebsiteDataStore::defaultDataStore(main_thread) };
        Self {
            data_store,
            events,
            main_thread,
            pages: RefCell::default(),
        }
    }

    /// A page that loads in the background should be as large as it will be on screen,
    /// because websites choose how they look when they load. Zero if there is no other
    /// page.
    fn frame_for_new_page(&self) -> NSRect {
        let mut pages = self.pages.borrow_mut();
        pages.retain(|page| page.load().is_some());
        let frames = pages.iter().filter_map(Weak::load).map(|page| page.frame());
        let mut seen = frames.filter(|frame| frame.size.width > 0. && frame.size.height > 0.);
        seen.next_back().unwrap_or(NSRect::ZERO)
    }
}

impl WebEngine for WebKit {
    fn open_page(&self, tab: TabId, url: &str) -> Result<Box<dyn WebPage>> {
        // SAFETY: We are on the main thread.
        let configuration = unsafe {
            let configuration = WKWebViewConfiguration::new(self.main_thread);
            configuration.setWebsiteDataStore(&self.data_store);
            // Only a click or a key press may open a tab.
            configuration
                .preferences()
                .setJavaScriptCanOpenWindowsAutomatically(false);
            configuration
        };
        let page = WebKitPage::new(
            tab,
            self.frame_for_new_page(),
            &configuration,
            self.events.clone(),
            self.main_thread,
        );
        let made = Weak::from_retained(&page.web_view);
        self.pages.borrow_mut().push(made);
        page.load(url)?;
        Ok(Box::new(page))
    }
}

struct WebKitPage {
    web_view: Retained<WKWebView>,
    // The web view doesn't keep this alive.
    observer: Retained<PageObserver>,
}

impl WebKitPage {
    fn new(
        tab: TabId,
        frame: NSRect,
        configuration: &WKWebViewConfiguration,
        events: UnboundedSender<PageEvent>,
        main_thread: MainThreadMarker,
    ) -> Self {
        let observer = PageObserver::new(tab, events, main_thread);
        // SAFETY: We are on the main thread, and `drop` removes the observer
        // before either object goes away.
        let web_view = unsafe {
            let web_view = WKWebView::initWithFrame_configuration(
                WKWebView::alloc(main_thread),
                frame,
                configuration,
            );
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(&*observer)));
            for key in observed_keys() {
                web_view.addObserver_forKeyPath_options_context(
                    &observer,
                    key,
                    NSKeyValueObservingOptions::empty(),
                    ptr::null_mut(),
                );
            }
            web_view
        };
        Self { web_view, observer }
    }
}

impl Drop for WebKitPage {
    fn drop(&mut self) {
        for key in observed_keys() {
            // SAFETY: `new` added the observer for each of these keys.
            unsafe { self.web_view.removeObserver_forKeyPath(&self.observer, key) };
        }
    }
}

/// The properties behind [`PageState`].
fn observed_keys() -> [&'static NSString; 3] {
    [
        ns_string!("URL"),
        ns_string!("title"),
        ns_string!("loading"),
    ]
}

// SAFETY, for every call below: pages are only used on the main thread, because
// `Retained<WKWebView>` can't be sent to another.
impl WebPage for WebKitPage {
    fn native_view(&self) -> NonNull<c_void> {
        NonNull::from(&*self.web_view).cast()
    }

    fn state(&self) -> PageState {
        unsafe {
            PageState {
                url: self.web_view.URL().and_then(|url| address(&url)),
                title: self
                    .web_view
                    .title()
                    .map(|title| title.to_string())
                    .unwrap_or_default(),
                live: if self.web_view.isLoading() {
                    Live::Loading
                } else {
                    Live::Ready
                },
            }
        }
    }

    fn load(&self, url: &str) -> Result<()> {
        let url = NSURL::URLWithString(&NSString::from_str(url))
            .with_context(|| format!("not a valid address: {url}"))?;
        unsafe {
            self.web_view
                .loadRequest(&NSURLRequest::requestWithURL(&url))
        };
        Ok(())
    }

    fn back(&self) {
        unsafe { self.web_view.goBack() };
    }

    fn forward(&self) {
        unsafe { self.web_view.goForward() };
    }

    fn reload(&self) {
        unsafe { self.web_view.reload() };
    }
}

fn address(url: &NSURL) -> Option<String> {
    url.absoluteString().map(|url| url.to_string())
}

struct ObserverState {
    tab: TabId,
    events: UnboundedSender<PageEvent>,
}

define_class!(
    /// Passes on what one page reports. WebKit can call this while GPUI is in
    /// the middle of an update, so it only ever sends events.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ObserverState]
    struct PageObserver;

    impl PageObserver {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observe_value(
            &self,
            _key: Option<&NSString>,
            _object: Option<&AnyObject>,
            _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            self.send(PageEvent::Changed(self.ivars().tab));
        }
    }

    unsafe impl NSObjectProtocol for PageObserver {}

    #[allow(non_snake_case)]
    unsafe impl WKUIDelegate for PageObserver {
        /// WebKit needs the new page at once, and loads the address itself.
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn webView_createWebViewWithConfiguration_forNavigationAction_windowFeatures(
            &self,
            web_view: &WKWebView,
            configuration: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _features: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            let tab = TabId::new();
            // Starts at the size it will have once it is shown.
            let page = WebKitPage::new(
                tab,
                web_view.frame(),
                configuration,
                self.ivars().events.clone(),
                self.mtm(),
            );
            let new_web_view = page.web_view.clone();
            // SAFETY: We are on the main thread.
            let url = unsafe { action.request() }.URL();
            self.send(PageEvent::Opened {
                tab,
                opener: self.ivars().tab,
                url: url.and_then(|url| address(&url)).unwrap_or_default(),
                page: Box::new(page),
            });
            Some(new_web_view)
        }

        #[unsafe(method(webViewDidClose:))]
        fn webViewDidClose(&self, _web_view: &WKWebView) {
            self.send(PageEvent::Closed(self.ivars().tab));
        }
    }
);

impl PageObserver {
    fn new(
        tab: TabId,
        events: UnboundedSender<PageEvent>,
        main_thread: MainThreadMarker,
    ) -> Retained<Self> {
        let observer = Self::alloc(main_thread).set_ivars(ObserverState { tab, events });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(observer), init] }
    }

    fn send(&self, event: PageEvent) {
        // This fails only while the window is closing.
        self.ivars().events.unbounded_send(event).ok();
    }
}
