//! Decides when a hidden panel slides in because the mouse is at its edge, and when it slides
//! out again. Only the rules: it knows nothing about panels, views or GPUI's window. The
//! numbers are in plans/25-panels-that-show-at-the-edge-plan.md too, under their requirements.

use super::layout_file::EdgeOfWindow;
use gpui::{Axis, Pixels, Point, Size, px};
use std::time::{Duration, Instant};

/// Every number about how this feels. To tune it, change one and run `./open-test-config.sh`.
#[derive(Clone, Debug)]
pub(super) struct FeelOfPanelsAtEdges {
    /// How near the edge counts, inside the window.
    pub distance_from_edge_inside_window: Pixels,
    /// How far outside the window still counts.
    pub distance_beyond_edge_that_counts: Pixels,
    /// How far above or below the window still counts as level with it.
    pub slack_beside_window: Pixels,
    /// How long the mouse must stay near the edge inside the window.
    pub wait_before_sliding_in: Duration,
    /// How long after the mouse has left.
    pub wait_before_sliding_out: Duration,
    pub duration_of_sliding_in: Duration,
    pub duration_of_sliding_out: Duration,
    /// How much of those can pass from one frame to the next. Drawing a panel for the first
    /// time takes longer, and the slide would jump over that time.
    pub longest_step_of_slide: Duration,
    /// How often the position is asked for while the mouse is outside and a panel is there.
    pub time_between_looks_at_mouse_outside_window: Duration,
    pub size_of_shadow: Pixels,
    /// From 0, which is none, to 1, which is black.
    pub darkness_of_shadow: f32,
}

