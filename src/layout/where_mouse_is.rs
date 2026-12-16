//! Asks macOS where the mouse is while it is outside the window. GPUI only tells about moves
//! inside, and `Window::mouse_position` is where the last of those was.

use gpui::{Pixels, Point, Size};

/// From the top left corner of the window in front, which must be ours. `None` if it isn't.
#[cfg(not(test))]
pub(super) fn ask_where_mouse_is(size_of_window: Size<Pixels>) -> Option<Point<Pixels>> {
    use gpui::{point, px};
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let from_bottom_left = app.keyWindow()?.mouseLocationOutsideOfEventStream();
    Some(point(
        px(from_bottom_left.x as f32),
        size_of_window.height - px(from_bottom_left.y as f32),
    ))
}

#[cfg(test)]
pub(super) fn ask_where_mouse_is(_: Size<Pixels>) -> Option<Point<Pixels>> {
    tests::POSITION.with(|position| position.get())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        /// What macOS says. `None` leaves the mouse where the last event was.
        pub static POSITION: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
    }
}
