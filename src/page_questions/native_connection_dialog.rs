//! The dialog of macOS that asks whether a terminal may use page tools on a site, as a sheet
//! on the window. Drawn by the browser: no page and no mod can draw it, change it or press it.

use super::{
    ALLOW_FOR_A_WHILE, ALWAYS_ALLOW, ConnectionChoice, ConnectionDialog, DONT_ALLOW,
    DONT_ASK_AGAIN, OpenConnectionDialog, describe_connection_dialog,
};
use block2::RcBlock;
use futures::channel::oneshot;
use gpui::Window;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertSecondButtonReturn, NSAlertStyle,
    NSAlertThirdButtonReturn, NSModalResponse, NSWindow,
};
use objc2_foundation::NSString;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;

/// What the sheet ends with when it is closed without a press.
const CLOSED_WITHOUT_A_CHOICE: NSModalResponse = -1;

/// An [`super::AskAboutConnection`]. Return and Escape both press Don't Allow, so that a key
/// pressed while typing in the terminal never allows anything.
pub fn ask_about_connection_with_appkit(
    dialog: ConnectionDialog,
    window: &mut Window,
) -> OpenConnectionDialog {
    let (sender, choice) = oneshot::channel();
    let Some(main_thread) = MainThreadMarker::new() else {
        return OpenConnectionDialog {
            choice,
            close: Box::new(|| {}),
        };
    };
    let (title, message) = describe_connection_dialog(&dialog);
    let alert = NSAlert::new(main_thread);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&title));
    alert.setInformativeText(&NSString::from_str(&message));
    // In this order, so that the first three answers have names in AppKit.
    for name in [DONT_ALLOW, ALWAYS_ALLOW, ALLOW_FOR_A_WHILE, DONT_ASK_AGAIN] {
        alert.addButtonWithTitle(&NSString::from_str(name));
    }
    let buttons = alert.buttons();
    for (place, button) in buttons.iter().enumerate() {
        // Return presses the first one, Don't Allow. Escape presses it too.
        let key = match place {
            0 => "\r",
            _ => "",
        };
        button.setKeyEquivalent(&NSString::from_str(key));
    }
    let sender = Cell::new(Some(sender));
    let shown = alert.clone();
    let when_answered = RcBlock::new(move |response: NSModalResponse| {
        let _ = &shown;
        // The first is Don't Allow, and so is anything else, such as closing it.
        let choice = if response == NSAlertSecondButtonReturn {
            ConnectionChoice::AlwaysAllow
        } else if response == NSAlertThirdButtonReturn {
            ConnectionChoice::AllowForAWhile
        } else if response == NSAlertThirdButtonReturn + 1 {
            ConnectionChoice::DontAskAgain
        } else {
            ConnectionChoice::DontAllow
        };
        if let Some(sender) = sender.take() {
            sender.send(choice).ok();
        }
    });
    let Some(appkit_window) = find_appkit_window(window) else {
        // Never without a window. Then nothing is allowed: the choice is canceled.
        return OpenConnectionDialog {
            choice,
            close: Box::new(|| {}),
        };
    };
    let escape = EscapeMeansDontAllow::listen(&alert, main_thread);
    alert.beginSheetModalForWindow_completionHandler(&appkit_window, Some(&when_answered));
    let sheet = alert.window();
    // Through the window that it was given to, which knows it also before it is shown.
    let close = Box::new(move || {
        let _ = &escape;
        appkit_window.endSheet_returnCode(&sheet, CLOSED_WITHOUT_A_CHOICE);
    });
    OpenConnectionDialog { choice, close }
}

/// Escape closes the sheet as Don't Allow. An alert only gives Escape to a button named
/// Cancel, so this listens for it while the sheet is the key window.
struct EscapeMeansDontAllow {
    monitor: Option<Retained<objc2::runtime::AnyObject>>,
}

impl EscapeMeansDontAllow {
    fn listen(alert: &NSAlert, main_thread: MainThreadMarker) -> Self {
        use objc2_app_kit::{NSEvent, NSEventMask};
        let sheet = alert.window();
        let first_button = alert.buttons().firstObject();
        let handler = RcBlock::new(move |event: std::ptr::NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit gives an event that lives while this runs.
            let event_ref = unsafe { event.as_ref() };
            let is_escape = event_ref.keyCode() == 53;
            let is_for_sheet = event_ref.window(main_thread).is_some_and(|window| window == sheet);
            if is_escape && is_for_sheet {
                if let Some(button) = &first_button {
                    // SAFETY: on the main thread, with a button of the alert.
                    unsafe { button.performClick(None) };
                }
                return std::ptr::null_mut();
            }
            event.as_ptr()
        });
        // SAFETY: on the main thread. The monitor is removed when this is dropped.
        let monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &handler)
        };
        Self { monitor }
    }
}

impl Drop for EscapeMeansDontAllow {
    fn drop(&mut self) {
        if let Some(monitor) = self.monitor.take() {
            // SAFETY: it was made by addLocalMonitorForEventsMatchingMask_handler.
            unsafe { objc2_app_kit::NSEvent::removeMonitor(&monitor) };
        }
    }
}

fn find_appkit_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: GPUI's window has this view for as long as it is open, which it is now.
    let view: &objc2_app_kit::NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}
