//! Runs site mods with `WKWebExtension`, which needs macOS 15.4. It grants exactly what it
//! is told, and refuses whatever a mod asks for later.

use crate::site_mods::{SiteModEngine, SiteModEvent, SiteModNews, SiteModToRun};
use block2::{DynBlock, RcBlock};
use futures::channel::mpsc::UnboundedSender;
use objc2::{
    ClassType as _, DefinedClass, MainThreadMarker, MainThreadOnly, available, define_class,
    msg_send,
    rc::{Retained, Weak as WeakObject},
    runtime::{AnyClass, ProtocolObject},
    sel,
};
use objc2_app_kit::NSImage;
use objc2_foundation::{
    NSArray, NSDate, NSError, NSNotification, NSNotificationCenter, NSNumber, NSObject,
    NSObjectProtocol, NSRect, NSSet, NSString, NSTimer, NSURL, NSURLRequest, NSUUID, ns_string,
};
use objc2_web_kit::{
    WKNavigation, WKNavigationDelegate, WKSnapshotConfiguration, WKWebExtension,
    WKWebExtensionContext, WKWebExtensionContextPermissionStatus, WKWebExtensionController,
    WKWebExtensionControllerConfiguration, WKWebExtensionControllerDelegate,
    WKWebExtensionMatchPattern, WKWebExtensionPermission, WKWebExtensionTab, WKWebExtensionWindow,
    WKWebView, WKWebViewConfiguration, WKWebpagePreferences, WKWebsiteDataStore,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    net::IpAddr,
    ptr::{self, NonNull},
    rc::{Rc, Weak},
    time::{Duration, Instant},
};
use uuid::Uuid;

/// These describe mistakes in a mod's own files. Other errors come from its code, which
/// may repeat what a website wrote.
const ABOUT_THE_FILES: &str = "WKWebExtensionErrorDomain";
const ABOUT_RUNNING: &str = "WKWebExtensionContextErrorDomain";
/// Of `ABOUT_RUNNING`. Higher numbers have no name in Apple's headers, and have a message
/// from the mod's code.
const HIGHEST_NUMBER_WITH_A_NAME: isize = 6;
const BACKGROUND_CODE_FAILED: isize = 6;

/// Of `WebKitErrorDomain`. Block rules stopped a page. Other failures have other numbers.
const BLOCKED_BY_RULES: isize = 104;
/// Rules take about a second to work if there are 100,000.
const SECONDS_BETWEEN_PROBES: f64 = 0.05;
/// After this, rules that still don't work never will.
const LONGEST_WAIT_FOR_BLOCK_RULES: Duration = Duration::from_secs(60);

/// Every page that should have site mods must know about this before it is made.
pub(super) struct SiteModsInWebKit {
    controller: Retained<WKWebExtensionController>,
    window: Retained<WindowForSiteMods>,
    // The controller doesn't keep it alive.
    _delegate: Retained<Refuser>,
    /// The newest version of each mod that should run. It may still be starting.
    wanted: RefCell<HashMap<String, Uuid>>,
    running: RefCell<HashMap<String, RunningSiteMod>>,
    /// The pages that wait, with what they will load. `None` once pages may load.
    waiting_pages: RefCell<Option<Vec<WaitingPage>>>,
    /// Names of sites, which mean their subdomains too.
    sites_left_alone: RefCell<Vec<String>>,
    events: UnboundedSender<SiteModEvent>,
    main_thread: MainThreadMarker,
    this: Weak<Self>,
}

type WaitingPage = (WeakObject<WKWebView>, Retained<NSURLRequest>);

struct RunningSiteMod {
    version: Uuid,
    context: Retained<WKWebExtensionContext>,
    /// How many of WebKit's errors were passed on.
    errors_told: Cell<usize>,
    /// Or it has failed.
    has_started_background_code: Cell<bool>,
    /// There while its block rules don't work yet.
    probe: RefCell<Option<Retained<ProbeOfBlockRules>>>,
    was_told_ready: Cell<bool>,
    /// Stops listening to errors when this is dropped.
    _listening: Listening,
}

/// A page is a tab for site mods. Without that, their scripts in it can't talk to their
/// background code.
pub(super) struct TabOfPage {
    tab: Retained<TabForSiteMods>,
    site_mods: Rc<SiteModsInWebKit>,
}

