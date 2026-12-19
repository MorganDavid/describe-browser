//! Asks macOS to make this app the default web browser. macOS asks the user first, in a
//! dialog of its own, and this hears what they chose. Only `main.rs` uses it: the browser
//! gets it as a function, so that tests can have their own.

use block2::RcBlock;
use futures::{
    FutureExt as _,
    channel::oneshot,
    future::{LocalBoxFuture, ready},
};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSBundle, NSError, ns_string};

/// What macOS says when the user chose to keep the browser that they had: the
/// `NSUserCancelledError` of Cocoa. That isn't a mistake.
const USER_KEPT_THEIR_BROWSER: isize = 3072;

/// Done when macOS has asked the user and has answered. Fails only if macOS couldn't do it,
/// such as when this program isn't in an app.
pub fn ask_macos_to_make_this_app_the_default_browser()
-> LocalBoxFuture<'static, Result<(), String>> {
    let app = NSBundle::mainBundle().bundleURL();
    let is_an_app = app
        .path()
        .is_some_and(|path| path.to_string().ends_with(".app"));
    if !is_an_app {
        let problem = "only Describe.app can be the default browser, and this browser runs \
                       outside of it";
        return ready(Err(problem.to_string())).boxed_local();
    }
    let (sender, answer) = oneshot::channel();
    let sender = std::sync::Mutex::new(Some(sender));
    // macOS calls this once, on a thread of its own.
    let when_done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: macOS passes either nothing or an error that lives for this call.
        let error = unsafe { error.as_ref() };
        let outcome = match error {
            Some(error) if error.code() != USER_KEPT_THEIR_BROWSER => Err(format!(
                "macOS couldn't make Describe the default browser: {}",
                error.localizedDescription()
            )),
            _ => Ok(()),
        };
        if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
            sender.send(outcome).ok();
        }
    });
    // macOS changes https together with http: it makes the app the default browser.
    NSWorkspace::sharedWorkspace()
        .setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(
            &app,
            ns_string!("http"),
            Some(&when_done),
        );
    async move {
        answer
            .await
            .unwrap_or_else(|_| Err("macOS never answered".to_string()))
    }
    .boxed_local()
}
