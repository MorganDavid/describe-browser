//! Everything that touches WebKit. No WebKit type leaves this box.

mod certificates;
mod downloads;
mod failure_page;
mod full_page_access;
mod icon_links;
mod native_password_manager;
mod questions_of_page;
mod site_mods_in_webkit;
mod text_in_pages;
mod tools_of_pages;

use crate::{
    browser::{
        HeldLink, HighlightColor, LaterAnswerOfScript, LaterFoundText, LaterPictureOfPage,
        LaterResultOfTool, LaterToolsOfPage, LinkPress, PageEvent, PageState, SavedPageState,
        TextHighlight, TextRange, TextSearch, WebEngine, WebPage, WebsiteData,
    },
    downloads::FileEvent,
    page_questions::PageQuestion,
    site_icons::PageIconEvent,
    site_mods::{SiteModEngine, SiteModEvent},
    tabs::{Certificate, Live, ShownInTab, TabId},
    user_agent::USER_AGENT_THAT_WEBSITES_SEE,
};
use anyhow::{Context as _, Result};
use block2::{DynBlock, RcBlock};
use certificates::{AcceptedCertificates, CertificateReader, Server, ShownCertificate};
use downloads::{Downloads, decide_about_response};
use failure_page::{
    Failure, HTTP_ERROR, PressedButton, UnsafeWebsite, WarningButton, read_pressed_button,
    write_failure_page, write_warning,
};
use full_page_access::KeeperOfConsoleLines;
use futures::channel::{mpsc::UnboundedSender, oneshot};
use gpui::{Modifiers, MouseButton};
use icon_links::{IconLinksOfPage, let_script_into_pages_of};
use native_password_manager::NativePasswordManager;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Bool, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization as _, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSEventModifierFlags, NSView, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSDictionary, NSError, NSHTTPURLResponse, NSKeyValueChangeKey,
    NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSObjectProtocol,
    NSRect, NSSet, NSString, NSURL, NSURLAuthenticationChallenge, NSURLConnection, NSURLCredential,
    NSURLErrorFailingURLErrorKey, NSURLRequest, NSURLRequestCachePolicy,
    NSURLSessionAuthChallengeDisposition, ns_string,
};
use objc2_web_kit::{
    WKDownload, WKFrameInfo, WKMediaCaptureState, WKMediaCaptureType, WKMediaPlaybackState,
    WKNavigation, WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate,
    WKNavigationResponse, WKNavigationResponsePolicy, WKNavigationType, WKOpenPanelParameters,
    WKPermissionDecision, WKPreferences, WKSecurityOrigin, WKUIDelegate, WKWebView,
    WKWebViewConfiguration, WKWebsiteDataStore, WKWebsiteDataTypeCookies, WKWindowFeatures,
};
use questions_of_page::{
    describe_choice_of_files, describe_message, describe_request_for_text,
    describe_wish_for_devices, describe_yes_or_no,
};
use site_mods_in_webkit::{EngineForSiteMods, SiteModsInWebKit, TabOfPage};
use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::{self, NonNull},
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};
use text_in_pages::{TextInPage, ask_whether_page_is_empty, let_text_script_into_pages_of};
use tools_of_pages::let_tools_script_into_pages_of;
use uuid::Uuid;

/// How long an address that we load may send nothing. The usual minute would also end the
/// download of a file that comes slowly. WebKit has no such limit for links.
const LONGEST_SILENCE: Duration = Duration::from_secs(60 * 60);
/// If the process of a page ends again within this time, the page isn't loaded again by
/// itself, so that one that always crashes doesn't do it forever.
const A_PAGE_MAY_CRASH_AGAIN_AFTER: Duration = Duration::from_secs(60);

/// Creates pages that share cookies and site data. WebKit saves those itself, in your
/// Library folder, under the app's bundle ID. We never read them.
pub struct WebKit {
    data_store: Retained<WKWebsiteDataStore>,
    for_every_page: ForEveryPage,
    main_thread: MainThreadMarker,
}

/// What each page needs, also one that another page opens.
#[derive(Clone)]
struct ForEveryPage {
    events: UnboundedSender<PageEvent>,
    icon_events: UnboundedSender<PageIconEvent>,
    questions: UnboundedSender<PageQuestion>,
    downloads: Retained<Downloads>,
    accepted_certificates: AcceptedCertificates,
    /// `None` if macOS is too old.
    site_mods: Option<Rc<SiteModsInWebKit>>,
    /// `None` if this macOS can't open it on a page.
    native_password_manager: Option<NativePasswordManager>,
    /// Those that were made. They may have closed.
    pages: Rc<RefCell<Vec<Weak<WKWebView>>>>,
    /// Whether websites are told that you like them dark.
    is_dark: Rc<Cell<bool>>,
}