impl SiteModsInWebKit {
    /// `None` if macOS is too old. Each setup has its own folder for what mods save.
    pub fn new(
        events: UnboundedSender<SiteModEvent>,
        id_of_setup: Uuid,
        main_thread: MainThreadMarker,
    ) -> Option<Rc<Self>> {
        if !available!(macos = 15.4) {
            return None;
        }
        let window = WindowForSiteMods::new(main_thread);
        let delegate = Refuser::new(window.clone(), main_thread);
        // `NSUUID::from_bytes` panics in debug builds, because macOS describes it differently.
        let id = NSUUID::from_string(&NSString::from_str(&id_of_setup.to_string()))
            .expect("a UUID is always written correctly");
        // SAFETY: We are on the main thread.
        let controller = unsafe {
            let configuration = WKWebExtensionControllerConfiguration::configurationWithIdentifier(
                &id,
                main_thread,
            );
            let controller = WKWebExtensionController::initWithConfiguration(
                WKWebExtensionController::alloc(main_thread),
                &configuration,
            );
            controller.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            controller.didOpenWindow(ProtocolObject::from_ref(&*window));
            controller
        };
        Some(Rc::new_cyclic(|this| Self {
            controller,
            window,
            _delegate: delegate,
            wanted: RefCell::default(),
            running: RefCell::default(),
            waiting_pages: RefCell::new(Some(Vec::new())),
            sites_left_alone: RefCell::default(),
            events,
            main_thread,
            this: this.clone(),
        }))
    }

    /// Call this before a page is made. Pages that a page opens have it already.
    pub fn let_into_pages_of(&self, configuration: &WKWebViewConfiguration) {
        // SAFETY: We are on the main thread.
        unsafe { configuration.setWebExtensionController(Some(&self.controller)) };
    }

    /// Keep what this returns for as long as the page is open.
    pub fn add_page(self: &Rc<Self>, web_view: &WKWebView) -> TabOfPage {
        let tab = TabForSiteMods::new(web_view, &self.window, self.main_thread);
        self.window.ivars().tabs.borrow_mut().push(tab.clone());
        // SAFETY: We are on the main thread.
        unsafe { self.controller.didOpenTab(ProtocolObject::from_ref(&*tab)) };
        TabOfPage {
            tab,
            site_mods: self.clone(),
        }
    }

    /// Call this for each page that is about to load, and let it load with the result.
    pub fn choose_preferences(&self, url: &NSURL, preferences: &WKWebpagePreferences) {
        let host = url.host().map(|host| host.to_string().to_lowercase());
        let Some(host) = host else { return };
        let host = host.trim_end_matches('.');
        let sites = self.sites_left_alone.borrow();
        let is_left_alone = sites.iter().any(|site| {
            let rest = host.strip_suffix(&**site);
            rest.is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
        });
        if is_left_alone && has_switch_for_block_rules() {
            // SAFETY: It was just checked that this exists. It takes a BOOL.
            unsafe { msg_send![preferences, _setContentBlockersEnabled: false] }
        }
    }

    fn set_status_of_sites(
        &self,
        context: &WKWebExtensionContext,
        sites: &[String],
        status: WKWebExtensionContextPermissionStatus,
    ) -> Result<(), String> {
        for site in sites {
            let is_address = site.parse::<IpAddr>().is_ok() || site.starts_with('[');
            let subdomains = if is_address { "" } else { "*." };
            let pattern = self.make_pattern(&format!("*://{subdomains}{site}/*"))?;
            // SAFETY: We are on the main thread.
            unsafe { context.setPermissionStatus_forMatchPattern(status, &pattern) };
        }
        Ok(())
    }

    fn tell(&self, version: Uuid, what: SiteModNews) {
        // This fails only while the window is closing.
        let event = SiteModEvent { version, what };
        self.events.unbounded_send(event).ok();
    }

    fn is_wanted(&self, mod_id: &str, version: Uuid) -> bool {
        self.wanted.borrow().get(mod_id) == Some(&version)
    }

