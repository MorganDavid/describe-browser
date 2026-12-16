//! Slides panels in and out at the edges of the window. A hidden one comes in over the pages
//! while the mouse is at its edge, which is called peeking: nothing else moves for that. A
//! docked one that is shown or hidden takes its space bit by bit. When the mouse counts as at
//! an edge is decided in `mouse_at_edges`.

use super::{
    WindowLayout,
    layout_file::{EdgeOfWindow, EntryIndex},
    mouse_at_edges::{
        FeelOfPanelsAtEdges, PanelAtEdge, StateOfPanelAtEdge, WatcherOfMouseAtEdges,
        WhatIsKnownAboutTheMouse, WhatToDoWithPanelAtEdge,
    },
    place_along,
    where_mouse_is::ask_where_mouse_is,
};
use gpui::{
    Along, AnyElement, App, Axis, BoxShadow, Context, Div, FocusHandle, HitboxBehavior,
    KeyDownEvent, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    Size, Subscription, Task, Window, canvas, div, hsla, point, prelude::*, px,
};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Everything that the layout remembers about this.
#[derive(Default)]
pub(super) struct PanelsAtEdges {
    pub feel: FeelOfPanelsAtEdges,
    mouse: MouseAsLastSeen,
    /// For each panel that can peek now.
    watchers: HashMap<EntryIndex, WatcherOfMouseAtEdges>,
    /// At most one for each edge.
    peeking: Vec<PeekingPanel>,
    /// The peeking panel in which a button was pressed that is still held.
    pressed_in: Option<EntryIndex>,
    next_look: Option<Task<()>>,
    /// One at a time. The next one ends it.
    docked_slide: Option<SlideOfDockedPanel>,
}

#[derive(Default)]
struct MouseAsLastSeen {
    position: Option<Point<Pixels>>,
    is_inside_window: bool,
    is_button_held: bool,
    size_of_window: Size<Pixels>,
    is_app_in_front: bool,
}

/// A hidden panel that is drawn over the pages at its edge.
struct PeekingPanel {
    entry: EntryIndex,
    edge: EdgeOfWindow,
    slide: Slide,
    /// Of everything in it.
    focus: FocusHandle,
    /// Whether the page should have the keyboard instead, because the panel is going.
    gives_keyboard_back: bool,
    _when_keyboard_moves: [Subscription; 2],
}

/// A panel in a row or column that was just shown or hidden.
struct SlideOfDockedPanel {
    /// The outermost entry that comes or goes with it, then what is in that, and the panel
    /// itself last.
    entries: Vec<EntryIndex>,
    /// Of the first of those, when it isn't sliding.
    full_length: Pixels,
    goes_to_start: bool,
    slide: Slide,
}

#[derive(Clone, Copy, Debug)]
struct Slide {
    started: Instant,
    duration: Duration,
    /// How much of the panel was on screen then, from 0 to 1.
    from: f32,
    comes_in: bool,
}

impl Slide {
    /// Part of the way takes part of the time.
    fn start(from: f32, comes_in: bool, feel: &FeelOfPanelsAtEdges, cx: &App) -> Self {
        let (duration, way) = match comes_in {
            true => (feel.duration_of_sliding_in, 1. - from),
            false => (feel.duration_of_sliding_out, from),
        };
        Self {
            started: cx.background_executor().now(),
            duration: match cx.reduce_motion() {
                true => Duration::ZERO,
                false => duration.mul_f32(way.clamp(0., 1.)),
            },
            from,
            comes_in,
        }
    }

    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= self.duration
    }

    /// How much of the panel is on screen. It comes in ever slower, and goes ever faster.
    fn share_on_screen(&self, now: Instant) -> f32 {
        let to = if self.comes_in { 1. } else { 0. };
        if self.is_over(now) {
            return to;
        }
        let elapsed = now.saturating_duration_since(self.started);
        let time = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        let way = match self.comes_in {
            true => 1. - (1. - time).powi(3),
            false => time.powi(2),
        };
        self.from + (to - self.from) * way
    }
}

/// What a docked panel that is sliding does to the row or column that it is in.
pub(super) struct PartOfSlidingPanel {
    pub length_now: Pixels,
    pub full_length: Pixels,
    /// Whether it goes to the left or up, and not to the right or down.
    pub goes_to_start: bool,
}