impl WebKit {
    /// What site mods save is kept apart for each setup.
    pub fn new(
        events: UnboundedSender<PageEvent>,
        icon_events: UnboundedSender<PageIconEvent>,
        questions: UnboundedSender<PageQuestion>,
        file_events: UnboundedSender<FileEvent>,
        site_mod_events: UnboundedSender<SiteModEvent>,
        id_of_setup: Uuid,
    ) -> Self {
        let main_thread = MainThreadMarker::new().expect("WebKit must run on the main thread");
        // SAFETY: We are on the main thread.
        let data_store = unsafe { WKWebsiteDataStore::defaultDataStore(main_thread) };
        let accepted_certificates = AcceptedCertificates::default();
        Self {
            data_store,
            for_every_page: ForEveryPage {
                events,
                icon_events,
                questions,
                downloads: Downloads::new(file_events, accepted_certificates.clone(), main_thread),
                accepted_certificates,
                site_mods: SiteModsInWebKit::new(site_mod_events, id_of_setup, main_thread),
                native_password_manager: NativePasswordManager::new(main_thread),
                pages: Rc::default(),
                is_dark: Rc::default(),
            },
            main_thread,
        }
    }

    /// Runs mods in the pages that this makes.
    pub fn site_mod_engine(&self) -> impl SiteModEngine + use<> {
        EngineForSiteMods(self.for_every_page.site_mods.clone())
    }

    /// A page that loads in the background should be as large as it will be on screen,
    /// because websites choose how they look when they load. Zero if there is no other
    /// page.
    fn frame_for_new_page(&self) -> NSRect {
        let mut pages = self.for_every_page.pages.borrow_mut();
        pages.retain(|page| page.load().is_some());
        let frames = pages.iter().filter_map(Weak::load).map(|page| page.frame());
        let mut seen = frames.filter(|frame| frame.size.width > 0. && frame.size.height > 0.);
        seen.next_back().unwrap_or(NSRect::ZERO)
    }
}

impl WebEngine for WebKit {
    fn open_page(
        &self,
        tab: TabId,
        url: &str,
        saved: Option<&SavedPageState>,
    ) -> Result<Box<dyn WebPage>> {
        // SAFETY: We are on the main thread.
        let configuration = unsafe {
            let configuration = WKWebViewConfiguration::new(self.main_thread);
            configuration.setWebsiteDataStore(&self.data_store);
            // Only a click or a key press may open a tab.
            let preferences = configuration.preferences();
            preferences.setJavaScriptCanOpenWindowsAutomatically(false);
            // WebKit doesn't let pages fill the screen by itself.
            preferences.setElementFullscreenEnabled(true);
            let_videos_float_in_picture_in_picture(&preferences);
            configuration
        };
        let_script_into_pages_of(&configuration, self.main_thread);
        let_text_script_into_pages_of(&configuration, self.main_thread);
        let_tools_script_into_pages_of(&configuration, self.main_thread);
        if let Some(password_manager) = &self.for_every_page.native_password_manager {
            password_manager.show_key_in_pages_of(&configuration, self.main_thread);
        }
        if let Some(site_mods) = &self.for_every_page.site_mods {
            site_mods.let_into_pages_of(&configuration);
        }
        let page = WebKitPage::new(
            tab,
            self.frame_for_new_page(),
            &configuration,
            self.for_every_page.clone(),
            self.main_thread,
        );
        match saved {
            Some(saved) => page.come_back_to(saved, url)?,
            None => page.load(url)?,
        }
        Ok(Box::new(page))
    }

    fn set_dark_mode(&self, is_dark: bool) {
        let ForEveryPage {
            pages,
            is_dark: current,
            ..
        } = &self.for_every_page;
        if current.replace(is_dark) == is_dark {
            return;
        }
        // Not while the list is borrowed, because WebKit may call us.
        let open: Vec<_> = pages.borrow().iter().filter_map(Weak::load).collect();
        for page in open {
            make_dark_or_light(&page, is_dark);
        }
    }

    fn clear_website_data(&self, kind: WebsiteData, when_done: Box<dyn FnOnce()>) {
        // SAFETY: We are on the main thread, and WebKit calls the block there once.
        unsafe {
            let types = match kind {
                WebsiteData::Cookies => NSSet::from_slice(&[WKWebsiteDataTypeCookies]),
                WebsiteData::Everything => {
                    WKWebsiteDataStore::allWebsiteDataTypes(self.main_thread)
                }
            };
            let when_done = Cell::new(Some(when_done));
            let block = RcBlock::new(move || {
                if let Some(when_done) = when_done.take() {
                    when_done();
                }
            });
            self.data_store
                .removeDataOfTypes_modifiedSince_completionHandler(
                    &types,
                    &NSDate::distantPast(),
                    &block,
                );
        }
    }
}