    /// WebKit has read the files. Nothing of the mod has run yet.
    fn start(&self, site_mod: &SiteModToRun, read: Result<Retained<WKWebExtension>, String>) {
        let SiteModToRun {
            mod_id, version, ..
        } = site_mod;
        if !self.is_wanted(mod_id, *version) {
            return; // It was saved again meanwhile, or removed.
        }
        let context = read.and_then(|extension| self.prepare(site_mod, &extension));
        let replaced = context.and_then(|context| self.replace(mod_id, &context).map(|()| context));
        let context = match replaced {
            Ok(context) => context,
            Err(problem) => return self.tell(*version, SiteModNews::Refused { problem }),
        };
        let running = RunningSiteMod {
            version: *version,
            context: context.clone(),
            errors_told: Cell::new(0),
            has_started_background_code: Cell::new(false),
            probe: RefCell::new(self.probe_block_rules(site_mod)),
            was_told_ready: Cell::new(false),
            _listening: self.listen_to_errors(mod_id, &context),
        };
        self.running.borrow_mut().insert(mod_id.clone(), running);
        self.tell(*version, SiteModNews::Runs);
        self.tell_new_errors(mod_id);
        self.wait_for_background_code(mod_id, *version, &context);
    }

    /// Allows what we were told to, and nothing else.
    fn prepare(
        &self,
        site_mod: &SiteModToRun,
        extension: &WKWebExtension,
    ) -> Result<Retained<WKWebExtensionContext>, String> {
        let allowed = WKWebExtensionContextPermissionStatus::GrantedExplicitly;
        // SAFETY: We are on the main thread.
        unsafe {
            let context = WKWebExtensionContext::contextForExtension(extension);
            context.setUniqueIdentifier(&NSString::from_str(&site_mod.data_id.to_string()));
            for permission in &site_mod.permissions {
                let permission: &WKWebExtensionPermission = &NSString::from_str(permission);
                context.setPermissionStatus_forPermission(allowed, permission);
            }
            for site in &site_mod.sites {
                let pattern = self.make_pattern(site)?;
                context.setPermissionStatus_forMatchPattern(allowed, &pattern);
            }
            // This wins over what was just allowed.
            let denied = WKWebExtensionContextPermissionStatus::DeniedExplicitly;
            self.set_status_of_sites(&context, &self.sites_left_alone.borrow(), denied)?;
            Ok(context)
        }
    }

    fn make_pattern(&self, site: &str) -> Result<Retained<WKWebExtensionMatchPattern>, String> {
        // SAFETY: We are on the main thread.
        let pattern = unsafe {
            WKWebExtensionMatchPattern::initWithString_error(
                WKWebExtensionMatchPattern::alloc(self.main_thread),
                &NSString::from_str(site),
            )
        };
        pattern.map_err(|error| format!("{site:?}: {}", read_error(&error).text))
    }

    /// Two versions can't run at once, because they have the same data. If the new one
    /// doesn't start, the old one comes back.
    fn replace(&self, mod_id: &str, new: &WKWebExtensionContext) -> Result<(), String> {
        let old = self.running.borrow_mut().remove(mod_id);
        if let Some(old) = &old {
            self.unload(&old.context);
        }
        let loaded = self.load(new);
        if loaded.is_err()
            && let Some(old) = old
            && self.load(&old.context).is_ok()
        {
            self.running.borrow_mut().insert(mod_id.into(), old);
        }
        loaded
    }

    fn load(&self, context: &WKWebExtensionContext) -> Result<(), String> {
        // SAFETY: We are on the main thread.
        let loaded = unsafe { self.controller.loadExtensionContext_error(context) };
        loaded.map_err(|error| read_error(&error).text)?;
        // WebKit asks for our window, but not for the pages that are already open in it.
        // Scripts in those couldn't talk to the background code.
        for tab in self.window.ivars().tabs.borrow().iter() {
            // SAFETY: As above.
            unsafe { context.didOpenTab(ProtocolObject::from_ref(&**tab)) };
        }
        Ok(())
    }

    fn unload(&self, context: &WKWebExtensionContext) {
        // SAFETY: We are on the main thread.
        let unloaded = unsafe { self.controller.unloadExtensionContext_error(context) };
        // It fails only if it wasn't loaded.
        unloaded.ok();
    }

    fn listen_to_errors(&self, mod_id: &str, context: &WKWebExtensionContext) -> Listening {
        let (this, mod_id) = (self.this.clone(), mod_id.to_string());
        let hear = RcBlock::new(move |_: NonNull<NSNotification>| {
            if let Some(this) = this.upgrade() {
                this.tell_new_errors(&mod_id);
            }
        });
        // The value of `WKWebExtensionContextErrorsDidUpdateNotification`, which isn't the
        // same as its name. Using it would stop the app from opening on older macOS.
        let name = ns_string!("WKWebExtensionContextErrorsDidUpdate");
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: WebKit posts this on the main thread, and the object is of the right type.
        let token = unsafe {
            center.addObserverForName_object_queue_usingBlock(
                Some(name),
                Some(context),
                None,
                &hear,
            )
        };
        Listening(token)
    }

