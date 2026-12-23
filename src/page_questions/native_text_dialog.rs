//! The dialog of macOS with a text field, as a sheet on the window, like Safari's for
//! `prompt()`.

use super::TextDialog;
use block2::RcBlock;
use futures::channel::oneshot;
use gpui::Window;
use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponse, NSTextField, NSView, NSWindow,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, ns_string};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;

const WIDTH_OF_FIELD: f64 = 300.;
const HEIGHT_OF_FIELD: f64 = 24.;

/// An [`super::AskForText`]. If it isn't on the main thread, which never happens, the answer
/// is that you canceled.
pub fn ask_for_text_with_appkit(
    dialog: TextDialog,
    window: &mut Window,
) -> oneshot::Receiver<Option<String>> {
    let (sender, typed) = oneshot::channel();
    let Some(main_thread) = MainThreadMarker::new() else {
        return typed;
    };
    let alert = NSAlert::new(main_thread);
    alert.setMessageText(&NSString::from_str(&dialog.title));
    alert.setInformativeText(&NSString::from_str(&dialog.message));
    alert.addButtonWithTitle(ns_string!("OK"));
    alert.addButtonWithTitle(ns_string!("Cancel"));
    let size = NSSize::new(WIDTH_OF_FIELD, HEIGHT_OF_FIELD);
    let frame = NSRect::new(NSPoint::new(0., 0.), size);
    let field = NSTextField::initWithFrame(NSTextField::alloc(main_thread), frame);
    field.setStringValue(&NSString::from_str(&dialog.default_text));
    alert.setAccessoryView(Some(&field));
    alert.window().setInitialFirstResponder(Some(&field));

    let sender = Cell::new(Some(sender));
    // The block keeps the alert until it is answered.
    let shown = alert.clone();
    let when_answered = RcBlock::new(move |response: NSModalResponse| {
        let _ = &shown;
        let typed = (response == NSAlertFirstButtonReturn).then(|| field.stringValue().to_string());
        if let Some(sender) = sender.take() {
            sender.send(typed).ok();
        }
    });
    match find_appkit_window(window) {
        Some(appkit_window) => {
            alert.beginSheetModalForWindow_completionHandler(&appkit_window, Some(&when_answered));
        }
        None => when_answered.call((alert.runModal(),)),
    }
    typed
}

fn find_appkit_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // SAFETY: GPUI's window has this view for as long as it is open, which it is now.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    view.window()
}