/// Otherwise a page follows macOS, which may differ from the browser around it.
/// With its Core Animation layer, as macOS rounds its own views, so that the corners are cut
/// off: what is behind the page shows there. 0 makes them square.
fn round_corners_of_page(page: &WKWebView, radius: f64) {
    // SAFETY: An NSView's `layer` is a `CALayer`, which has these setters. Pages are made and
    // changed on the main thread. GPUI decides the view's frame, whether it is hidden and its
    // order, but leaves its layer alone.
    unsafe {
        let _: () = msg_send![page, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![page, layer];
        let Some(layer) = layer.as_ref() else {
            return;
        };
        let _: () = msg_send![layer, setCornerRadius: radius];
        let _: () = msg_send![layer, setMasksToBounds: radius > 0.];
        // kCACornerCurveContinuous: the smooth corners of macOS, not a quarter of a circle.
        let _: () = msg_send![layer, setCornerCurve: ns_string!("continuous")];
    }
}

fn make_dark_or_light(page: &WKWebView, is_dark: bool) {
    // SAFETY: AppKit has had both since macOS 10.14.
    let name = unsafe {
        match is_dark {
            true => NSAppearanceNameDarkAqua,
            false => NSAppearanceNameAqua,
        }
    };
    page.setAppearance(NSAppearance::appearanceNamed(name).as_deref());
}

struct WebKitPage {
    /// Closes before the page does.
    tab_for_site_mods: Option<TabOfPage>,
    web_view: Retained<WKWebView>,
    // The web view doesn't keep this alive.
    observer: Retained<PageObserver>,
    /// How round its corners are now, in points, so that asking again each frame costs nothing.
    corner_radius: Cell<f64>,
    keeper_of_console_lines: KeeperOfConsoleLines,
}

impl WebKitPage {
    fn new(
        tab: TabId,
        frame: NSRect,
        configuration: &WKWebViewConfiguration,
        for_every_page: ForEveryPage,
        main_thread: MainThreadMarker,
    ) -> Self {
        let site_mods = for_every_page.site_mods.clone();
        let (pages, is_dark) = (for_every_page.pages.clone(), for_every_page.is_dark.get());
        let observer = PageObserver::new(tab, for_every_page, main_thread);
        // SAFETY: We are on the main thread, and `drop` removes the observer
        // before either object goes away.
        let web_view = unsafe {
            let web_view = WKWebView::initWithFrame_configuration(
                WKWebView::alloc(main_thread),
                frame,
                configuration,
            );
            web_view.setUIDelegate(Some(ProtocolObject::from_ref(&*observer)));
            web_view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*observer)));
            // Swipe with two fingers to go back or forward, and pinch to zoom, as in Safari.
            web_view.setAllowsBackForwardNavigationGestures(true);
            web_view.setAllowsMagnification(true);
            web_view.setCustomUserAgent(Some(&NSString::from_str(USER_AGENT_THAT_WEBSITES_SEE)));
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
        // Before it loads, because websites choose how they look then.
        make_dark_or_light(&web_view, is_dark);
        pages.borrow_mut().push(Weak::from_retained(&web_view));
        Self {
            tab_for_site_mods: site_mods.map(|site_mods| site_mods.add_page(&web_view)),
            web_view,
            observer,
            corner_radius: Cell::new(0.),
            keeper_of_console_lines: KeeperOfConsoleLines::default(),
        }
    }
}

impl WebKitPage {
    /// Loads where the page was when it was saved, or else `url`.
    fn come_back_to(&self, saved: &SavedPageState, url: &str) -> Result<()> {
        let state = NSData::with_bytes(&saved.understood_only_by_the_engine);
        // SAFETY: We are on the main thread, and WebKit made these bytes itself.
        unsafe {
            self.web_view.setInteractionState(Some(&state));
            self.web_view.setPageZoom(saved.zoom);
        }
        match unsafe { self.web_view.URL() }.and_then(|url| address(&url)) {
            Some(restored) => {
                self.observer.icon_links().tell_that_it_loads(restored);
                Ok(())
            }
            // WebKit couldn't use them.
            None => self.load(url),
        }
    }
}

impl Drop for WebKitPage {
    fn drop(&mut self) {
        for key in observed_keys() {
            // SAFETY: `new` added the observer for each of these keys.
            unsafe { self.web_view.removeObserver_forKeyPath(&self.observer, key) };
        }
        self.observer.icon_links().tell_that_it_closed();
    }
}

/// The properties behind [`PageState`].
fn observed_keys() -> [&'static NSString; 8] {
    [
        ns_string!("URL"),
        ns_string!("title"),
        ns_string!("loading"),
        ns_string!("canGoBack"),
        ns_string!("canGoForward"),
        ns_string!("serverTrust"),
        ns_string!("cameraCaptureState"),
        ns_string!("microphoneCaptureState"),
    ]
}

// SAFETY, for every call below: pages are only used on the main thread, because
// `Retained<WKWebView>` can't be sent to another.
impl WebPage for WebKitPage {
    fn native_view(&self) -> NonNull<c_void> {
        NonNull::from(&*self.web_view).cast()
    }