    fn tell_new_errors(&self, mod_id: &str) {
        let running = self.running.borrow();
        let Some(site_mod) = running.get(mod_id) else {
            return;
        };
        // SAFETY: We are on the main thread.
        let errors = unsafe { site_mod.context.errors() };
        let told = site_mod.errors_told.replace(errors.count());
        for error in errors.iter().skip(told) {
            let ErrorFromWebKit { domain, code, text } = read_error(&error);
            let is_from_code = match &*domain {
                ABOUT_THE_FILES => false,
                ABOUT_RUNNING => code > HIGHEST_NUMBER_WITH_A_NAME,
                _ => true,
            };
            let what = match is_from_code {
                true => SiteModNews::Failed { message: text },
                false => SiteModNews::HasMistake { problem: text },
            };
            self.tell(site_mod.version, what);
            if domain == ABOUT_RUNNING && code == BACKGROUND_CODE_FAILED {
                // WebKit never says so itself.
                site_mod.has_started_background_code.set(true);
                self.tell_if_ready(site_mod);
            }
        }
    }

    /// It starts by itself, but may register scripts for pages. So it counts as ready when
    /// it has run.
    fn wait_for_background_code(
        &self,
        mod_id: &str,
        version: Uuid,
        context: &WKWebExtensionContext,
    ) {
        let (this, mod_id) = (self.this.clone(), mod_id.to_string());
        let is_ready = move || {
            let Some(this) = this.upgrade() else { return };
            let running = this.running.borrow();
            if let Some(site_mod) = running.get(&mod_id).filter(|it| it.version == version) {
                site_mod.has_started_background_code.set(true);
                this.tell_if_ready(site_mod);
            }
        };
        // SAFETY: We are on the main thread.
        unsafe {
            if !context.webExtension().hasBackgroundContent() {
                return is_ready();
            }
            let started = RcBlock::new(move |_: *mut NSError| is_ready());
            context.loadBackgroundContentWithCompletionHandler(&started);
        }
    }

    /// WebKit doesn't say when block rules work, so this tries one until it does.
    fn probe_block_rules(&self, site_mod: &SiteModToRun) -> Option<Retained<ProbeOfBlockRules>> {
        let address = site_mod.address_blocked_when_ready.as_ref()?;
        let address = NSURL::URLWithString(&NSString::from_str(address))?;
        let (this, mod_id, version) =
            (self.this.clone(), site_mod.mod_id.clone(), site_mod.version);
        let when_known = move |do_rules_work: bool| {
            let Some(this) = this.upgrade() else { return };
            let running = this.running.borrow();
            if let Some(site_mod) = running.get(&mod_id).filter(|it| it.version == version) {
                // Its page has a process of its own, which isn't needed any more.
                let probe = site_mod.probe.take();
                if !do_rules_work {
                    let problem = "its block rules don't work. WebKit doesn't say why".into();
                    this.tell(version, SiteModNews::HasMistake { problem });
                }
                this.tell_if_ready(site_mod);
                drop(probe);
            }
        };
        let probe = ProbeOfBlockRules::new(
            &NSURLRequest::requestWithURL(&address),
            &self.controller,
            Box::new(when_known),
            self.main_thread,
        );
        probe.try_once();
        Some(probe)
    }

    fn tell_if_ready(&self, site_mod: &RunningSiteMod) {
        let is_ready =
            site_mod.has_started_background_code.get() && site_mod.probe.borrow().is_none();
        if is_ready && !site_mod.was_told_ready.replace(true) {
            self.tell(site_mod.version, SiteModNews::IsReady);
        }
    }
}

impl TabOfPage {
    /// Whether the page must wait with this. Then it loads by itself when it may, unless
    /// it is told to load something else first.
    pub fn must_wait_with(&self, request: &Retained<NSURLRequest>) -> bool {
        let mut waiting = self.site_mods.waiting_pages.borrow_mut();
        let (Some(waiting), Some(web_view)) = (&mut *waiting, self.tab.ivars().web_view.load())
        else {
            return false;
        };
        waiting.retain(|(other, _)| {
            other
                .load()
                .is_some_and(|other| !ptr::eq(&*other, &*web_view))
        });
        waiting.push((WeakObject::from_retained(&web_view), request.clone()));
        true
    }