impl WindowLayout {
    pub(super) fn follow_activation(window: &mut Window, cx: &mut Context<Self>) {
        let look = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.ask_where_mouse_is_outside(window);
            this.look_at_mouse(window, cx);
        };
        cx.observe_window_activation(window, look).detach();
    }

    /// Forgets everything but the mouse. What was peeking is hidden.
    pub(super) fn forget_panels_at_edges(&mut self) {
        let at_edges = &mut self.at_edges;
        at_edges.watchers.clear();
        at_edges.peeking.clear();
        at_edges.pressed_in = None;
        at_edges.next_look = None;
        at_edges.docked_slide = None;
    }

    pub(super) fn is_any_panel_peeking(&self) -> bool {
        !self.at_edges.peeking.is_empty()
    }

    pub(super) fn peeking_entries(&self) -> impl Iterator<Item = EntryIndex> {
        self.at_edges.peeking.iter().map(|peeking| peeking.entry)
    }

    /// Shows a docked panel. One that is peeking stays where it is, and is docked there.
    pub(super) fn slide_docked_panel_in(&mut self, panel: EntryIndex, cx: &mut Context<Self>) {
        if self.tree.is_docked_on_screen(panel) {
            return;
        }
        let now = cx.background_executor().now();
        let mut from = self.share_of_docked_slide(panel, now).unwrap_or(0.);
        if let Some(place) = self.find_peeking(panel) {
            let peeking = self.at_edges.peeking.remove(place);
            from = peeking.slide.share_on_screen(now);
        }
        self.at_edges.watchers.remove(&panel);
        self.end_slide_of_docked_panel();
        let entries = self.tree.find_what_goes_with(panel);
        self.tree.show_panel(panel);
        self.start_docked_slide(panel, entries, from, true, cx);
    }

    /// Hides a panel, docked or peeking. Until the mouse has been elsewhere, it doesn't peek.
    pub(super) fn slide_panel_out(&mut self, panel: EntryIndex, cx: &mut Context<Self>) {
        if self.find_peeking(panel).is_some() {
            self.slide_peeking_panel_out(panel, cx);
            self.note_that_someone_hid(panel, cx);
            return;
        }
        if !self.tree.is_docked_on_screen(panel) {
            // It may be in something hidden.
            self.tree.hide_panel(panel);
            return;
        }
        let now = cx.background_executor().now();
        let from = self.share_of_docked_slide(panel, now).unwrap_or(1.);
        self.end_slide_of_docked_panel();
        self.tree.hide_panel(panel);
        let entries = self.tree.find_what_goes_with(panel);
        self.start_docked_slide(panel, entries, from, false, cx);
        self.note_that_someone_hid(panel, cx);
    }

    fn share_of_docked_slide(&self, panel: EntryIndex, now: Instant) -> Option<f32> {
        let sliding = self.at_edges.docked_slide.as_ref()?;
        (sliding.entries.last() == Some(&panel)).then(|| sliding.slide.share_on_screen(now))
    }

    /// Does nothing for a panel that touches no edge, so that it is there or gone at once.
    fn start_docked_slide(
        &mut self,
        panel: EntryIndex,
        entries: Vec<EntryIndex>,
        from: f32,
        comes_in: bool,
        cx: &App,
    ) {
        let slide = Slide::start(from, comes_in, &self.at_edges.feel, cx);
        let Some(&outermost) = entries.first() else {
            return;
        };
        let drawn_length = self.drawn_lengths.borrow().get(&outermost).copied();
        let full_length = drawn_length.or(self.tree.entries[outermost].size);
        if slide.duration.is_zero() || self.tree.find_edge_that_a_panel_touches(panel).is_none() {
            return;
        }
        if let Some(full_length) = full_length {
            self.at_edges.docked_slide = Some(SlideOfDockedPanel {
                entries,
                full_length,
                goes_to_start: self.tree.is_first_on_screen(outermost),
                slide,
            });
            self.follow_docked_slide(cx.background_executor().now());
        }
    }

    /// Everything is then where it stays.
    pub(super) fn end_slide_of_docked_panel(&mut self) {
        let Some(sliding) = self.at_edges.docked_slide.take() else {
            return;
        };
        for entry in sliding.entries {
            let entry = &mut self.tree.entries[entry];
            entry.is_sliding_out = false;
            entry.length_while_sliding = None;
        }
    }

    fn follow_docked_slide(&mut self, now: Instant) {
        let Some(sliding) = &self.at_edges.docked_slide else {
            return;
        };
        if sliding.slide.is_over(now) {
            return self.end_slide_of_docked_panel();
        }
        for &entry in &sliding.entries {
            self.tree.entries[entry].is_sliding_out = !sliding.slide.comes_in;
        }
        let length_now = sliding.full_length * sliding.slide.share_on_screen(now);
        self.tree.entries[sliding.entries[0]].length_while_sliding = Some(length_now);
    }

    pub(super) fn find_part_of_sliding_panel(
        &self,
        entry: EntryIndex,
    ) -> Option<PartOfSlidingPanel> {
        let length_now = self.tree.entries[entry].length_while_sliding?;
        let sliding = self.at_edges.docked_slide.as_ref()?;
        Some(PartOfSlidingPanel {
            length_now,
            full_length: sliding.full_length,
            goes_to_start: sliding.goes_to_start,
        })
    }

    /// Moves everything that slides to where it is now, and asks for another frame if
    /// anything still moves.
    pub(super) fn follow_slides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.at_edges.mouse.size_of_window = window.viewport_size();
        let now = cx.background_executor().now();
        self.follow_docked_slide(now);
        let peeking = &mut self.at_edges.peeking;
        peeking.retain(|peeking| peeking.slide.comes_in || !peeking.slide.is_over(now));
        let still_moves = self.at_edges.docked_slide.is_some()
            || peeking.iter().any(|peeking| !peeking.slide.is_over(now));
        if still_moves {
            window.request_animation_frame();
        }
        if peeking.iter().any(|peeking| peeking.gives_keyboard_back) {
            cx.defer_in(window, Self::give_keyboard_back);
        }
    }

    fn give_keyboard_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut has_it = false;
        for peeking in &mut self.at_edges.peeking {
            if std::mem::take(&mut peeking.gives_keyboard_back) {
                has_it |= peeking.focus.contains_focused(window, cx);
            }
        }
        if has_it {
            self.focus_page(window, cx);
        }
    }

    fn find_peeking(&self, entry: EntryIndex) -> Option<usize> {
        self.peeking_entries().position(|peeking| peeking == entry)
    }

    /// How far a panel reaches into the window when it peeks: as when it was last docked, or
    /// else what the file says.
    fn find_length_at_edge(&self, panel: EntryIndex, edge: EdgeOfWindow) -> Pixels {
        let length_of_window = self.at_edges.mouse.size_of_window.along(edge.axis());
        let Some(entry) = self.tree.find_entry_with_length_from(edge, panel) else {
            return length_of_window;
        };
        let drawn_length = self.drawn_lengths.borrow().get(&entry).copied();
        let entry = &self.tree.entries[entry];
        // Without any size, it would share the window with the page.
        let length = drawn_length.or(entry.size).unwrap_or(length_of_window / 2.);
        length
            .max(entry.min.unwrap_or_default())
            .min(entry.max.unwrap_or(Pixels::MAX))
    }

    fn describe_mouse(&self, now: Instant) -> WhatIsKnownAboutTheMouse {
        let mouse = &self.at_edges.mouse;
        WhatIsKnownAboutTheMouse {
            position_from_window: mouse.position,
            is_inside_window: mouse.is_inside_window,
            is_button_held: mouse.is_button_held,
            size_of_window: mouse.size_of_window,
            is_app_in_front: mouse.is_app_in_front,
            now,
        }
    }

    fn note_that_someone_hid(&mut self, panel: EntryIndex, cx: &App) {
        let Some(edge) = self.tree.find_edge_that_a_panel_touches(panel) else {
            return;
        };
        let at_edge = PanelAtEdge {
            edge,
            length: self.find_length_at_edge(panel, edge),
            state: StateOfPanelAtEdge::Hidden,
            is_kept_open: false,
            must_wait: false,
        };
        self.ask_where_mouse_is_if_outside();
        let mouse = self.describe_mouse(cx.background_executor().now());
        let watcher = self.at_edges.watchers.entry(panel).or_default();
        watcher.note_that_someone_hid_the_panel(&mouse, &at_edge, &self.at_edges.feel);
    }

    /// Inside, GPUI tells about every move.
    fn ask_where_mouse_is_if_outside(&mut self) {
        let mouse = &mut self.at_edges.mouse;
        if !mouse.is_inside_window {
            mouse.position = ask_where_mouse_is(mouse.size_of_window).or(mouse.position);
        }
    }

    fn ask_where_mouse_is_outside(&mut self, window: &Window) {
        self.at_edges.mouse.size_of_window = window.viewport_size();
        self.ask_where_mouse_is_if_outside();
    }

    /// Does what the rules say now, for every panel that can peek or does.
    fn look_at_mouse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut panels = self.tree.find_hidden_panels_that_show_at_edges();
        for peeking in &self.at_edges.peeking {
            if !panels.iter().any(|(panel, _)| *panel == peeking.entry) {
                panels.push((peeking.entry, peeking.edge));
            }
        }
        let watchers = &mut self.at_edges.watchers;
        watchers.retain(|watched, _| panels.iter().any(|(panel, _)| panel == watched));
        self.at_edges.mouse.size_of_window = window.viewport_size();
        self.at_edges.mouse.is_app_in_front = window.is_window_active();
        let now = cx.background_executor().now();
        let mouse = self.describe_mouse(now);
        let has_something_else_to_do = self.line_drag.is_some()
            || self
                .open_floating_panels
                .iter()
                .any(|open| open.blocks_window);
        let mut next_look: Option<Instant> = None;
        let mut look_by = |time: Instant| {
            next_look = Some(next_look.map_or(time, |earlier| earlier.min(time)));
        };
        for (panel, edge) in panels {
            let peeking = self.find_peeking(panel);
            let peeking = peeking.map(|place| &self.at_edges.peeking[place]);
            let edge = peeking.map_or(edge, |peeking| peeking.edge);
            let length = self.find_length_at_edge(panel, edge);
            let at_edge = PanelAtEdge {
                edge,
                length,
                state: match peeking {
                    None => StateOfPanelAtEdge::Hidden,
                    Some(peeking) if peeking.slide.comes_in => StateOfPanelAtEdge::Open,
                    Some(peeking) => StateOfPanelAtEdge::SlidingOut {
                        length_now: length * peeking.slide.share_on_screen(now),
                    },
                },
                is_kept_open: self.at_edges.pressed_in == Some(panel)
                    || peeking.is_some_and(|peeking| {
                        !peeking.gives_keyboard_back && peeking.focus.contains_focused(window, cx)
                    }),
                must_wait: has_something_else_to_do
                    || self
                        .at_edges
                        .peeking
                        .iter()
                        .any(|other| other.edge == edge && other.entry != panel),
            };
            let watcher = self.at_edges.watchers.entry(panel).or_default();
            let decision = watcher.decide_what_to_do(&mouse, &at_edge, &self.at_edges.feel);
            if let Some(time) = watcher.find_when_to_look_again() {
                look_by(time);
            }
            match decision {
                WhatToDoWithPanelAtEdge::SlideIn => {
                    self.slide_peeking_panel_in(panel, edge, window, cx);
                }
                WhatToDoWithPanelAtEdge::SlideOut => self.slide_peeking_panel_out(panel, cx),
                WhatToDoWithPanelAtEdge::Nothing => {}
            }
        }
        let must_follow_mouse = !mouse.is_inside_window && mouse.is_app_in_front;
        if must_follow_mouse && self.is_any_panel_peeking() {
            look_by(
                now + self
                    .at_edges
                    .feel
                    .time_between_looks_at_mouse_outside_window,
            );
        }
        self.at_edges.next_look = next_look.map(|time| {
            let wait = time.saturating_duration_since(now);
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let look = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.ask_where_mouse_is_outside(window);
                    this.look_at_mouse(window, cx);
                };
                this.update_in(cx, look).ok();
            })
        });
    }

    fn slide_peeking_panel_in(
        &mut self,
        panel: EntryIndex,
        edge: EdgeOfWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let now = cx.background_executor().now();
        if let Some(place) = self.find_peeking(panel) {
            let from = self.at_edges.peeking[place].slide.share_on_screen(now);
            let slide = Slide::start(from, true, &self.at_edges.feel, cx);
            let peeking = &mut self.at_edges.peeking[place];
            peeking.slide = slide;
            peeking.gives_keyboard_back = false;
        } else {
            // It can't be drawn in two places.
            let from = self.share_of_docked_slide(panel, now).unwrap_or(0.);
            self.end_slide_of_docked_panel();
            let focus = cx.focus_handle();
            // So that it goes when the keyboard does, also while the mouse is still.
            let when_keyboard_moves = [
                cx.on_focus_in(&focus, window, Self::look_at_mouse),
                cx.on_focus_out(&focus, window, |this, _, window, cx| {
                    this.look_at_mouse(window, cx);
                }),
            ];
            self.at_edges.peeking.push(PeekingPanel {
                entry: panel,
                edge,
                slide: Slide::start(from, true, &self.at_edges.feel, cx),
                focus,
                gives_keyboard_back: false,
                _when_keyboard_moves: when_keyboard_moves,
            });
        }
        cx.notify();
    }

    fn slide_peeking_panel_out(&mut self, panel: EntryIndex, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(place) = self.find_peeking(panel) else {
            return;
        };
        let slide = self.at_edges.peeking[place].slide;
        if !slide.comes_in {
            return;
        }
        let slide = Slide::start(slide.share_on_screen(now), false, &self.at_edges.feel, cx);
        let peeking = &mut self.at_edges.peeking[place];
        peeking.slide = slide;
        peeking.gives_keyboard_back = true;
        cx.notify();
    }

    fn slide_every_peeking_panel_out(&mut self, cx: &mut Context<Self>) {
        for panel in self.peeking_entries().collect::<Vec<_>>() {
            self.slide_peeking_panel_out(panel, cx);
        }
    }

    /// Hears about the mouse before anything under it does, also over a page.
    pub(super) fn render_listener_for_edges(&self, cx: &mut Context<Self>) -> Option<Div> {
        // Also while none is hidden, to know where the mouse is when one becomes so.
        if !self.tree.has_panels_that_show_at_edges() {
            return None;
        }
        let layout = cx.weak_entity();
        let listener = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let this = layout.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase.capture() {
                        let is_button_held = event.pressed_button.is_some();
                        let hear = |this: &mut Self, cx: &mut Context<Self>| {
                            if !is_button_held {
                                this.at_edges.pressed_in = None;
                            }
                            this.at_edges.mouse.is_button_held = is_button_held;
                            this.hear_of_mouse_at(event.position, window, cx);
                        };
                        this.update(cx, hear).ok();
                    }
                });
                let this = layout.clone();
                window.on_mouse_event(move |event: &MouseExitEvent, phase, window, cx| {
                    if phase.capture() {
                        let hear = |this: &mut Self, cx: &mut Context<Self>| {
                            let mouse = &mut this.at_edges.mouse;
                            mouse.position = Some(event.position);
                            mouse.is_inside_window = false;
                            this.look_at_mouse(window, cx);
                        };
                        this.update(cx, hear).ok();
                    }
                });
                let this = layout.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase.capture() {
                        let hear = |this: &mut Self, cx: &mut Context<Self>| {
                            this.at_edges.mouse.is_button_held = true;
                            this.at_edges.pressed_in =
                                this.find_peeking_panel_at(event.position, cx);
                            this.hear_of_mouse_at(event.position, window, cx);
                        };
                        this.update(cx, hear).ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase.capture() {
                        let hear = |this: &mut Self, cx: &mut Context<Self>| {
                            this.at_edges.pressed_in = None;
                            // Still held for this look, so that letting go outside, after
                            // selecting text, doesn't count as leaving.
                            this.hear_of_mouse_at(event.position, window, cx);
                            this.at_edges.mouse.is_button_held = false;
                        };
                        layout.update(cx, hear).ok();
                    }
                });
            },
        );
        Some(div().absolute().child(listener))
    }

    fn hear_of_mouse_at(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let size = window.viewport_size();
        let mouse = &mut self.at_edges.mouse;
        mouse.position = Some(position);
        mouse.is_inside_window = (px(0.)..=size.width).contains(&position.x)
            && (px(0.)..=size.height).contains(&position.y);
        self.look_at_mouse(window, cx);
    }

    fn find_peeking_panel_at(&self, position: Point<Pixels>, cx: &App) -> Option<EntryIndex> {
        let now = cx.background_executor().now();
        let mut peeking = self.at_edges.peeking.iter();
        let is_here = |peeking: &&PeekingPanel| {
            let length = self.find_length_at_edge(peeking.entry, peeking.edge);
            let length_of_window = self
                .at_edges
                .mouse
                .size_of_window
                .along(peeking.edge.axis());
            let at = position.along(peeking.edge.axis());
            let distance = match peeking.edge.is_at_start() {
                true => at,
                false => length_of_window - at,
            };
            distance < length * peeking.slide.share_on_screen(now)
        };
        Some(peeking.rfind(is_here)?.entry)
    }

    /// Goes over the page. A press there that no panel or box is in front of ends all peeking,
    /// and the page gets it too.
    pub(super) fn render_listener_over_page(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.is_any_panel_peeking() {
            return None;
        }
        let layout = cx.weak_entity();
        let listener = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                    if phase.capture() && hitbox.is_hovered(window) {
                        let end = |this: &mut Self, cx: &mut Context<Self>| {
                            this.slide_every_peeking_panel_out(cx);
                        };
                        layout.update(cx, end).ok();
                    }
                });
            },
        );
        Some(listener.absolute().top_0().left_0().size_full())
    }

    /// The peeking panels, each at its edge and over everything that is docked.
    pub(super) fn render_peeking_panels(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = cx.background_executor().now();
        let line_color = self.theme.read(cx).colors().border;
        let feel = &self.at_edges.feel;
        let draw = |peeking: &PeekingPanel| {
            let PeekingPanel { entry, edge, .. } = *peeking;
            let length = self.find_length_at_edge(entry, edge);
            let share = peeking.slide.share_on_screen(now);
            let beyond_edge = -length * (1. - share);
            let panel = div().absolute();
            let panel = match edge.axis() {
                Axis::Horizontal => panel.top_0().h_full().w(length),
                Axis::Vertical => panel.left_0().w_full().h(length),
            };
            let panel = match edge {
                EdgeOfWindow::Left => panel.left(beyond_edge),
                EdgeOfWindow::Right => panel.right(beyond_edge),
                EdgeOfWindow::Top => panel.top(beyond_edge),
                EdgeOfWindow::Bottom => panel.bottom(beyond_edge),
            };
            // Where a docked panel has it: in the first pixel of whatever comes second.
            let line = match edge.is_at_start() {
                true => place_along(edge.axis(), length, px(1.)),
                false => place_along(edge.axis(), px(0.), px(1.)),
            };
            let shadow = BoxShadow {
                color: hsla(0., 0., 0., feel.darkness_of_shadow * share),
                offset: point(px(0.), px(0.)),
                blur_radius: feel.size_of_shadow,
                spread_radius: px(0.),
                inset: false,
            };
            // Without an ID, so that what is in it keeps its state when it is docked.
            panel
                .debug_selector(|| "peeking panel".into())
                .shadow(vec![shadow])
                .occlude()
                .track_focus(&peeking.focus)
                // A press on it doesn't take the keyboard from the page, as when it is docked.
                .on_any_mouse_down(|_, window, _| window.prevent_default())
                // A mod hears it first, so that Escape can close its own menu.
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                        cx.stop_propagation();
                        this.slide_panel_out(entry, cx);
                    }
                }))
                .child(
                    div()
                        .size_full()
                        .overflow_hidden()
                        .child(self.render_entry(entry, cx)),
                )
                .child(line.bg(line_color))
                .into_any_element()
        };
        self.at_edges.peeking.iter().map(draw).collect()
    }

    /// The peeking panels that cover the corner with the buttons of the window, and how high
    /// each one is if it is at the top.
    pub(super) fn peeking_panels_in_corner(&self) -> Vec<(EntryIndex, Option<Pixels>)> {
        let peeking = self.at_edges.peeking.iter();
        let in_corner = peeking.filter(|peeking| peeking.edge.is_at_start());
        in_corner
            .map(|peeking| {
                let length = self.find_length_at_edge(peeking.entry, peeking.edge);
                let height = (peeking.edge == EdgeOfWindow::Top).then_some(length);
                (peeking.entry, height)
            })
            .collect()
    }
}