    fn state(&self) -> PageState {
        let (can_go_back, can_go_forward) =
            unsafe { (self.web_view.canGoBack(), self.web_view.canGoForward()) };
        // Muted counts too: the call goes on.
        let is_using_camera_or_microphone = unsafe {
            self.web_view.cameraCaptureState() != WKMediaCaptureState::None
                || self.web_view.microphoneCaptureState() != WKMediaCaptureState::None
        };
        let waits = self.tab_for_site_mods.as_ref();
        if let Some(url) = waits.and_then(TabOfPage::waits_with) {
            return PageState {
                url: address(&url),
                title: String::new(),
                live: Live::Loading,
                can_go_back,
                can_go_forward,
                certificate: None,
                is_using_camera_or_microphone,
            };
        }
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
                can_go_back,
                can_go_forward,
                certificate: self.observer.find_certificate(&self.web_view),
                is_using_camera_or_microphone,
            }
        }
    }

    fn load(&self, url: &str) -> Result<()> {
        let url = NSURL::URLWithString(&NSString::from_str(url))
            .with_context(|| format!("not a valid address: {url}"))?;
        let icon_links = self.observer.icon_links();
        icon_links.tell_that_it_loads(address(&url).unwrap_or_default());
        let request = NSURLRequest::requestWithURL_cachePolicy_timeoutInterval(
            &url,
            NSURLRequestCachePolicy::UseProtocolCachePolicy,
            LONGEST_SILENCE.as_secs_f64(),
        );
        let tab = self.tab_for_site_mods.as_ref();
        if !tab.is_some_and(|tab| tab.must_wait_with(&request)) {
            unsafe { self.web_view.loadRequest(&request) };
        }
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

    fn zoom(&self) -> f64 {
        unsafe { self.web_view.pageZoom() }
    }

    fn set_zoom(&self, zoom: f64) {
        unsafe { self.web_view.setPageZoom(zoom) };
    }

    fn find_text(&self, search: &TextSearch) -> LaterFoundText {
        self.observer.text_in_page().find(&self.web_view, search)
    }

    fn highlight_text(&self, highlight: &TextHighlight) {
        let text = self.observer.text_in_page();
        text.highlight(&self.web_view, highlight);
    }

    fn remove_highlights_of(&self, owner: &str) {
        let text = self.observer.text_in_page();
        text.remove_highlights_of(&self.web_view, owner);
    }

    fn recolor_highlights(&self, colors: &[HighlightColor]) {
        let text = self.observer.text_in_page();
        text.recolor_highlights(&self.web_view, colors);
    }

    fn scroll_to_text(&self, range: &TextRange) {
        self.observer
            .text_in_page()
            .scroll_to(&self.web_view, range);
    }

    fn open_native_password_manager(&self) {
        self.observer.open_native_password_manager(&self.web_view);
    }

    fn save_state(&self) -> SavedPageState {
        let state = unsafe { self.web_view.interactionState() };
        let state = state.and_then(|state| state.downcast::<NSData>().ok());
        SavedPageState {
            // Empty if WebKit has none, and then the address is loaded instead.
            understood_only_by_the_engine: state.map(|state| state.to_vec()).unwrap_or_default(),
            zoom: self.zoom(),
        }
    }

    fn set_corner_radius(&self, radius: f64) {
        if self.corner_radius.replace(radius) != radius {
            round_corners_of_page(&self.web_view, radius);
        }
    }

    fn is_on_screen(&self) -> bool {
        // GPUI hides the view, or what it is in, while nothing draws it.
        let view: &NSView = &self.web_view;
        view.window().is_some() && !view.isHiddenOrHasHiddenAncestor()
    }

    fn ask_whether_video_or_audio_plays(&self) -> oneshot::Receiver<bool> {
        let (sender, receiver) = oneshot::channel();
        let sender = Cell::new(Some(sender));
        let answer = RcBlock::new(move |state: WKMediaPlaybackState| {
            if let Some(sender) = sender.take() {
                sender.send(state == WKMediaPlaybackState::Playing).ok();
            }
        });
        // The new name came with a later macOS. This one works on all since macOS 12.
        #[allow(deprecated)]
        unsafe {
            self.web_view.requestMediaPlaybackState(&answer)
        };
        receiver
    }

    fn ask_for_tools_of_page(&self, checked_address: &str) -> LaterToolsOfPage {
        tools_of_pages::ask_for_tools(&self.web_view, checked_address)
    }

    fn call_tool_of_page(
        &self,
        checked_address: &str,
        tool: &str,
        arguments_as_json: &str,
    ) -> LaterResultOfTool {
        tools_of_pages::call_tool(&self.web_view, checked_address, tool, arguments_as_json)
    }

    fn run_script_at_site(&self, site: &str, script: &str) -> LaterAnswerOfScript {
        full_page_access::run_script_at_site(&self.web_view, site, script)
    }

    fn take_picture_at_site(&self, site: &str) -> LaterPictureOfPage {
        full_page_access::take_picture_at_site(&self.web_view, site)
    }

    fn keep_console_lines_at_sites(&self, sites: &[String]) {
        self.keeper_of_console_lines
            .keep_at_sites(&self.web_view, sites);
    }
}

fn address(url: &NSURL) -> Option<String> {
    url.absoluteString().map(|url| url.to_string())
}

/// The address of the page that you see. `None` while another is on its way, because
/// WebKit already says that one's address.
fn settled_address(web_view: &WKWebView) -> Option<String> {
    // SAFETY: We are on the main thread.
    let (now, settled) = unsafe {
        let item = web_view.backForwardList().currentItem()?;
        (web_view.URL()?, item.URL())
    };
    address(&now).filter(|now| address(&settled).as_ref() == Some(now))
}

/// Nobody can guess it.
fn make_secret() -> String {
    let (_, random) = Uuid::now_v7().as_u64_pair();
    format!("{random:016x}")
}

/// Not a failure: something else was loaded instead, or a link opened elsewhere.
fn was_on_purpose(error: &NSError) -> bool {
    failure_page::was_on_purpose(&error.domain().to_string(), error.code())
}

/// The address that failed to load.
fn find_failed_address(error: &NSError) -> Option<Retained<NSURL>> {
    // SAFETY: This is a constant.
    let key = unsafe { NSURLErrorFailingURLErrorKey };
    let url = error.userInfo().objectForKey(key)?;
    url.downcast::<NSURL>().ok()
}