    /// What the page will load once it may.
    pub fn waits_with(&self) -> Option<Retained<NSURL>> {
        let waiting = self.site_mods.waiting_pages.borrow();
        let web_view = self.tab.ivars().web_view.load()?;
        let mut waiting = waiting.as_ref()?.iter();
        let is_it = |other: &WeakObject<WKWebView>| {
            other
                .load()
                .is_some_and(|other| ptr::eq(&*other, &*web_view))
        };
        waiting.find(|(other, _)| is_it(other))?.1.URL()
    }
}

/// Stops all block rules for one page load. It isn't in Apple's headers, so a later macOS
/// may not have it.
fn has_switch_for_block_rules() -> bool {
    let preferences: &AnyClass = WKWebpagePreferences::class();
    preferences
        .instance_method(sel!(_setContentBlockersEnabled:))
        .is_some()
}

struct ErrorFromWebKit {
    domain: String,
    code: isize,
    text: String,
}

/// WebKit's errors only stand in for a real `NSError`, and pass on what they are asked.
/// Debug builds panic when such an object is asked directly, so an array asks it for us.
fn read_error(error: &NSError) -> ErrorFromWebKit {
    let errors = NSArray::from_slice(&[error]);
    let read = |name: &NSString| {
        let values = errors.valueForKey(name);
        let values = values.downcast::<NSArray>().ok();
        values.and_then(|values| values.firstObject())
    };
    let read_text = |name| {
        let text = read(name).and_then(|value| value.downcast::<NSString>().ok());
        text.map(|text| text.to_string()).unwrap_or_default()
    };
    let code = read(ns_string!("code")).and_then(|value| value.downcast::<NSNumber>().ok());
    ErrorFromWebKit {
        domain: read_text(ns_string!("domain")),
        code: code.map_or(0, |code| code.integerValue()),
        text: read_text(ns_string!("localizedDescription")),
    }
}

/// For the box that decides which mods run. It does nothing on a macOS that is too old.
pub(super) struct EngineForSiteMods(pub Option<Rc<SiteModsInWebKit>>);

impl SiteModEngine for EngineForSiteMods {
    fn can_run_site_mods(&self) -> bool {
        self.0.is_some()
    }

    fn run_site_mod(&self, site_mod: SiteModToRun) {
        let Some(site_mods) = &self.0 else { return };
        let SiteModToRun {
            mod_id,
            version,
            folder,
            ..
        } = &site_mod;
        site_mods
            .wanted
            .borrow_mut()
            .insert(mod_id.clone(), *version);
        let folder = NSString::from_str(&folder.to_string_lossy());
        let folder = NSURL::fileURLWithPath_isDirectory(&folder, true);
        let this = site_mods.this.clone();
        let has_read = RcBlock::new(move |extension: *mut WKWebExtension, error: *mut NSError| {
            let Some(this) = this.upgrade() else { return };
            // SAFETY: WebKit gives one of them, or null.
            let (extension, error) = unsafe { (Retained::retain(extension), error.as_ref()) };
            let read = extension.ok_or_else(|| match error {
                Some(error) => read_error(error).text,
                None => "WebKit couldn't read it, and didn't say why".into(),
            });
            this.start(&site_mod, read);
        });
        // SAFETY: We are on the main thread.
        unsafe {
            WKWebExtension::extensionWithResourceBaseURL_completionHandler(
                &folder,
                &has_read,
                site_mods.main_thread,
            );
        }
    }

    fn stop_site_mod(&self, mod_id: &str) {
        let Some(site_mods) = &self.0 else { return };
        site_mods.wanted.borrow_mut().remove(mod_id);
        let running = site_mods.running.borrow_mut().remove(mod_id);
        if let Some(running) = running {
            site_mods.unload(&running.context);
        }
    }

    fn let_pages_load(&self) {
        let Some(site_mods) = &self.0 else { return };
        let waiting = site_mods.waiting_pages.take();
        for (web_view, request) in waiting.into_iter().flatten() {
            if let Some(web_view) = web_view.load() {
                // SAFETY: We are on the main thread.
                unsafe { web_view.loadRequest(&request) };
            }
        }
    }