impl Default for FeelOfPanelsAtEdges {
    fn default() -> Self {
        Self {
            distance_from_edge_inside_window: px(8.),
            distance_beyond_edge_that_counts: Pixels::MAX,
            slack_beside_window: px(40.),
            wait_before_sliding_in: Duration::ZERO,
            wait_before_sliding_out: Duration::from_millis(300),
            duration_of_sliding_in: Duration::from_millis(200),
            duration_of_sliding_out: Duration::from_millis(160),
            longest_step_of_slide: Duration::from_millis(17),
            time_between_looks_at_mouse_outside_window: Duration::from_millis(33),
            size_of_shadow: px(24.),
            darkness_of_shadow: 0.25,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct WhatIsKnownAboutTheMouse {
    /// From the top left corner of the window, also outside of it. `None` if unknown.
    pub position_from_window: Option<Point<Pixels>>,
    /// `false` also where another window covers ours.
    pub is_inside_window: bool,
    pub is_button_held: bool,
    pub size_of_window: Size<Pixels>,
    pub is_app_in_front: bool,
    pub now: Instant,
}

#[derive(Clone, Debug)]
pub(super) struct PanelAtEdge {
    pub edge: EdgeOfWindow,
    /// How far it reaches into the window when all of it is there.
    pub length: Pixels,
    pub state: StateOfPanelAtEdge,
    /// Whether a text field in it has the keyboard, or a button that was pressed in it is held.
    pub is_kept_open: bool,
    /// Whether something in front of it that belongs to it is open. Then it stays, also in the
    /// background. This never brings it back.
    pub has_open_child: bool,
    /// Whether something else has the window now, so that this panel may not come in.
    pub must_wait: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum StateOfPanelAtEdge {
    Hidden,
    /// Or still sliding in.
    Open,
    SlidingOut {
        /// How far it still reaches into the window.
        length_now: Pixels,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WhatToDoWithPanelAtEdge {
    SlideIn,
    SlideOut,
    /// Leave it as it is.
    Nothing,
}

/// Remembers what happened before, for one panel.
#[derive(Debug)]
pub(super) struct WatcherOfMouseAtEdges {
    was_inside_window: bool,
    was_app_in_front: bool,
    /// Since when it has been near the edge, inside the window.
    near_edge_since: Option<Instant>,
    /// Since when there has been no reason for the panel to stay.
    nothing_holds_it_since: Option<Instant>,
    /// Whether the mouse was at the edge when someone hid the panel, and still is. Only after
    /// leaving that can it bring the panel back.
    must_leave_edge_first: bool,
    /// The same for the place of the panel. While that slides out, being there doesn't bring it
    /// back then, but going to the edge does.
    must_leave_place_first: bool,
    look_again_at: Option<Instant>,
}

impl Default for WatcherOfMouseAtEdges {
    /// So that nothing seems to have happened just before the first look.
    fn default() -> Self {
        Self {
            was_inside_window: false,
            was_app_in_front: true,
            near_edge_since: None,
            nothing_holds_it_since: None,
            must_leave_edge_first: false,
            must_leave_place_first: false,
            look_again_at: None,
        }
    }
}

/// Where the mouse is, as this edge sees it.
struct Place {
    is_near_edge_inside: bool,
    /// Outside the window on that side, and level with it.
    is_beyond_edge: bool,
    /// Inside the window, from its edge.
    distance_inside: Option<Pixels>,
}

impl Place {
    fn find(
        mouse: &WhatIsKnownAboutTheMouse,
        edge: EdgeOfWindow,
        feel: &FeelOfPanelsAtEdges,
    ) -> Self {
        let Some(position) = mouse.position_from_window else {
            return Self {
                is_near_edge_inside: false,
                is_beyond_edge: false,
                distance_inside: None,
            };
        };
        let size = mouse.size_of_window;
        let (across, length_across, along, length_along) = match edge.axis() {
            Axis::Horizontal => (position.x, size.width, position.y, size.height),
            Axis::Vertical => (position.y, size.height, position.x, size.width),
        };
        // Less than 0 outside.
        let distance = match edge.is_at_start() {
            true => across,
            false => length_across - across,
        };
        let slack = feel.slack_beside_window;
        let is_level = along >= -slack && along <= length_along + slack;
        let is_inside = mouse.is_inside_window && distance >= px(0.);
        Self {
            is_near_edge_inside: is_inside && distance <= feel.distance_from_edge_inside_window,
            is_beyond_edge: !mouse.is_inside_window
                && is_level
                && distance < px(0.)
                && -distance <= feel.distance_beyond_edge_that_counts,
            distance_inside: is_inside.then_some(distance),
        }
    }

    fn is_at_edge(&self) -> bool {
        self.is_near_edge_inside || self.is_beyond_edge
    }

    /// Whether it is over something at the edge that reaches this far into the window, or
    /// beyond that edge.
    fn is_at_panel(&self, length: Pixels) -> bool {
        self.is_beyond_edge
            || self
                .distance_inside
                .is_some_and(|distance| distance < length)
    }
}

impl WatcherOfMouseAtEdges {
    /// Call this whenever something changed, and when [`Self::find_when_to_look_again`] says.
    pub fn decide_what_to_do(
        &mut self,
        mouse: &WhatIsKnownAboutTheMouse,
        panel: &PanelAtEdge,
        feel: &FeelOfPanelsAtEdges,
    ) -> WhatToDoWithPanelAtEdge {
        use WhatToDoWithPanelAtEdge::{Nothing, SlideIn, SlideOut};
        let place = Place::find(mouse, panel.edge, feel);
        let has_just_left = self.was_inside_window && !mouse.is_inside_window;
        let has_come_to_front = mouse.is_app_in_front && !self.was_app_in_front;
        self.was_inside_window = mouse.is_inside_window;
        self.was_app_in_front = mouse.is_app_in_front;
        self.must_leave_edge_first &= place.is_at_edge();
        self.must_leave_place_first &= place.is_at_panel(panel.length);
        self.near_edge_since = match place.is_near_edge_inside {
            true => self.near_edge_since.or(Some(mouse.now)),
            false => None,
        };
        self.look_again_at = None;
        let may_come_in = mouse.is_app_in_front
            && !mouse.is_button_held
            && !panel.must_wait
            && !self.must_leave_edge_first;
        let is_held = |length| panel.is_kept_open || place.is_at_panel(length);
        match panel.state {
            StateOfPanelAtEdge::Hidden => {
                self.nothing_holds_it_since = None;
                if !may_come_in {
                    return Nothing;
                }
                if place.is_beyond_edge && (has_just_left || has_come_to_front) {
                    return SlideIn;
                }
                let Some(since) = self.near_edge_since else {
                    return Nothing;
                };
                let until = since + feel.wait_before_sliding_in;
                if mouse.now >= until {
                    return SlideIn;
                }
                self.look_again_at = Some(until);
                Nothing
            }
            StateOfPanelAtEdge::SlidingOut { length_now } => {
                self.nothing_holds_it_since = None;
                let comes_back =
                    place.is_at_edge() || (is_held(length_now) && !self.must_leave_place_first);
                match may_come_in && comes_back {
                    true => SlideIn,
                    false => Nothing,
                }
            }
            StateOfPanelAtEdge::Open => {
                if panel.has_open_child {
                    self.nothing_holds_it_since = None;
                    return Nothing;
                }
                if !mouse.is_app_in_front {
                    return SlideOut;
                }
                if is_held(panel.length) {
                    self.nothing_holds_it_since = None;
                    return Nothing;
                }
                let since = *self.nothing_holds_it_since.get_or_insert(mouse.now);
                let until = since + feel.wait_before_sliding_out;
                if mouse.now >= until {
                    return SlideOut;
                }
                self.look_again_at = Some(until);
                Nothing
            }
        }
    }

    /// When to ask again if nothing changes before.
    pub fn find_when_to_look_again(&self) -> Option<Instant> {
        self.look_again_at
    }

    /// Someone hid the panel, and the mouse may be right there, such as on a button in it. That
    /// doesn't bring it back, but going to the edge does. At the edge, the mouse must leave that
    /// and come back.
    pub fn note_that_someone_hid_the_panel(
        &mut self,
        mouse: &WhatIsKnownAboutTheMouse,
        panel: &PanelAtEdge,
        feel: &FeelOfPanelsAtEdges,
    ) {
        let place = Place::find(mouse, panel.edge, feel);
        *self = Self {
            was_inside_window: mouse.is_inside_window,
            was_app_in_front: mouse.is_app_in_front,
            must_leave_edge_first: place.is_at_edge(),
            must_leave_place_first: place.is_at_panel(panel.length),
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{
        EdgeOfWindow::{Bottom, Left, Right, Top},
        StateOfPanelAtEdge::{Hidden, Open, SlidingOut},
        WhatToDoWithPanelAtEdge::{Nothing, SlideIn, SlideOut},
        *,
    };
    use gpui::{point, size};

    /// A window of 1000 × 600 with a panel of 240 at one edge, and a clock.
    struct Try {
        watcher: WatcherOfMouseAtEdges,
        mouse: WhatIsKnownAboutTheMouse,
        panel: PanelAtEdge,
        feel: FeelOfPanelsAtEdges,
    }

    impl Try {
        fn new(edge: EdgeOfWindow) -> Self {
            let mut this = Self {
                watcher: WatcherOfMouseAtEdges::default(),
                mouse: WhatIsKnownAboutTheMouse {
                    position_from_window: None,
                    is_inside_window: false,
                    is_button_held: false,
                    size_of_window: size(px(1000.), px(600.)),
                    is_app_in_front: true,
                    now: Instant::now(),
                },
                panel: PanelAtEdge {
                    edge,
                    length: px(240.),
                    state: Hidden,
                    is_kept_open: false,
                    has_open_child: false,
                    must_wait: false,
                },
                feel: FeelOfPanelsAtEdges::default(),
            };
            assert_eq!(this.look(), Nothing);
            this
        }

        /// One that is open, with the mouse on the page.
        fn open() -> Self {
            let mut this = Self::new(Left);
            assert_eq!(this.go_to(3., 300.), SlideIn);
            this.panel.state = Open;
            assert_eq!(this.go_to(100., 300.), Nothing);
            this
        }

        fn look(&mut self) -> WhatToDoWithPanelAtEdge {
            self.watcher
                .decide_what_to_do(&self.mouse, &self.panel, &self.feel)
        }

        fn go_to(&mut self, x: f32, y: f32) -> WhatToDoWithPanelAtEdge {
            self.mouse.position_from_window = Some(point(px(x), px(y)));
            self.mouse.is_inside_window = (0. ..=1000.).contains(&x) && (0. ..=600.).contains(&y);
            self.look()
        }

        fn after(&mut self, milliseconds: u64) -> WhatToDoWithPanelAtEdge {
            self.mouse.now += Duration::from_millis(milliseconds);
            self.look()
        }
    }

    #[test]
    fn r6_near_the_edge_inside_the_window() {
        for (edge, near, far) in [
            (Left, (8., 300.), (9., 300.)),
            (Right, (992., 300.), (991., 300.)),
            (Top, (500., 8.), (500., 9.)),
            (Bottom, (500., 592.), (500., 591.)),
        ] {
            let mut a_try = Try::new(edge);
            assert_eq!(a_try.go_to(far.0, far.1), Nothing, "{edge:?}");
            assert_eq!(a_try.go_to(near.0, near.1), SlideIn, "{edge:?}");
        }
        // The first pixel, at the side of the screen. And a corner counts for both edges.
        for edge in [Left, Top] {
            assert_eq!(Try::new(edge).go_to(0., 0.), SlideIn);
        }
    }

    #[test]
    fn r7_leaving_through_the_edge() {
        for (edge, x, y) in [
            (Left, -400., 300.),
            (Right, 1300., 300.),
            (Top, 500., -200.),
            (Bottom, 500., 900.),
        ] {
            for other_edge in [Left, Right, Top, Bottom] {
                let mut a_try = Try::new(other_edge);
                assert_eq!(a_try.go_to(500., 300.), Nothing);
                let expected = if edge == other_edge { SlideIn } else { Nothing };
                assert_eq!(a_try.go_to(x, y), expected, "{edge:?}, {other_edge:?}");
            }
        }
        // Level with the window, with a bit more at both ends.
        for (y, expected) in [
            (-41., Nothing),
            (-40., SlideIn),
            (640., SlideIn),
            (641., Nothing),
        ] {
            let mut a_try = Try::new(Left);
            a_try.go_to(500., 300.);
            assert_eq!(a_try.go_to(-100., y), expected, "{y}");
        }
        // Being there without having left doesn't count, nor does what is too far away.
        assert_eq!(Try::new(Left).go_to(-100., 300.), Nothing);
        let mut a_try = Try::new(Left);
        a_try.feel.distance_beyond_edge_that_counts = px(50.);
        a_try.go_to(500., 300.);
        assert_eq!(a_try.go_to(-51., 300.), Nothing);
    }

    #[test]
    fn another_window_over_ours_is_not_our_edge() {
        let mut a_try = Try::new(Left);
        a_try.go_to(500., 300.);
        a_try.mouse.is_inside_window = false;
        a_try.mouse.position_from_window = Some(point(px(4.), px(300.)));
        assert_eq!(a_try.look(), Nothing);
    }

    #[test]
    fn r8_already_there_when_the_app_comes_to_the_front() {
        for (x, expected) in [(-100., SlideIn), (1100., Nothing)] {
            let mut a_try = Try::new(Left);
            a_try.mouse.is_app_in_front = false;
            assert_eq!(a_try.go_to(x, 300.), Nothing);
            a_try.mouse.is_app_in_front = true;
            assert_eq!(a_try.look(), expected);
        }
    }

    #[test]
    fn r9_to_r11_what_stops_it() {
        let stops: [fn(&mut Try); 3] = [
            |a_try| a_try.mouse.is_button_held = true,
            |a_try| a_try.mouse.is_app_in_front = false,
            |a_try| a_try.panel.must_wait = true,
        ];
        for stop in stops {
            let mut a_try = Try::new(Left);
            a_try.go_to(500., 300.);
            stop(&mut a_try);
            assert_eq!(a_try.go_to(4., 300.), Nothing);
            assert_eq!(a_try.go_to(-100., 300.), Nothing);
        }
        // Letting go outside, after selecting text, isn't leaving the window.
        let mut a_try = Try::new(Left);
        a_try.go_to(500., 300.);
        a_try.mouse.is_button_held = true;
        a_try.go_to(-100., 300.);
        a_try.mouse.is_button_held = false;
        assert_eq!(a_try.look(), Nothing);
    }

    #[test]
    fn r12_the_wait_near_the_edge() {
        let mut a_try = Try::new(Left);
        a_try.feel.wait_before_sliding_in = Duration::from_millis(100);
        assert_eq!(a_try.go_to(4., 300.), Nothing);
        let again = a_try.watcher.find_when_to_look_again().unwrap();
        assert_eq!(again - a_try.mouse.now, Duration::from_millis(100));
        assert_eq!(a_try.after(99), Nothing);
        // Going away starts it over.
        a_try.go_to(20., 300.);
        assert_eq!(a_try.watcher.find_when_to_look_again(), None);
        a_try.go_to(4., 300.);
        assert_eq!(a_try.after(99), Nothing);
        assert_eq!(a_try.after(1), SlideIn);
        // Leaving never waits.
        a_try.go_to(500., 300.);
        assert_eq!(a_try.go_to(-100., 300.), SlideIn);
    }

    #[test]
    fn r23_to_r26_when_it_stays() {
        for (x, y) in [(239., 300.), (-5000., 300.), (-10., 630.)] {
            let mut a_try = Try::open();
            assert_eq!(a_try.go_to(x, y), Nothing);
            assert_eq!(a_try.after(5000), Nothing, "{x}, {y}");
        }
        let mut a_try = Try::open();
        a_try.panel.is_kept_open = true;
        a_try.go_to(600., 300.);
        assert_eq!(a_try.after(5000), Nothing);
    }

    #[test]
    fn r27_it_slides_out_a_moment_after_the_mouse_left() {
        for (x, y) in [(241., 300.), (1100., 300.), (-10., 700.)] {
            let mut a_try = Try::open();
            assert_eq!(a_try.go_to(x, y), Nothing);
            let again = a_try.watcher.find_when_to_look_again().unwrap();
            assert_eq!(again - a_try.mouse.now, Duration::from_millis(300));
            assert_eq!(a_try.after(299), Nothing);
            // Coming back starts the wait over.
            assert_eq!(a_try.go_to(100., 300.), Nothing);
            assert_eq!(a_try.go_to(x, y), Nothing);
            assert_eq!(a_try.after(299), Nothing);
            assert_eq!(a_try.after(1), SlideOut, "{x}, {y}");
        }
    }

    #[test]
    fn r28_it_slides_out_at_once_in_the_background() {
        let mut a_try = Try::open();
        a_try.panel.is_kept_open = true;
        a_try.mouse.is_app_in_front = false;
        assert_eq!(a_try.look(), SlideOut);
        a_try.panel.state = SlidingOut {
            length_now: px(200.),
        };
        assert_eq!(a_try.look(), Nothing);
    }

    #[test]
    fn an_open_child_holds_it_and_the_wait_starts_when_that_closes() {
        let mut a_try = Try::open();
        a_try.go_to(600., 300.);
        // Also in the middle of the wait.
        assert_eq!(a_try.after(200), Nothing);
        a_try.panel.has_open_child = true;
        assert_eq!(a_try.after(5000), Nothing);
        assert_eq!(a_try.watcher.find_when_to_look_again(), None);
        a_try.panel.has_open_child = false;
        assert_eq!(a_try.after(0), Nothing);
        assert_eq!(a_try.after(299), Nothing);
        assert_eq!(a_try.after(1), SlideOut);

        // In the background too, where nothing else holds it.
        let mut a_try = Try::open();
        a_try.panel.has_open_child = true;
        a_try.mouse.is_app_in_front = false;
        assert_eq!(a_try.after(5000), Nothing);
        a_try.panel.has_open_child = false;
        assert_eq!(a_try.look(), SlideOut);

        // It doesn't bring back one that someone hid.
        a_try.mouse.is_app_in_front = true;
        a_try.panel.has_open_child = true;
        a_try.go_to(600., 300.);
        for state in [
            SlidingOut {
                length_now: px(120.),
            },
            Hidden,
        ] {
            a_try.panel.state = state;
            assert_eq!(a_try.look(), Nothing);
        }
    }

    #[test]
    fn r30_it_comes_back_if_the_mouse_does() {
        let mut a_try = Try::open();
        a_try.panel.state = SlidingOut {
            length_now: px(120.),
        };
        // Where the panel was, and where it still is.
        assert_eq!(a_try.go_to(130., 300.), Nothing);
        assert_eq!(a_try.go_to(110., 300.), SlideIn);
        assert_eq!(a_try.go_to(-100., 300.), SlideIn);
    }

    fn hide(a_try: &mut Try, state: StateOfPanelAtEdge) {
        let Try {
            watcher,
            mouse,
            panel,
            feel,
        } = a_try;
        watcher.note_that_someone_hid_the_panel(mouse, panel, feel);
        panel.state = state;
    }

    #[test]
    fn r31a_hidden_with_the_mouse_on_it_the_panel_comes_back_at_the_edge() {
        let while_it_goes = SlidingOut {
            length_now: px(200.),
        };
        for state in [Hidden, while_it_goes] {
            for edge in [4., -100.] {
                // `open` has the mouse on the panel.
                let mut a_try = Try::open();
                hide(&mut a_try, state);
                for x in [100., 20., 150.] {
                    assert_eq!(a_try.go_to(x, 300.), Nothing, "{x}");
                }
                assert_eq!(a_try.go_to(edge, 300.), SlideIn, "{edge}");
            }
        }
    }

    #[test]
    fn r31a_hidden_with_the_mouse_at_the_edge_that_must_leave_first() {
        for edge in [4., -100.] {
            let mut a_try = Try::open();
            a_try.go_to(edge, 300.);
            hide(&mut a_try, Hidden);
            assert_eq!(a_try.after(5000), Nothing);
            // Coming to the front doesn't count either, while it hasn't left.
            a_try.mouse.is_app_in_front = false;
            a_try.look();
            a_try.mouse.is_app_in_front = true;
            assert_eq!(a_try.look(), Nothing, "{edge}");
            assert_eq!(a_try.go_to(20., 300.), Nothing);
            assert_eq!(a_try.go_to(4., 300.), SlideIn);
        }
        // From the page, also with one fast move.
        let mut a_try = Try::open();
        a_try.go_to(700., 300.);
        hide(&mut a_try, Hidden);
        assert_eq!(a_try.go_to(-100., 300.), SlideIn);
    }
}