/// On macOS WebKit has picture in picture off, and pages can't turn it on. Safari's way,
/// not in Apple's headers, so it is checked first.
fn let_videos_float_in_picture_in_picture(preferences: &WKPreferences) {
    let private = sel!(_setAllowsPictureInPictureMediaPlayback:);
    // SAFETY: We are on the main thread, and the method takes a BOOL.
    unsafe {
        if preferences.respondsToSelector(private) {
            let _: () = msg_send![preferences, _setAllowsPictureInPictureMediaPlayback: true];
        }
    }
}

/// Shows this page in the place of the one at `url`, and under its address, so that the
/// address field, Reload and Back work as for the page itself.
fn show_in_place_of(web_view: &WKWebView, html: &str, url: &NSURL) {
    let html = NSString::from_str(html);
    // Safari's way. Not in Apple's headers, so it is checked first.
    let private = sel!(_loadAlternateHTMLString:baseURL:forUnreachableURL:);
    // SAFETY: We are on the main thread, and the method takes these types.
    unsafe {
        match web_view.respondsToSelector(private) {
            true => {
                let _: () = msg_send![web_view, _loadAlternateHTMLString: &*html, baseURL: url, forUnreachableURL: url];
            }
            false => {
                web_view.loadHTMLString_baseURL(&html, Some(url));
            }
        }
    }
}

fn understand_modifiers(flags: NSEventModifierFlags) -> Modifiers {
    Modifiers {
        control: flags.contains(NSEventModifierFlags::Control),
        alt: flags.contains(NSEventModifierFlags::Option),
        shift: flags.contains(NSEventModifierFlags::Shift),
        platform: flags.contains(NSEventModifierFlags::Command),
        function: false,
    }
}

/// Apple doesn't say what the numbers mean. These were measured, with real clicks.
fn understand_mouse_button(number: isize) -> Option<MouseButton> {
    match number {
        1 => Some(MouseButton::Left),
        2 => Some(MouseButton::Right),
        4 => Some(MouseButton::Middle),
        _ => None,
    }
}

struct ObserverState {
    tab: TabId,
    /// Also for the pages that this page opens.
    for_every_page: ForEveryPage,
    icon_links: IconLinksOfPage,
    text_in_page: TextInPage,
    /// When the page began to load.
    loading_since: Cell<Option<Instant>>,
    /// The address of the failure page that loads now, if one does. It isn't a page that
    /// loaded.
    failure_page_at: RefCell<Option<String>>,
    /// The warning about a certificate that is there now, if one is.
    warning: RefCell<Option<Warning>>,
    certificate_reader: CertificateReader,
    /// What the website answered to the page that loads, such as 404.
    http_status: Cell<Option<isize>>,
    /// When the process of the page last ended unexpectedly.
    process_ended_at: Cell<Option<Instant>>,
}

/// What the page that warns of a certificate may ask for.
struct Warning {
    /// Only the page knows it, so that no website can press its buttons.
    secret: String,
    certificate: ShownCertificate,
}

type DecisionHandler = dyn Fn(WKNavigationActionPolicy);

/// WebKit waits with a link until this is answered. It must be answered exactly once,
/// or WebKit stops the whole browser.
struct WaitingLink {
    answer: Option<RcBlock<DecisionHandler>>,
}

impl WaitingLink {
    fn answer(&mut self, policy: WKNavigationActionPolicy) {
        if let Some(answer) = self.answer.take() {
            answer.call((policy,));
        }
    }
}

impl HeldLink for WaitingLink {
    fn follow(mut self: Box<Self>) {
        self.answer(WKNavigationActionPolicy::Allow);
    }
}