    fn leave_sites_alone(&self, sites: &[String]) {
        use WKWebExtensionContextPermissionStatus as Status;
        let Some(site_mods) = &self.0 else { return };
        let before = site_mods.sites_left_alone.replace(sites.to_vec());
        for (mod_id, running) in &*site_mods.running.borrow() {
            let allowed_again: Vec<_> = before
                .iter()
                .filter(|site| !sites.contains(site))
                .cloned()
                .collect();
            for (sites, status) in [
                (&*allowed_again, Status::Unknown),
                (sites, Status::DeniedExplicitly),
            ] {
                let changed = site_mods.set_status_of_sites(&running.context, sites, status);
                if let Err(problem) = changed {
                    // Better no mod than one where it must not be.
                    site_mods.unload(&running.context);
                    let problem = format!("{mod_id} was stopped: {problem}");
                    site_mods.tell(running.version, SiteModNews::HasMistake { problem });
                }
            }
        }
    }

    fn can_leave_sites_alone_when_blocking(&self) -> bool {
        has_switch_for_block_rules()
    }
}

impl Drop for TabOfPage {
    fn drop(&mut self) {
        let tabs = &self.site_mods.window.ivars().tabs;
        tabs.borrow_mut().retain(|tab| !ptr::eq(&**tab, &*self.tab));
        let tab = ProtocolObject::from_ref(&*self.tab);
        // SAFETY: We are on the main thread.
        unsafe {
            self.site_mods
                .controller
                .didCloseTab_windowIsClosing(tab, false)
        };
    }
}

struct Listening(Retained<ProtocolObject<dyn NSObjectProtocol>>);

impl Drop for Listening {
    fn drop(&mut self) {
        let center = NSNotificationCenter::defaultCenter();
        // SAFETY: This is what the center gave us.
        unsafe { center.removeObserver((*self.0).as_ref()) };
    }
}

struct TabsInWindow {
    tabs: RefCell<Vec<Retained<TabForSiteMods>>>,
}

define_class!(
    /// All our tabs are in one window for site mods. They see how many there are, and the
    /// addresses of those that they may change.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = TabsInWindow]
    struct WindowForSiteMods;

    unsafe impl NSObjectProtocol for WindowForSiteMods {}

    #[allow(non_snake_case)]
    unsafe impl WKWebExtensionWindow for WindowForSiteMods {
        #[unsafe(method_id(tabsForWebExtensionContext:))]
        fn tabsForWebExtensionContext(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionTab>>> {
            let tabs = self.ivars().tabs.borrow();
            let tabs = tabs.iter().cloned().map(ProtocolObject::from_retained);
            NSArray::from_retained_slice(&tabs.collect::<Vec<_>>())
        }
    }
);

impl WindowForSiteMods {
    fn new(main_thread: MainThreadMarker) -> Retained<Self> {
        let window = Self::alloc(main_thread).set_ivars(TabsInWindow {
            tabs: RefCell::default(),
        });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(window), init] }
    }
}

struct PageThatIsNeverShown {
    web_view: Retained<WKWebView>,
    request: Retained<NSURLRequest>,
    began: Instant,
    /// Is told whether rules work, once.
    when_known: Box<dyn Fn(bool)>,
}

define_class!(
    /// Loads an address again and again, until a block rule stops it.
    // SAFETY: As above.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PageThatIsNeverShown]
    struct ProbeOfBlockRules;

    unsafe impl NSObjectProtocol for ProbeOfBlockRules {}

    #[allow(non_snake_case)]
    unsafe impl WKNavigationDelegate for ProbeOfBlockRules {
        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn webView_didFailProvisionalNavigation_withError(
            &self,
            _web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
            error: &NSError,
        ) {
            let ErrorFromWebKit { domain, code, .. } = read_error(error);
            self.go_on(domain == "WebKitErrorDomain" && code == BLOCKED_BY_RULES);
        }

        /// Another program answers at this address.
        #[unsafe(method(webView:didFinishNavigation:))]
        fn webView_didFinishNavigation(
            &self,
            _web_view: &WKWebView,
            _navigation: Option<&WKNavigation>,
        ) {
            self.go_on(false);
        }
    }
);

