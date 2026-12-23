//! Everything that touches WebKit. No WebKit type leaves this file.

use gpui::{App, NativeView, Window};
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_foundation::{NSRect, NSString, NSURL, NSURLRequest};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};
use std::ptr::NonNull;

/// Creates pages that share cookies and site data, all held in memory.
pub struct WebEngine {
    data_store: Retained<WKWebsiteDataStore>,
    main_thread: MainThreadMarker,
}

impl WebEngine {
    pub fn new() -> Self {
        let main_thread = MainThreadMarker::new().expect("WebKit must run on the main thread");
        // SAFETY: We are on the main thread.
        let data_store = unsafe { WKWebsiteDataStore::nonPersistentDataStore(main_thread) };
        Self {
            data_store,
            main_thread,
        }
    }

    /// Opens a page and starts loading `url`. The page lives as long as the
    /// returned view.
    pub fn open_page(
        &self,
        url: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> anyhow::Result<NativeView> {
        let url = NSURL::URLWithString(&NSString::from_str(url))
            .ok_or_else(|| anyhow::anyhow!("not a valid address: {url}"))?;

        // SAFETY: We are on the main thread, and the new web view is in no
        // other view hierarchy. GPUI retains it and manages its frame.
        unsafe {
            let configuration = WKWebViewConfiguration::new(self.main_thread);
            configuration.setWebsiteDataStore(&self.data_store);
            let web_view = WKWebView::initWithFrame_configuration(
                WKWebView::alloc(self.main_thread),
                NSRect::ZERO,
                &configuration,
            );
            let view = NativeView::new(NonNull::from(&*web_view).cast(), window, cx)?;
            web_view.loadRequest(&NSURLRequest::requestWithURL(&url));
            Ok(view)
        }
    }
}
