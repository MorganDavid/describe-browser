//! Messages that macOS shows outside the window. Everything that touches its
//! notification center is here.

use block2::{DynBlock, RcBlock};
use futures::channel::oneshot;
use objc2::{
    AnyThread, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSBundle, NSError, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationPresentationOptions, UNNotificationRequest, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use std::sync::Mutex;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq)]
pub struct Notification {
    pub title: String,
    pub text: String,
}

/// Says later why it couldn't be shown, for people to read.
pub type WasShown = oneshot::Receiver<Result<(), String>>;

pub trait NotificationCenter {
    fn show(&self, notification: Notification) -> WasShown;
}

/// The one of macOS. The first time, macOS itself asks you whether this app may.
pub struct MacNotificationCenter {
    /// `None` if it wasn't started as an app, because then macOS has no name for it, and
    /// would stop the program.
    center: Option<Retained<UNUserNotificationCenter>>,
    // The center doesn't keep this alive.
    _delegate: Retained<ShowsThemAlsoInFront>,
}

impl MacNotificationCenter {
    pub fn new() -> Self {
        let is_app = NSBundle::mainBundle().bundleIdentifier().is_some();
        let center = is_app.then(UNUserNotificationCenter::currentNotificationCenter);
        let delegate = ShowsThemAlsoInFront::new();
        if let Some(center) = &center {
            center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        }
        Self {
            center,
            _delegate: delegate,
        }
    }
}

impl NotificationCenter for MacNotificationCenter {
    fn show(&self, notification: Notification) -> WasShown {
        let (sender, was_shown) = oneshot::channel();
        let Some(center) = self.center.clone() else {
            let problem = "notifications work only in change-browse.app, such as with ./run.sh";
            sender.send(Err(problem.into())).ok();
            return was_shown;
        };
        // macOS calls these on any thread, and once.
        let sender = Mutex::new(Some(sender));
        let tell = move |result: Result<(), String>| {
            let sender = sender.lock().ok().and_then(|mut sender| sender.take());
            if let Some(sender) = sender {
                sender.send(result).ok();
            }
        };
        let tell = std::sync::Arc::new(tell);
        let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound;
        let its_center = center.clone();
        let when_decided = RcBlock::new(move |may: Bool, error: *mut NSError| {
            if !may.as_bool() {
                tell(Err(describe(error).unwrap_or_else(|| {
                    "macOS doesn't let change-browse show notifications. You can change that in \
                     System Settings, under Notifications"
                        .into()
                })));
                return;
            }
            let content = UNMutableNotificationContent::new();
            content.setTitle(&NSString::from_str(&notification.title));
            content.setBody(&NSString::from_str(&notification.text));
            let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
                &NSString::from_str(&Uuid::now_v7().to_string()),
                &content,
                None,
            );
            let tell = tell.clone();
            let when_shown = RcBlock::new(move |error: *mut NSError| {
                tell(match describe(error) {
                    Some(problem) => Err(problem),
                    None => Ok(()),
                });
            });
            its_center.addNotificationRequest_withCompletionHandler(&request, Some(&when_shown));
        });
        // It asks you only the first time.
        center.requestAuthorizationWithOptions_completionHandler(options, &when_decided);
        was_shown
    }
}

fn describe(error: *mut NSError) -> Option<String> {
    // SAFETY: macOS gives either null or an error that lives for this call.
    let error = unsafe { error.as_ref() }?;
    Some(error.localizedDescription().to_string())
}

define_class!(
    /// Without this, macOS shows nothing while the browser is in front.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't implement
    // `Drop`.
    #[unsafe(super(NSObject))]
    struct ShowsThemAlsoInFront;

    unsafe impl NSObjectProtocol for ShowsThemAlsoInFront {}

    #[allow(non_snake_case)]
    unsafe impl UNUserNotificationCenterDelegate for ShowsThemAlsoInFront {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn userNotificationCenter_willPresentNotification_withCompletionHandler(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            answer: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            answer.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }
    }
);

impl ShowsThemAlsoInFront {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(this), init] }
    }
}