impl ProbeOfBlockRules {
    fn new(
        request: &Retained<NSURLRequest>,
        controller: &WKWebExtensionController,
        when_known: Box<dyn Fn(bool)>,
        main_thread: MainThreadMarker,
    ) -> Retained<Self> {
        // SAFETY: We are on the main thread.
        let web_view = unsafe {
            let configuration = WKWebViewConfiguration::new(main_thread);
            // Any other store would count as private, and those pages have no mods.
            configuration.setWebsiteDataStore(&WKWebsiteDataStore::defaultDataStore(main_thread));
            configuration.setWebExtensionController(Some(controller));
            WKWebView::initWithFrame_configuration(
                WKWebView::alloc(main_thread),
                NSRect::ZERO,
                &configuration,
            )
        };
        let probe = Self::alloc(main_thread).set_ivars(PageThatIsNeverShown {
            web_view,
            request: request.clone(),
            began: Instant::now(),
            when_known,
        });
        // SAFETY: This is NSObject's initializer.
        let probe: Retained<Self> = unsafe { msg_send![super(probe), init] };
        let delegate = ProtocolObject::from_ref(&*probe);
        // SAFETY: We are on the main thread. The web view doesn't keep it alive.
        unsafe { probe.ivars().web_view.setNavigationDelegate(Some(delegate)) };
        probe
    }

    fn try_once(&self) {
        let PageThatIsNeverShown {
            web_view, request, ..
        } = self.ivars();
        // SAFETY: We are on the main thread.
        unsafe { web_view.loadRequest(request) };
    }

    /// A moment later, because WebKit is still busy with the page.
    fn go_on(&self, is_blocked: bool) {
        let this = WeakObject::new(self);
        let act = RcBlock::new(move |_: NonNull<NSTimer>| {
            let Some(this) = this.load() else {
                return; // The mod has stopped.
            };
            let PageThatIsNeverShown {
                began, when_known, ..
            } = this.ivars();
            if is_blocked || began.elapsed() > LONGEST_WAIT_FOR_BLOCK_RULES {
                when_known(is_blocked);
            } else {
                this.try_once();
            }
        });
        let seconds = if is_blocked {
            0.
        } else {
            SECONDS_BETWEEN_PROBES
        };
        // SAFETY: The timer runs on this thread, where the probe lives.
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &act) };
    }
}

struct PageOfTab {
    web_view: WeakObject<WKWebView>,
    window: WeakObject<WindowForSiteMods>,
}

type Done = DynBlock<dyn Fn(*mut NSError)>;

/// Without these, WebKit would do it by itself.
fn refuse(done: &Done) {
    let error = NSError::new(1, ns_string!("change-browse"));
    done.call((Retained::as_ptr(&error).cast_mut(),));
}

define_class!(
    /// A page, as site mods know it. They can't control it.
    // SAFETY: As above.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PageOfTab]
    struct TabForSiteMods;

    unsafe impl NSObjectProtocol for TabForSiteMods {}

    #[allow(non_snake_case)]
    unsafe impl WKWebExtensionTab for TabForSiteMods {
        #[unsafe(method_id(windowForWebExtensionContext:))]
        fn windowForWebExtensionContext(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            self.ivars()
                .window
                .load()
                .map(ProtocolObject::from_retained)
        }

        #[unsafe(method_id(webViewForWebExtensionContext:))]
        fn webViewForWebExtensionContext(
            &self,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<WKWebView>> {
            self.ivars().web_view.load()
        }

        /// Otherwise a click could give a mod a site that isn't in its manifest.
        #[unsafe(method(shouldGrantPermissionsOnUserGestureForWebExtensionContext:))]
        fn shouldGrantPermissionsOnUserGestureForWebExtensionContext(
            &self,
            _context: &WKWebExtensionContext,
        ) -> bool {
            false
        }

        #[unsafe(method(shouldBypassPermissionsForWebExtensionContext:))]
        fn shouldBypassPermissionsForWebExtensionContext(
            &self,
            _context: &WKWebExtensionContext,
        ) -> bool {
            false
        }

        #[unsafe(method(loadURL:forWebExtensionContext:completionHandler:))]
        fn loadURL_forWebExtensionContext_completionHandler(
            &self,
            _url: &NSURL,
            _context: &WKWebExtensionContext,
            done: &Done,
        ) {
            refuse(done);
        }

        #[unsafe(method(reloadFromOrigin:forWebExtensionContext:completionHandler:))]
        fn reloadFromOrigin_forWebExtensionContext_completionHandler(
            &self,
            _from_origin: bool,
            _context: &WKWebExtensionContext,
            done: &Done,
        ) {
            refuse(done);
        }

        #[unsafe(method(goBackForWebExtensionContext:completionHandler:))]
        fn goBackForWebExtensionContext_completionHandler(
            &self,
            _context: &WKWebExtensionContext,
            done: &Done,
        ) {
            refuse(done);
        }

        #[unsafe(method(goForwardForWebExtensionContext:completionHandler:))]
        fn goForwardForWebExtensionContext_completionHandler(
            &self,
            _context: &WKWebExtensionContext,
            done: &Done,
        ) {
            refuse(done);
        }

        #[unsafe(method(setZoomFactor:forWebExtensionContext:completionHandler:))]
        fn setZoomFactor_forWebExtensionContext_completionHandler(
            &self,
            _zoom_factor: f64,
            _context: &WKWebExtensionContext,
            done: &Done,
        ) {
            refuse(done);
        }

        #[unsafe(method(takeSnapshotUsingConfiguration:forWebExtensionContext:completionHandler:))]
        fn takeSnapshotUsingConfiguration_forWebExtensionContext_completionHandler(
            &self,
            _configuration: &WKSnapshotConfiguration,
            _context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSImage, *mut NSError)>,
        ) {
            let error = NSError::new(1, ns_string!("change-browse"));
            done.call((ptr::null_mut(), Retained::as_ptr(&error).cast_mut()));
        }
    }
);

