//! The red, yellow and green buttons of macOS. There is no title bar: macOS draws them over what
//! we draw, and gets the presses on them itself. They go where a mod drew
//! `SystemTrafficLightButtons`, and are hidden while no mod on screen has one.

use gpui::{
    AnyElement, App, Bounds, Pixels, Point, TitlebarOptions, Window, canvas, point, prelude::*, px,
    size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Until the first frame decides, and in a window without a layout.
const USUAL_PLACE_OF_FIRST_BUTTON: Point<Pixels> = point(px(13.), px(15.));

/// For the window to be opened with. `title` is only seen outside of it, such as in the menu
/// Window.
pub fn describe_title_bar(title: &str) -> TitlebarOptions {
    TitlebarOptions {
        title: Some(title.to_string().into()),
        appears_transparent: true,
        traffic_light_position: Some(USUAL_PLACE_OF_FIRST_BUTTON),
    }
}

/// Where, in the window, the mod in a panel drew `SystemTrafficLightButtons` when that panel was
/// last drawn. `None` if it has none.
pub(super) type AskForSystemTrafficLightButtons = Box<dyn Fn(&str, &App) -> Option<Bounds<Pixels>>>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum WhereTheButtonsAre {
    /// As macOS left them, such as before the first frame and after full screen.
    NotDecided,
    At(Bounds<Pixels>),
    Hidden,
}

/// Moves the buttons to the first panel drawn in a frame that has them. Shared with the
/// element that does it, after every panel was drawn.
#[derive(Default)]
pub(super) struct SystemTrafficLightButtons {
    /// The IDs of the panels in this frame, in the order in which they were drawn.
    panels_drawn_in_this_frame: RefCell<Vec<String>>,
    where_they_are: Cell<Option<WhereTheButtonsAre>>,
    are_hidden: Cell<bool>,
    ask: RefCell<Option<AskForSystemTrafficLightButtons>>,
}

impl SystemTrafficLightButtons {
    pub(super) fn ask_with(&self, ask: AskForSystemTrafficLightButtons) {
        self.ask.replace(Some(ask));
    }

    /// Call this when a frame begins.
    pub(super) fn forget_panels_drawn(&self) {
        self.panels_drawn_in_this_frame.borrow_mut().clear();
    }

    pub(super) fn note_panel_drawn(&self, panel_id: &str) {
        self.panels_drawn_in_this_frame
            .borrow_mut()
            .push(panel_id.into());
    }

    /// Put it after every panel, so that its turn comes after theirs.
    pub(super) fn render_element_that_moves_them(self: &Rc<Self>) -> AnyElement {
        let this = self.clone();
        let move_buttons = move |_, window: &mut Window, cx: &mut App| this.move_buttons(window, cx);
        canvas(move_buttons, |_, _, _, _| {})
            .absolute()
            .size_0()
            .into_any_element()
    }

    fn move_buttons(&self, window: &mut Window, cx: &mut App) {
        let before = self.where_they_are.get().unwrap_or(WhereTheButtonsAre::NotDecided);
        // macOS shows its own at the top of the screen, and would hide them too.
        if window.is_fullscreen() {
            self.where_they_are.set(Some(WhereTheButtonsAre::NotDecided));
            return;
        }
        let now = match self.find_first_drawn(cx) {
            Some(bounds) => WhereTheButtonsAre::At(bounds),
            None => WhereTheButtonsAre::Hidden,
        };
        self.where_they_are.set(Some(now));
        if now == before {
            return;
        }
        match now {
            WhereTheButtonsAre::At(bounds) => {
                if self.are_hidden.replace(false) {
                    show_buttons(window, true);
                }
                window.set_traffic_light_position(bounds.origin);
            }
            WhereTheButtonsAre::Hidden => {
                if !self.are_hidden.replace(true) {
                    show_buttons(window, false);
                }
            }
            WhereTheButtonsAre::NotDecided => {}
        }
    }

    fn find_first_drawn(&self, cx: &App) -> Option<Bounds<Pixels>> {
        let ask = self.ask.borrow();
        let ask = ask.as_ref()?;
        let drawn = self.panels_drawn_in_this_frame.borrow();
        drawn.iter().find_map(|panel_id| ask(panel_id, cx))
    }

    /// Each of the three, from the left, where they were put in the last frame. Empty while
    /// they are hidden or in full screen.
    pub(super) fn find_each_button(&self, window: &Window) -> Vec<Bounds<Pixels>> {
        match self.where_they_are.get() {
            Some(WhereTheButtonsAre::At(place)) if !window.is_fullscreen() => {
                find_each_button_in(place)
            }
            _ => Vec::new(),
        }
    }

    /// Where the first one is, for tests. `None` while they are hidden.
    #[cfg(test)]
    pub(super) fn find_place(&self) -> Option<Bounds<Pixels>> {
        match self.where_they_are.get() {
            Some(WhereTheButtonsAre::At(place)) => Some(place),
            _ => None,
        }
    }
}

/// The buttons are as high as the place, with the same space between them.
fn find_each_button_in(place: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let side = place.size.height;
    let from_button_to_button = (place.size.width - side) / 2.;
    let find_button = |number: usize| {
        let left = place.origin.x + from_button_to_button * number as f32;
        Bounds::new(point(left, place.origin.y), size(side, side))
    };
    (0..3).map(find_button).collect()
}

#[cfg(target_os = "macos")]
fn show_buttons(window: &Window, visible: bool) {
    window.set_native_titlebar_visibility(visible);
}

#[cfg(not(target_os = "macos"))]
fn show_buttons(_: &Window, _: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_button_is_as_high_as_the_place() {
        let place = Bounds::new(point(px(10.), px(20.)), size(px(60.), px(14.)));
        let buttons = find_each_button_in(place);
        let lefts: Vec<_> = buttons.iter().map(|button| button.left()).collect();
        assert_eq!(lefts, [px(10.), px(33.), px(56.)]);
        assert!(buttons.iter().all(|button| button.size == size(px(14.), px(14.))));
    }
}
