//! The red, yellow and green buttons of macOS. There is no title bar: macOS draws them over
//! the top left corner of what we draw. So nothing else may be there.
//!
//! A mod that is high leaves the corner empty itself, because it may want to draw beside the
//! buttons. We make the room where a mod can't know that it has to.

use super::layout_file::{EntryIndex, LayoutTree, Shows};
use gpui::{
    Axis, Bounds, IntoElement, MouseButton, MouseDownEvent, Pixels, Size, Stateful,
    TitlebarOptions, Window, div, point, prelude::*, px, size,
};
use std::collections::HashMap;

/// What to keep empty. Agents and mods know these numbers too: see the guide for agents, and
/// `mods/vertical-tabs`.
pub(super) const CORNER: Size<Pixels> = size(px(80.), px(44.));

const LEFT_OF_FIRST_BUTTON: Pixels = px(13.);
/// So that they are in the middle of the corner, and of the shipped address bar.
const ABOVE_BUTTONS: Pixels = px(15.);
const SIZE_OF_BUTTON: Pixels = px(14.);
/// From the left of one to the left of the next. macOS decides this, and the size.
const FROM_BUTTON_TO_BUTTON: Pixels = px(23.);

/// Something at most this high is a bar, with everything in it beside each other.
const HIGHEST_BAR: Pixels = px(60.);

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

/// How we keep one entry from being under the buttons. Each width is how much of it, from its
/// left, would be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Room {
    /// A bar: what is in it starts further to the right.
    AtTheLeft(Pixels),
    /// A page can't make room, so it gets an empty row above it.
    RowAbove,
    /// A high mod makes room itself. Only what we write above it has to move.
    OnlyForProblems(Pixels),
}

/// What to do for each entry in the corner. The others aren't in it.
pub(super) fn make_room(tree: &LayoutTree) -> HashMap<EntryIndex, Room> {
    let mut rooms = HashMap::new();
    if tree.takes_space(tree.root) {
        make_room_in(tree, tree.root, CORNER.width, &mut rooms);
    }
    rooms
}

/// For a panel that peeks over the corner, with its height if it is at the top. The same as
/// when it is docked there.
pub(super) fn make_room_while_peeking(height: Option<Pixels>) -> Room {
    match height {
        Some(height) if height <= HIGHEST_BAR => Room::AtTheLeft(CORNER.width),
        _ => Room::OnlyForProblems(CORNER.width),
    }
}

fn make_room_in(
    tree: &LayoutTree,
    entry: EntryIndex,
    covered: Pixels,
    rooms: &mut HashMap<EntryIndex, Room>,
) {
    match &tree.entries[entry].shows {
        Shows::Mod(_) => {
            rooms.insert(entry, Room::OnlyForProblems(covered));
        }
        Shows::Pages => {
            rooms.insert(entry, Room::RowAbove);
        }
        Shows::Split { axis, children } => {
            let visible = tree.visible_among(children);
            match axis {
                Axis::Vertical => {
                    let Some(&first) = visible.first() else {
                        return;
                    };
                    let size = tree.entries[first].size;
                    // One that is alone gets the whole height, whatever its size.
                    let is_bar = visible.len() > 1
                        && size.is_some_and(|size| size <= HIGHEST_BAR)
                        && !tree.shows_pages_in(first);
                    if is_bar {
                        rooms.insert(first, Room::AtTheLeft(covered));
                    } else {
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

/// The corner with the buttons. Always there, so that the window can be moved whatever the
/// mods do.
pub(super) fn render_corner() -> impl IntoElement {
    let corner = div().absolute().top_0().left_0();
    move_window_with(corner.w(CORNER.width).h(CORNER.height), "window buttons")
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
        let all = CORNER.width;
        let bar_and_page = r#"{ "column": [{ "mod": "bar", "size": 44 }, { "pages": true }] }"#;
        let cases = [
            // A high mod beside anything.
            (
                format!(r#"{{ "row": [{{ "mod": "tabs", "size": 240 }}, {bar_and_page}] }}"#),
                vec![Room::OnlyForProblems(all)],
            ),
            // The same, while it is hidden.
            (
                format!(
                    r#"{{ "row": [{{ "mod": "tabs", "size": 240, "hidden": true }}, {bar_and_page}] }}"#
                ),
                vec![Room::AtTheLeft(all)],
            ),
            (
                r#"{ "row": [{ "pages": true }, { "mod": "tabs", "size": 240 }] }"#.into(),
                vec![Room::RowAbove],
            ),
            // A bar of two mods moves as one.
            (
                r#"{ "column": [
                    { "size": 40, "row": [{ "mod": "a", "size": 40 }, { "mod": "b" }] },
                    { "pages": true }
                ] }"#
                    .into(),
                vec![Room::AtTheLeft(all)],
            ),
            // A narrow mod leaves the rest to what is beside it.
            (
                format!(r#"{{ "row": [{{ "mod": "icons", "size": 50 }}, {bar_and_page}] }}"#),
                vec![Room::OnlyForProblems(all), Room::AtTheLeft(px(30.))],
            ),
            (
                r#"{ "row": [{ "mod": "icons", "size": 50 }, { "pages": true }] }"#.into(),
                vec![Room::OnlyForProblems(all), Room::RowAbove],
            ),
            // With a size, but it gets the whole height.
            (
                r#"{ "row": [
                    { "column": [{ "mod": "a", "size": 40 }, { "mod": "b", "hidden": true }] },
                    { "pages": true }
                ] }"#
                    .into(),
                vec![Room::OnlyForProblems(all)],
            ),
        ];
        for (layout, expected) in cases {
            assert_eq!(rooms_in(&layout), expected, "{layout}");
        }
    }
}