impl TabForSiteMods {
    fn new(
        web_view: &WKWebView,
        window: &WindowForSiteMods,
        main_thread: MainThreadMarker,
    ) -> Retained<Self> {
        let tab = Self::alloc(main_thread).set_ivars(PageOfTab {
            web_view: WeakObject::new(web_view),
            window: WeakObject::new(window),
        });
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(tab), init] }
    }
}

define_class!(
    /// Answers "no" at once to whatever a mod asks for while it runs. Without this, it
    /// would wait for two minutes.
    // SAFETY: As above.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<WindowForSiteMods>]
    struct Refuser;

    unsafe impl NSObjectProtocol for Refuser {}

    #[allow(non_snake_case)]
    unsafe impl WKWebExtensionControllerDelegate for Refuser {
        #[unsafe(method_id(webExtensionController:openWindowsForExtensionContext:))]
        fn webExtensionController_openWindowsForExtensionContext(
            &self,
            _controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionWindow>>> {
            let window = ProtocolObject::from_retained(self.ivars().clone());
            NSArray::from_retained_slice(&[window])
        }

        #[unsafe(method_id(webExtensionController:focusedWindowForExtensionContext:))]
        fn webExtensionController_focusedWindowForExtensionContext(
            &self,
            _controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            Some(ProtocolObject::from_retained(self.ivars().clone()))
        }

        #[unsafe(method(webExtensionController:promptForPermissions:inTab:forExtensionContext:completionHandler:))]
        fn webExtensionController_promptForPermissions_inTab_forExtensionContext_completionHandler(
            &self,
            _controller: &WKWebExtensionController,
            _permissions: &NSSet<WKWebExtensionPermission>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            _context: &WKWebExtensionContext,
            answer: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionPermission>>, *mut NSDate)>,
        ) {
            answer.call((NonNull::from(&*NSSet::new()), ptr::null_mut()));
        }

        #[unsafe(method(webExtensionController:promptForPermissionToAccessURLs:inTab:forExtensionContext:completionHandler:))]
        fn webExtensionController_promptForPermissionToAccessURLs_inTab_forExtensionContext_completionHandler(
            &self,
            _controller: &WKWebExtensionController,
            _urls: &NSSet<NSURL>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            _context: &WKWebExtensionContext,
            answer: &DynBlock<dyn Fn(NonNull<NSSet<NSURL>>, *mut NSDate)>,
        ) {
            answer.call((NonNull::from(&*NSSet::new()), ptr::null_mut()));
        }

        #[unsafe(method(webExtensionController:promptForPermissionMatchPatterns:inTab:forExtensionContext:completionHandler:))]
        fn webExtensionController_promptForPermissionMatchPatterns_inTab_forExtensionContext_completionHandler(
            &self,
            _controller: &WKWebExtensionController,
            _patterns: &NSSet<WKWebExtensionMatchPattern>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            _context: &WKWebExtensionContext,
            answer: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionMatchPattern>>, *mut NSDate)>,
        ) {
            answer.call((NonNull::from(&*NSSet::new()), ptr::null_mut()));
        }
    }
);

impl Refuser {
    fn new(window: Retained<WindowForSiteMods>, main_thread: MainThreadMarker) -> Retained<Self> {
        let refuser = Self::alloc(main_thread).set_ivars(window);
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(refuser), init] }
    }
}
