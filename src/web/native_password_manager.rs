//! Opens the password manager of macOS on a login field, and shows its key there. macOS
//! draws both, asks for Touch ID and types into the page. The browser never gets a password,
//! and never learns what you picked. See plans/27-passwords-without-apples-approval-plan.md.
//!
//! Two names here aren't in Apple's headers: the selector below, and the one that `PageObserver`
//! hears a click on the key with. Without the first there is no key, and without the second
//! nothing happens when you click it.

use block2::RcBlock;
use objc2::{
    MainThreadMarker, MainThreadOnly, available, class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSError, NSNumber, NSString, NSTimer, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use std::ptr::{self, NonNull};

const SCRIPT: &str = include_str!("key_in_login_fields.js");

/// WebKit tells macOS about the field a moment after the page has it. Asked sooner, nothing
/// opens.
const SECONDS_UNTIL_MACOS_KNOWS_THE_FIELD: f64 = 0.15;

/// What Edit → AutoFill → Passwords… sends in every app.
fn open_for_focused_field() -> Sel {
    sel!(_handleInsertFromPasswordsCommand:)
}

#[derive(Clone)]
pub(super) struct NativePasswordManager {
    /// Only scripts in it can show the key. It can't be found again by a name.
    world: Retained<WKContentWorld>,
}

impl NativePasswordManager {
    /// `None` before macOS 27, or if a later one can't do it any more.
    pub fn new(main_thread: MainThreadMarker) -> Option<Self> {
        let app = NSApplication::sharedApplication(main_thread);
        if !available!(macos = 27.0) || !app.respondsToSelector(open_for_focused_field()) {
            return None;
        }
        // SAFETY: We are on the main thread, and macOS 27 has all of these.
        let world = unsafe {
            let configuration: Retained<AnyObject> =
                msg_send![class!(WKContentWorldConfiguration), new];
            let _: () = msg_send![&configuration, setAutofillScriptingEnabled: true];
            msg_send![class!(WKContentWorld), worldWithConfiguration: &*configuration]
        };
        Some(Self { world })
    }

    /// Shows the key in the pages of this configuration. Call this once for each. Pages that
    /// a page opens have it already.
    pub fn show_key_in_pages_of(
        &self,
        configuration: &WKWebViewConfiguration,
        main_thread: MainThreadMarker,
    ) {
        // SAFETY: We are on the main thread.
        unsafe {
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(main_thread),
                &NSString::from_str(SCRIPT),
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
                &self.world,
            );
            configuration.userContentController().addUserScript(&script);
        }
    }

    /// For the field that you are in, or else the first one for a password. Does nothing if
    /// there is none, or if the page doesn't have the keyboard by then.
    pub fn open_on(&self, page: &WKWebView) {
        let weak_page = Weak::new(page);
        let when_focused = RcBlock::new(move |has_field: *mut AnyObject, _: *mut NSError| {
            // SAFETY: WebKit gives an object or null.
            let has_field = unsafe { has_field.as_ref() };
            let has_field = has_field.and_then(|answer| answer.downcast_ref::<NSNumber>());
            if !has_field.is_some_and(NSNumber::as_bool) {
                return;
            }
            let weak_page = weak_page.clone();
            let ask = RcBlock::new(move |_: NonNull<NSTimer>| {
                if let Some(page) = weak_page.load().filter(|page| has_keyboard(page)) {
                    ask_macos(page.mtm());
                }
            });
            // SAFETY: The block is called on this thread, which is the main one.
            unsafe {
                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                    SECONDS_UNTIL_MACOS_KNOWS_THE_FIELD,
                    false,
                    &ask,
                );
            }
        });
        // SAFETY: We are on the main thread.
        unsafe {
            page.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                ns_string!("globalThis.focusFieldToFill?.() ?? false"),
                None,
                &self.world,
                Some(&when_focused),
            );
        }
    }
}

/// Otherwise macOS would fill something else, such as the address bar.
fn has_keyboard(page: &WKWebView) -> bool {
    page.window().is_some_and(|window| {
        let focused = window.firstResponder();
        window.isKeyWindow() && focused.is_some_and(|it| ptr::addr_eq(&*it, page))
    })
}

fn ask_macos(main_thread: MainThreadMarker) {
    let app = NSApplication::sharedApplication(main_thread);
    // SAFETY: `new` checked that the app has it, and it takes the sender, which may be nil.
    unsafe { app.sendAction_to_from(open_for_focused_field(), Some(&app), None) };
}