impl Drop for WaitingLink {
    fn drop(&mut self) {
        self.answer(WKNavigationActionPolicy::Cancel);
    }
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
            page: Option<&AnyObject>,
            _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            self.send(PageEvent::Changed(self.ivars().tab));
            let Some(web_view) = page.and_then(|page| page.downcast_ref::<WKWebView>()) else {
                return;
            };
            self.icon_links().look_at(web_view);
            // A website can change its address without loading anything.
            if let Some(url) = settled_address(web_view) {
                self.send(PageEvent::Reached { tab: self.ivars().tab, url });
            }
        }
    }

    impl PageObserver {
        /// You clicked the key in a login field. Not in Apple's headers.
        #[unsafe(method(_webView:didClickAutoFillButtonWithUserInfo:))]
        fn webview_did_click_auto_fill_button(
            &self,
            web_view: &WKWebView,
            _user_info: Option<&AnyObject>,
        ) {
            self.open_native_password_manager(web_view);
        }

        /// The button of a floating video that puts it back, not its ×. Not in Apple's headers.
        #[unsafe(method(_webViewFullscreenMayReturnToInline:))]
        fn webview_fullscreen_may_return_to_inline(&self, _web_view: &WKWebView) {
            self.send(PageEvent::VideoReturnsFromPictureInPicture(self.ivars().tab));
        }
    }

    unsafe impl NSObjectProtocol for PageObserver {}

    // SAFETY, for every call here: WebKit calls these on the main thread.
    #[allow(non_snake_case)]
    unsafe impl WKNavigationDelegate for PageObserver {
        /// WebKit asks this before it loads anything, also in frames.
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn webView_decidePolicyForNavigationAction_decisionHandler(
            &self,
            web_view: &WKWebView,
            action: &WKNavigationAction,
            decision_handler: &DynBlock<DecisionHandler>,
        ) {
            let mut link = WaitingLink { answer: Some(decision_handler.copy()) };
            let request = unsafe { action.request() };
            let url = request.URL().and_then(|url| address(&url));
            if let Some(asked) = url.as_deref().and_then(read_pressed_button) {
                // It leads nowhere, whoever asks.
                drop(link);
                return self.hear_warning_page(web_view, &asked);
            }
            let wants_new_tab = unsafe { action.targetFrame() }.is_none();
            let can_load = wants_new_tab
                || NSURLConnection::canHandleRequest(&request)
                // A file that the website made itself. WebKit has it, so it isn't asked.
                || request.URL().and_then(|url| url.scheme()).is_some_and(|scheme| *scheme == *ns_string!("blob"));
            if !can_load {
                // What WebKit does by itself if nobody decides, such as for `mailto:`. No other
                // app has mods, so macOS shouldn't look for one.
                let is_for_other_app = |url: &Retained<NSURL>| {
                    let leads_to_mod = address(url).is_some_and(|url| {
                        matches!(ShownInTab::at_address(&url), ShownInTab::Mod(_))
                    });
                    !url.isFileURL() && !leads_to_mod
                };
                if let Some(url) = request.URL().filter(is_for_other_app) {
                    NSWorkspace::sharedWorkspace().openURL(&url);
                }
                // A frame may ask for this too, while the page itself goes on.
                let frame = unsafe { action.targetFrame() };
                if frame.is_some_and(|frame| unsafe { frame.isMainFrame() }) {
                    self.icon_links().tell_that_it_stopped();
                }
                return;
            }
            if unsafe { action.shouldPerformDownload() } {
                return link.answer(WKNavigationActionPolicy::Download);
            }
            let is_link = unsafe {
                action.navigationType() == WKNavigationType::LinkActivated
            };
            match request.URL().and_then(|url| address(&url)).filter(|_| is_link) {
                Some(url) => self.send(PageEvent::LinkPressed {
                    tab: self.ivars().tab,
                    press: LinkPress {
                        url,
                        modifiers: understand_modifiers(unsafe { action.modifierFlags() }),
                        mouse_button: understand_mouse_button(unsafe { action.buttonNumber() }),
                        wants_new_tab,
                    },
                    link: Box::new(link),
                }),
                None => link.answer(WKNavigationActionPolicy::Allow),
            }
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn webView_decidePolicyForNavigationResponse_decisionHandler(
            &self,
            _web_view: &WKWebView,
            response: &WKNavigationResponse,
            decision_handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            // SAFETY: We are on the main thread.
            unsafe {
                if response.isForMainFrame() {
                    let answer = response.response();
                    let status = answer.downcast_ref::<NSHTTPURLResponse>();
                    self.ivars().http_status.set(status.map(|it| it.statusCode()));
                }
            }
            decision_handler.call((decide_about_response(response),));
        }

        /// For the first connection to a server, also of images and frames.
        #[unsafe(method(webView:didReceiveAuthenticationChallenge:completionHandler:))]
        fn webView_didReceiveAuthenticationChallenge_completionHandler(
            &self,
            _web_view: &WKWebView,
            challenge: &NSURLAuthenticationChallenge,
            completion_handler: &DynBlock<
                dyn Fn(NSURLSessionAuthChallengeDisposition, *mut NSURLCredential),
            >,
        ) {
            let accepted = &self.ivars().for_every_page.accepted_certificates;
            accepted.answer(challenge, &|how, credential| {
                completion_handler.call((how, credential));
            });
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn webView_navigationAction_didBecomeDownload(
            &self,
            web_view: &WKWebView,
            _action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            self.save(download, web_view);
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn webView_navigationResponse_didBecomeDownload(
            &self,
            web_view: &WKWebView,
            _response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            self.save(download, web_view);
        }

        #[unsafe(method(webView:didStartProvisionalNavigation:))]
        fn webView_didStartProvisionalNavigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
        ) {
            self.ivars().loading_since.set(Some(Instant::now()));
            self.ivars().http_status.set(None);
            if let Some(url) = unsafe { web_view.URL() }.and_then(|url| address(&url)) {
                self.icon_links().tell_that_it_loads(url);
            }
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn webView_didCommitNavigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
        ) {
            self.text_in_page().forget_frames();
            let url = unsafe { web_view.URL() }.and_then(|url| address(&url));
            if *self.ivars().failure_page_at.borrow() != url {
                self.ivars().warning.take();
            }
            if let Some(url) = url {
                self.send(PageEvent::Reached { tab: self.ivars().tab, url });
            }
        }

        #[unsafe(method(webView:didFinishNavigation:))]
        fn webView_didFinishNavigation(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
        ) {
            let began = self.ivars().loading_since.take();
            let url = unsafe { web_view.URL() }.and_then(|url| address(&url));
            let failure_page_at = self.ivars().failure_page_at.take();
            if url.is_some() && url == failure_page_at {
                return;
            }
            let Some(url) = url else {
                return;
            };
            let took = began.map(|began| began.elapsed()).unwrap_or_default();
            let status = self.ivars().http_status.get();
            match status.filter(|status| *status >= 400) {
                Some(status) => self.explain_if_empty(web_view, url, status, took),
                None => self.send(PageEvent::Loaded { tab: self.ivars().tab, url, took }),
            }
        }

        /// The connection or the address doesn't work.
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn webView_didFailProvisionalNavigation_withError(
            &self,
            web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.tell_failure(error);
            if was_on_purpose(error) {
                return;
            }
            let Some(url) = find_failed_address(error) else {
                return;
            };
            if let Some(certificate) = ShownCertificate::that_was_refused(error, &url) {
                self.show_warning(web_view, certificate, error, &url);
            } else {
                let failure = Failure {
                    url: &address(&url).unwrap_or_default(),
                    domain: &error.domain().to_string(),
                    code: error.code(),
                    description: &error.localizedDescription().to_string(),
                };
                self.show_failure_page(web_view, &failure, &url);
            }
        }

        /// WebKit runs each page in a process of its own, and this one ended, such as when it
        /// crashed. Without this, WebKit would load it again by itself.
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn webViewWebContentProcessDidTerminate(&self, web_view: &WKWebView) {
            let Some(url) = (unsafe { web_view.URL() }) else {
                return;
            };
            let host = url.host().map(|host| host.to_string()).unwrap_or_default();
            let now = Instant::now();
            let ended_before = self.ivars().process_ended_at.replace(Some(now));
            let ends_again = ended_before.is_some_and(|before| now - before < A_PAGE_MAY_CRASH_AGAIN_AFTER);
            eprintln!("the process of a page of {host} ended unexpectedly");
            if !ends_again {
                unsafe { web_view.reload() };
                return;
            }
            let failure = Failure {
                url: &address(&url).unwrap_or_default(),
                domain: failure_page::PROCESS_ENDED,
                code: 0,
                description: "Its process ended twice within a minute, so the browser didn't \
                              load it again by itself.",
            };
            self.show_failure_page(web_view, &failure, &url);
        }

        /// It stopped halfway.
        #[unsafe(method(webView:didFailNavigation:withError:))]
        fn webView_didFailNavigation_withError(
            &self,
            _web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            self.tell_failure(error);
        }
    }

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
                self.ivars().for_every_page.clone(),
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

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn webView_runJavaScriptAlertPanelWithMessage_initiatedByFrame_completionHandler(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn()>,
        ) {
            self.ask(describe_message(frame, message, completion_handler));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn webView_runJavaScriptConfirmPanelWithMessage_initiatedByFrame_completionHandler(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(Bool)>,
        ) {
            self.ask(describe_yes_or_no(frame, message, completion_handler));
        }

        /// `prompt()` of a website.
        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn webView_runJavaScriptTextInputPanelWithPrompt_defaultText_initiatedByFrame_completionHandler(
            &self,
            _web_view: &WKWebView,
            message: &NSString,
            default_text: Option<&NSString>,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            self.ask(describe_request_for_text(frame, message, default_text, completion_handler));
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn webView_runOpenPanelWithParameters_initiatedByFrame_completionHandler(
            &self,
            _web_view: &WKWebView,
            wanted: &WKOpenPanelParameters,
            frame: &WKFrameInfo,
            completion_handler: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            self.ask(describe_choice_of_files(frame, wanted, completion_handler));
        }

        #[unsafe(method(webView:requestMediaCapturePermissionForOrigin:initiatedByFrame:type:decisionHandler:))]
        fn webView_requestMediaCapturePermissionForOrigin_initiatedByFrame_type_decisionHandler(
            &self,
            _web_view: &WKWebView,
            origin: &WKSecurityOrigin,
            _frame: &WKFrameInfo,
            wanted: WKMediaCaptureType,
            decision_handler: &DynBlock<dyn Fn(WKPermissionDecision)>,
        ) {
            self.ask(describe_wish_for_devices(origin, wanted, decision_handler));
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
        for_every_page: ForEveryPage,
        main_thread: MainThreadMarker,
    ) -> Retained<Self> {
        let observer = Self::alloc(main_thread).set_ivars(ObserverState {
            tab,
            icon_links: IconLinksOfPage::new(tab, for_every_page.icon_events.clone()),
            text_in_page: TextInPage::default(),
            for_every_page,
            loading_since: Cell::default(),
            failure_page_at: RefCell::default(),
            warning: RefCell::default(),
            certificate_reader: CertificateReader::default(),
            http_status: Cell::default(),
            process_ended_at: Cell::default(),
        });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(observer), init] }
    }

    fn icon_links(&self) -> &IconLinksOfPage {
        &self.ivars().icon_links
    }

    fn text_in_page(&self) -> &TextInPage {
        &self.ivars().text_in_page
    }

    fn open_native_password_manager(&self, web_view: &WKWebView) {
        if let Some(password_manager) = &self.ivars().for_every_page.native_password_manager {
            password_manager.open_on(web_view);
        }
    }

    fn tell_failure(&self, error: &NSError) {
        if was_on_purpose(error) {
            return;
        }
        self.ivars().loading_since.take();
        let url = find_failed_address(error);
        self.send(PageEvent::LoadFailed {
            tab: self.ivars().tab,
            url: url.and_then(|url| address(&url)).unwrap_or_default(),
            problem: error.localizedDescription().to_string(),
        });
    }

    fn show_failure_page(&self, web_view: &WKWebView, failure: &Failure, url: &NSURL) {
        let page = write_failure_page(failure, &make_secret());
        self.ivars().warning.take();
        self.ivars()
            .failure_page_at
            .replace(Some(failure.url.into()));
        show_in_place_of(web_view, &page, url);
    }

    fn show_warning(
        &self,
        web_view: &WKWebView,
        certificate: ShownCertificate,
        error: &NSError,
        url: &NSURL,
    ) {
        let secret = make_secret();
        let website = UnsafeWebsite {
            host: &url.host().map(|host| host.to_string()).unwrap_or_default(),
            certificate: &certificate.certificate,
            can_be_accepted: certificate.can_be_accepted(),
            domain: &error.domain().to_string(),
            code: error.code(),
        };
        let page = write_warning(&website, SystemTime::now(), &make_secret(), &secret);
        self.ivars().warning.replace(Some(Warning {
            secret,
            certificate,
        }));
        self.ivars().failure_page_at.replace(address(url));
        show_in_place_of(web_view, &page, url);
    }

    /// Does nothing unless the warning that is there now asks.
    fn hear_warning_page(&self, web_view: &WKWebView, asked: &PressedButton) {
        let warning = self.ivars().warning.borrow();
        let is_from_warning = |warning: &&Warning| warning.secret == asked.secret;
        let certificate = warning.as_ref().filter(is_from_warning);
        let Some(certificate) = certificate.map(|warning| warning.certificate.clone()) else {
            return;
        };
        // WebKit may call us during what follows.
        drop(warning);
        // SAFETY: We are on the main thread.
        unsafe {
            match asked.button {
                WarningButton::VisitWebsite if certificate.can_be_accepted() => {
                    let accepted = &self.ivars().for_every_page.accepted_certificates;
                    accepted.accept(certificate);
                    web_view.reload();
                }
                WarningButton::VisitWebsite => {}
                WarningButton::ClosePage => self.send(PageEvent::Closed(self.ivars().tab)),
            }
        }
    }

    /// Of the website whose address the tab has now. `None` while another is on its way, because
    /// WebKit still has the certificate of the page before.
    fn find_certificate(&self, web_view: &WKWebView) -> Option<Certificate> {
        // SAFETY: We are on the main thread.
        let (server, trust, settled) = unsafe {
            (
                Server::at(&*web_view.URL()?)?,
                web_view.serverTrust(),
                web_view.backForwardList().currentItem(),
            )
        };
        if let Some(warning) = &*self.ivars().warning.borrow() {
            let shown = &warning.certificate;
            return (shown.server == server).then(|| shown.certificate.clone());
        }
        let settled = Server::at(&*unsafe { settled?.URL() })?;
        let accepted = &self.ivars().for_every_page.accepted_certificates;
        let reader = &self.ivars().certificate_reader;
        reader.read(trust.filter(|_| settled == server)?, server, accepted)
    }

    /// A website can answer that something is wrong, and nothing else. That would be a blank page.
    fn explain_if_empty(&self, web_view: &WKWebView, url: String, status: isize, took: Duration) {
        let observer = objc2::Message::retain(self);
        let page = Weak::new(web_view);
        ask_whether_page_is_empty(web_view, move |is_empty| {
            let tab = observer.ivars().tab;
            let page = page.load().filter(|_| is_empty);
            // Another page may be there by now.
            let failed = page.and_then(|page| {
                let now = unsafe { page.URL() }?;
                let is_there = address(&now).as_ref() == Some(&url) && !unsafe { page.isLoading() };
                is_there.then_some((page, now))
            });
            let Some((page, address)) = failed else {
                return observer.send(PageEvent::Loaded {
                    tab,
                    url: url.clone(),
                    took,
                });
            };
            let failure = Failure {
                url: &url,
                domain: HTTP_ERROR,
                code: status,
                description: failure_page::describe_http_error(status),
            };
            observer.send(PageEvent::LoadFailed {
                tab,
                url: url.clone(),
                problem: format!("{HTTP_ERROR} {status}. {}", failure.description),
            });
            observer.show_failure_page(&page, &failure, &address);
        });
    }

    fn send(&self, event: PageEvent) {
        // This fails only while the window is closing.
        self.ivars()
            .for_every_page
            .events
            .unbounded_send(event)
            .ok();
    }

    /// If nobody hears it, the question is dropped, and that answers it.
    fn ask(&self, question: PageQuestion) {
        let questions = &self.ivars().for_every_page.questions;
        questions.unbounded_send(question).ok();
    }

    fn save(&self, download: &WKDownload, page: &WKWebView) {
        let downloads = &self.ivars().for_every_page.downloads;
        downloads.take_care_of(download, self.ivars().tab);
        // SAFETY: We are on the main thread.
        let has_shown_something = unsafe { page.backForwardList().currentItem() }.is_some();
        if !has_shown_something {
            // The tab was only opened for this, and would stay empty.
            self.send(PageEvent::Closed(self.ivars().tab));
        }
    }
}
