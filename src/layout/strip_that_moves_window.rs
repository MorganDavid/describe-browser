//! For a window without a layout, such as the first start screen: a strip at the top that
//! moves the window, as a title bar would.

use gpui::{MouseButton, MouseDownEvent, Pixels, Stateful, Window, div, prelude::*, px};

/// As high as a bar at the top, with the buttons of the window in its middle.
const HEIGHT_OF_STRIP: Pixels = px(44.);

/// For a window without a layout: as wide as the window, and as high as the buttons.
pub fn render_strip_that_moves_window() -> Stateful<gpui::Div> {
    let strip = div().w_full().flex_none().h(HEIGHT_OF_STRIP);
    move_window_with(strip, "strip that moves the window")
}

/// Dragging `area` moves the window, and a double-click does what the user chose in the
/// settings of macOS. Nothing behind it hears of the mouse.
fn move_window_with(area: gpui::Div, id: &'static str) -> Stateful<gpui::Div> {
    let on_press = |event: &MouseDownEvent, window: &mut Window, _: &mut gpui::App| {
        // From the press itself, and not from a later move. So a drag that began elsewhere,
        // such as of a tab, can come here without moving the window.
        match event.click_count {
            2 => window.titlebar_double_click(),
            _ => start_moving_window(window),
        }
    };
    area.id(id)
        .debug_selector(move || id.into())
        .occlude()
        .on_mouse_down(MouseButton::Left, on_press)
}

#[cfg(not(test))]
fn start_moving_window(window: &Window) {
    window.start_window_move();
}

/// GPUI's window for tests can't move.
#[cfg(test)]
fn start_moving_window(_: &Window) {
    tests::MOVES.with(|moves| moves.set(moves.get() + 1));
}

#[cfg(test)]
pub(super) mod tests {
    use std::cell::Cell;

    thread_local! {
        /// How often the window started to move.
        pub static MOVES: Cell<usize> = const { Cell::new(0) };
    }
}
