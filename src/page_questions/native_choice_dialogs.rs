//! The dialogs of macOS that ask whether a terminal may use page tools on a site or do anything
//! in a page, and whether a site mod may run a program, as sheets on the window. Drawn by the browser: no page and no
//! mod can draw them, change them or press them.

use super::{
    ALLOW_FOR_15_MINUTES, ALLOW_FOR_A_WHILE, ALLOW_UNTIL_QUIT, ALWAYS_ALLOW, CommandChoice,
    CommandDialog, ConnectionChoice, ConnectionDialog, DONT_ALLOW, DONT_ASK_AGAIN,
    FullPageAccessChoice, FullPageAccessDialog, OpenCommandDialog, OpenConnectionDialog,
    OpenFullPageAccessDialog, describe_command_dialog, describe_connection_dialog,
    describe_full_page_access_dialog,
};
use block2::RcBlock;
use futures::channel::oneshot;
use gpui::Window;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse, NSWindow};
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
    let (title, message) = describe_connection_dialog(&dialog);
    let buttons = [DONT_ALLOW, ALWAYS_ALLOW, ALLOW_FOR_A_WHILE, DONT_ASK_AGAIN];
    let (sender, choice) = oneshot::channel();
    let close = show_sheet_with_buttons(&title, &message, &buttons, window, move |pressed| {
        let choice = match pressed {
            Some(1) => ConnectionChoice::AlwaysAllow,
            Some(2) => ConnectionChoice::AllowForAWhile,
            Some(3) => ConnectionChoice::DontAskAgain,
            _ => ConnectionChoice::DontAllow,
        };
        sender.send(choice).ok();
    });
    OpenConnectionDialog { choice, close }
}

/// An [`super::AskAboutFullPageAccess`]. Return and Escape both press Don't Allow.
pub fn ask_about_full_page_access_with_appkit(
    dialog: FullPageAccessDialog,
    window: &mut Window,
) -> OpenFullPageAccessDialog {
    let (title, message) = describe_full_page_access_dialog(&dialog);
    let buttons = [DONT_ALLOW, ALLOW_FOR_15_MINUTES];
    let (sender, choice) = oneshot::channel();
    let close = show_sheet_with_buttons(&title, &message, &buttons, window, move |pressed| {
        let choice = match pressed {
            Some(1) => FullPageAccessChoice::AllowFor15Minutes,
            _ => FullPageAccessChoice::DontAllow,
        };
        sender.send(choice).ok();
    });
    OpenFullPageAccessDialog { choice, close }
}

/// An [`super::AskAboutCommand`]. Return and Escape both press Don't Allow.
pub fn ask_about_command_with_appkit(dialog: CommandDialog, window: &mut Window) -> OpenCommandDialog {
    let (title, message) = describe_command_dialog(&dialog);
    let buttons = [DONT_ALLOW, ALLOW_UNTIL_QUIT, ALLOW_FOR_A_WHILE];
    let (sender, choice) = oneshot::channel();
    let close = show_sheet_with_buttons(&title, &message, &buttons, window, move |pressed| {
        let choice = match pressed {
            Some(1) => CommandChoice::AllowUntilQuit,
            Some(2) => CommandChoice::AllowForAWhile,
            _ => CommandChoice::DontAllow,
        };
        sender.send(choice).ok();
    });
    OpenCommandDialog { choice, close }
}

/// The first button is the one that allows nothing: Return and Escape press it. `when_pressed`
/// hears the place of the button, or `None` if the sheet ended without a press. Without a
/// window it never hears anything. Returns how to close the sheet without a press.
fn show_sheet_with_buttons(
    title: &str,
    message: &str,
    buttons: &[&str],
    window: &mut Window,
    when_pressed: impl FnOnce(Option<usize>) + 'static,
) -> Box<dyn FnOnce()> {
    let Some(main_thread) = MainThreadMarker::new() else {
        return Box::new(|| {});
    };
    let alert = NSAlert::new(main_thread);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    for name in buttons {
        alert.addButtonWithTitle(&NSString::from_str(name));
    }
    for (place, button) in alert.buttons().iter().enumerate() {
        // Return presses the first one. Escape presses it too.
        let key = match place {
            0 => "\r",
            _ => "",
        };
        button.setKeyEquivalent(&NSString::from_str(key));
    }
    let count = buttons.len();
    let when_pressed = Cell::new(Some(when_pressed));
    let shown = alert.clone();
    let when_answered = RcBlock::new(move |response: NSModalResponse| {
        let _ = &shown;
        let place = usize::try_from(response - NSAlertFirstButtonReturn).ok();
        if let Some(when_pressed) = when_pressed.take() {
            when_pressed(place.filter(|place| *place < count));
        }
    });
    let Some(appkit_window) = find_appkit_window(window) else {
        // Never without a window. Then nothing is allowed: the choice is canceled.
        return Box::new(|| {});
    };
    let escape = EscapeMeansDontAllow::listen(&alert, main_thread);
    alert.beginSheetModalForWindow_completionHandler(&appkit_window, Some(&when_answered));
    let sheet = alert.window();
    // Through the window that it was given to, which knows it also before it is shown.
    Box::new(move || {
        let _ = &escape;
        appkit_window.endSheet_returnCode(&sheet, CLOSED_WITHOUT_A_CHOICE);
    })
}

/// Escape closes the sheet with its first button. An alert only gives Escape to a button
/// named Cancel, so this listens for it while the sheet is the key window.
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

/// An [`super::IsWindowInFront`]: the main window of the app in front. Not the key window,
/// which a sheet on it is while it is open.
pub fn is_window_in_front_with_appkit(window: &Window) -> bool {
    let Some(main_thread) = MainThreadMarker::new() else {
        return false;
    };
    let is_app_in_front = objc2_app_kit::NSApplication::sharedApplication(main_thread).isActive();
    is_app_in_front && find_appkit_window(window).is_some_and(|window| window.isMainWindow())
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
