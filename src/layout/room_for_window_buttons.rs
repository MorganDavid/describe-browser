//! The red, yellow and green buttons of macOS. There is no title bar: macOS draws them over
//! the top left corner of what we draw, and gets the presses on them itself. Around them, the
//! corner belongs to whatever is there, a mod or the page, which draws and is clicked there.
//! Only what the browser writes itself, such as problems, moves out of the way.

use super::layout_file::{EntryIndex, LayoutTree, Shows};
use gpui::{
    Axis, Bounds, MouseButton, MouseDownEvent, Pixels, Size, Stateful, TitlebarOptions, Window,
    div, point, prelude::*, px, size,
};
use std::collections::HashMap;

/// Where the buttons are. Agents and mods know these numbers too: see the guide for agents, and
/// `component-library/empty-space-for-window-buttons.js`.
pub(super) const CORNER: Size<Pixels> = size(px(80.), px(44.));

const LEFT_OF_FIRST_BUTTON: Pixels = px(13.);
/// So that they are in the middle of the corner, and of the shipped address bar.
const ABOVE_BUTTONS: Pixels = px(15.);
const SIZE_OF_BUTTON: Pixels = px(14.);
/// From the left of one to the left of the next. macOS decides this, and the size.
const FROM_BUTTON_TO_BUTTON: Pixels = px(23.);

/// For the window to be opened with. `title` is only seen outside of it, such as in the menu
/// Window.
pub fn describe_title_bar(title: &str) -> TitlebarOptions {
    TitlebarOptions {
        title: Some(title.to_string().into()),
        appears_transparent: true,
        traffic_light_position: Some(point(LEFT_OF_FIRST_BUTTON, ABOVE_BUTTONS)),
    }
}

/// Where the buttons are in the window, from the left. macOS hides them in full screen.
pub fn find_window_buttons(window: &Window) -> Vec<Bounds<Pixels>> {
    if window.is_fullscreen() {
        return Vec::new();
    }
    let find_button = |number: usize| {
        let left = LEFT_OF_FIRST_BUTTON + FROM_BUTTON_TO_BUTTON * number as f32;
        Bounds::new(
            point(left, ABOVE_BUTTONS),
            size(SIZE_OF_BUTTON, SIZE_OF_BUTTON),
        )
    };
    (0..3).map(find_button).collect()
}

/// How much of an entry in the corner, from its left, is under the buttons. Only what the
/// browser writes above it moves that far to the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Room(pub Pixels);

/// What to do for each entry in the corner. The others aren't in it.
pub(super) fn make_room(tree: &LayoutTree) -> HashMap<EntryIndex, Room> {
    let mut rooms = HashMap::new();
    if tree.takes_space(tree.root) {
        make_room_in(tree, tree.root, CORNER.width, &mut rooms);
    }
    rooms
}

/// For a panel that peeks over the corner.
pub(super) fn make_room_while_peeking() -> Room {
    Room(CORNER.width)
}

fn make_room_in(
    tree: &LayoutTree,
    entry: EntryIndex,
    covered: Pixels,
    rooms: &mut HashMap<EntryIndex, Room>,
) {
    match &tree.entries[entry].shows {
        Shows::Mod(_) | Shows::Pages => {
            rooms.insert(entry, Room(covered));
        }
        Shows::Split { axis, children } => {
            let visible = tree.visible_among(children);
            match axis {
                Axis::Vertical => {
                    if let Some(&first) = visible.first() {
                        make_room_in(tree, first, covered, rooms);
                    }
                }
                Axis::Horizontal => {
                    let mut covered = covered;
                    for child in visible {
                        make_room_in(tree, child, covered, rooms);
                        // Only a narrow one leaves some of the buttons to the next. One
                        // without a size takes all that is left, which is more than enough.
                        match tree.entries[child].size {
                            Some(size) if size < covered => covered -= size,
                            _ => break,
                        }
                    }
                }
            }
        }
    }
}

/// For a window without a layout: as wide as the window, and as high as the buttons.
pub fn render_strip_that_moves_window() -> Stateful<gpui::Div> {
    let strip = div().w_full().flex_none().h(CORNER.height);
    move_window_with(strip, "strip that moves the window")
}

/// Dragging `area` moves the window, and a double-click does what the user chose in the
/// settings of macOS. Nothing behind it hears of the mouse.
pub(super) fn move_window_with(area: gpui::Div, id: &'static str) -> Stateful<gpui::Div> {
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
    use super::*;
    use crate::{layout::choose_layout, mod_finder::TextFile};
    use std::cell::Cell;

    thread_local! {
        /// How often the window started to move.
        pub static MOVES: Cell<usize> = const { Cell::new(0) };
    }

    /// The rooms, by the order of the entries on screen.
    fn rooms_in(layout: &str) -> Vec<Room> {
        let layout = choose_layout(TextFile {
            path: "layout.json".into(),
            text: Ok(layout.into()),
        });
        assert_eq!(layout.error, None);
        let rooms = make_room(&layout.tree);
        let mut in_order = Vec::new();
        add_in_order(&layout.tree, layout.tree.root, &rooms, &mut in_order);
        assert_eq!(in_order.len(), rooms.len());
        in_order
    }

    fn add_in_order(
        tree: &LayoutTree,
        entry: EntryIndex,
        rooms: &HashMap<EntryIndex, Room>,
        in_order: &mut Vec<Room>,
    ) {
        in_order.extend(rooms.get(&entry));
        if let Shows::Split { children, .. } = &tree.entries[entry].shows {
            for &child in children {
                add_in_order(tree, child, rooms, in_order);
            }
        }
    }

    #[test]
    fn only_what_is_in_the_corner_gets_room() {
        let all = Room(CORNER.width);
        let bar_and_page = r#"{ "column": [{ "mod": "bar", "size": 44 }, { "pages": true }] }"#;
        let cases = [
            (
                format!(r#"{{ "row": [{{ "mod": "tabs", "size": 240 }}, {bar_and_page}] }}"#),
                vec![all],
            ),
            // A bar is like any other mod: it draws around the buttons itself.
            (
                format!(
                    r#"{{ "row": [{{ "mod": "tabs", "size": 240, "hidden": true }}, {bar_and_page}] }}"#
                ),
                vec![all],
            ),
            // So is the page: the buttons are over it.
            (
                r#"{ "row": [{ "pages": true }, { "mod": "tabs", "size": 240 }] }"#.into(),
                vec![all],
            ),
            // A narrow mod leaves the rest to what is beside it.
            (
                format!(r#"{{ "row": [{{ "mod": "icons", "size": 50 }}, {bar_and_page}] }}"#),
                vec![all, Room(px(30.))],
            ),
            (
                r#"{ "row": [{ "mod": "icons", "size": 50 }, { "pages": true }] }"#.into(),
                vec![all, Room(px(30.))],
            ),
        ];
        for (layout, expected) in cases {
            assert_eq!(rooms_in(&layout), expected, "{layout}");
        }
    }
}
