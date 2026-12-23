//! Slides panels in and out at the edges of the window, over the pages. A hidden one comes in
//! while the mouse is at its edge, which is called peeking: nothing else moves for that. When
//! the mouse counts as at an edge is decided in `mouse_at_edges`.
//!
//! One that an action shows or hides slides too, where it is docked. Pages are slow to get
//! another size, so they get it only once: after the panel came in, or before it goes.

use super::{
    WindowLayout,
    layout_file::{EdgeOfWindow, EntryIndex, Shows},
    mouse_at_edges::{
        FeelOfPanelsAtEdges, PanelAtEdge, StateOfPanelAtEdge, WatcherOfMouseAtEdges,
        WhatIsKnownAboutTheMouse, WhatToDoWithPanelAtEdge,
    },
    place_along,
    place_over_pages::{AreaInWindow, PlacedOverArea, StripAtEdge},
    room_for_window_buttons::{Room, make_room, make_room_while_peeking},
    where_mouse_is::ask_where_mouse_is,
};
use crate::styled_components_for_mods::is_text_field_focused;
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
    /// Each panel once. Of those that peek, at most one for each edge.
    over_pages: Vec<PanelOverPages>,
    /// The peeking panel in which a button was pressed that is still held.
    pressed_in: Option<EntryIndex>,
    next_look: Option<Task<()>>,
}

#[derive(Default)]
struct MouseAsLastSeen {
    position: Option<Point<Pixels>>,
    is_inside_window: bool,
    is_button_held: bool,
    size_of_window: Size<Pixels>,
    is_app_in_front: bool,
}

/// A panel that is drawn over the pages, and is hidden in the layout meanwhile.
struct PanelOverPages {
    entry: EntryIndex,
    edge: EdgeOfWindow,
    slide: Slide,
    /// Where it is docked, if it slides there. One that peeks gets the whole edge.
    docked_place: Option<DockedPlace>,
    /// Whether an action showed it, so that it is docked as soon as all of it is there.
    is_docked_when_in: bool,
    /// Of everything in it.
    focus: FocusHandle,
    /// Whether the page should have the keyboard instead, because the panel is going.
    gives_keyboard_back: bool,
    /// Only while it peeks.
    _when_keyboard_moves: Option<[Subscription; 2]>,
}

impl PanelOverPages {
    fn is_peeking(&self) -> bool {
        self.slide.comes_in && !self.is_docked_when_in
    }
}

struct DockedPlace {
    /// The row or column that it is in, and its area.
    row_or_column: EntryIndex,
    area: AreaInWindow,
    /// For the buttons of the window.
    room: Option<Room>,
}

#[derive(Clone, Copy, Debug)]
struct Slide {
    last_frame: Instant,
    elapsed: Duration,
    duration: Duration,
    /// How much of the panel was on screen at first, from 0 to 1.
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
            last_frame: cx.background_executor().now(),
            elapsed: Duration::ZERO,
            duration: match cx.reduce_motion() {
                true => Duration::ZERO,
                false => duration.mul_f32(way.clamp(0., 1.)),
            },
            from,
            comes_in,
        }
    }

    fn go_on(&mut self, now: Instant, feel: &FeelOfPanelsAtEdges) {
        let step = now.saturating_duration_since(self.last_frame);
        self.elapsed += step.min(feel.longest_step_of_slide);
        self.last_frame = now;
    }

    fn is_over(&self) -> bool {
        self.elapsed >= self.duration
    }

    /// How much of the panel is on screen. It comes in ever slower, and goes ever faster.
    fn share_on_screen(&self) -> f32 {
        let to = if self.comes_in { 1. } else { 0. };
        if self.is_over() {
            return to;
        }
        let time = self.elapsed.as_secs_f32() / self.duration.as_secs_f32();
        let way = match self.comes_in {
            true => 1. - (1. - time).powi(3),
            false => time.powi(2),
        };
        self.from + (to - self.from) * way
    }
}

impl WindowLayout {
    pub(super) fn follow_activation(window: &mut Window, cx: &mut Context<Self>) {
        let look = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.ask_where_mouse_is_outside(window);
            this.look_at_mouse(window, cx);
        };
        cx.observe_window_activation(window, look).detach();
    }

    /// Forgets everything but the mouse. What was over the pages is hidden.
    pub(super) fn forget_panels_at_edges(&mut self) {
        let at_edges = &mut self.at_edges;
        at_edges.watchers.clear();
        at_edges.over_pages.clear();
        at_edges.pressed_in = None;
        at_edges.next_look = None;
    }

    pub(super) fn is_any_panel_over_pages(&self) -> bool {
        !self.at_edges.over_pages.is_empty()
    }

    /// Those that aren't going.
    pub(super) fn panels_that_came_over_pages(&self) -> impl Iterator<Item = EntryIndex> {
        let panels = self.at_edges.over_pages.iter();
        let came = panels.filter(|panel| panel.slide.comes_in);
        came.map(|panel| panel.entry)
    }

    /// Also while it still slides there.
    pub(super) fn is_docked_or_will_be(&self, panel: EntryIndex) -> bool {
        self.tree.is_docked_on_screen(panel)
            || self
                .find_over_pages(panel)
                .is_some_and(|place| self.at_edges.over_pages[place].is_docked_when_in)
    }

    /// Shows a docked panel. One that is peeking stays where it is, and is docked there.
    pub(super) fn slide_docked_panel_in(&mut self, panel: EntryIndex, cx: &mut Context<Self>) {
        if self.tree.is_docked_on_screen(panel) {
            return;
        }
        self.at_edges.watchers.remove(&panel);
        if let Some(place) = self.find_over_pages(panel) {
            let share = self.at_edges.over_pages[place].slide.share_on_screen();
            let slide = Slide::start(share, true, &self.at_edges.feel, cx);
            let over_pages = &mut self.at_edges.over_pages[place];
            over_pages.slide = slide;
            over_pages.is_docked_when_in = true;
            over_pages.gives_keyboard_back = false;
        } else {
            let room = self.tree.ask_with_panel_shown(panel, make_room);
            let room = room.get(&panel).copied();
            let slide = Slide::start(0., true, &self.at_edges.feel, cx);
            match self.prepare_docked_slide(panel, room, slide, cx) {
                Some(over_pages) => self.at_edges.over_pages.push(PanelOverPages {
                    is_docked_when_in: true,
                    ..over_pages
                }),
                None => self.tree.show_panel(panel),
            }
        }
        self.dock_what_came_in();
    }

    /// Hides a panel, docked or peeking. Until the mouse has been elsewhere, it doesn't peek.
    pub(super) fn slide_panel_out(&mut self, panel: EntryIndex, cx: &mut Context<Self>) {
        if self.tree.is_docked_on_screen(panel) {
            let room = self.rooms.get(&panel).copied();
            self.tree.hide_panel(panel);
            let slide = Slide::start(1., false, &self.at_edges.feel, cx);
            if let Some(over_pages) = self.prepare_docked_slide(panel, room, slide, cx) {
                self.at_edges.over_pages.push(over_pages);
            }
        } else {
            // It may be in something hidden.
            self.tree.hide_panel(panel);
            self.slide_out_over_pages(panel, cx);
        }
        self.note_that_someone_hid(panel, cx);
    }

    /// For a panel that is hidden in the layout. `None` if it has to be there or gone at once,
    /// such as one that touches no edge.
    fn prepare_docked_slide(
        &self,
        panel: EntryIndex,
        room: Option<Room>,
        slide: Slide,
        cx: &mut Context<Self>,
    ) -> Option<PanelOverPages> {
        let edge = self.tree.find_edge_that_a_panel_touches(panel)?;
        let (row_or_column, entry_in_it) = self.tree.find_place_of_hidden_panel(panel)?;
        let goes_along_it = self.tree.entries[row_or_column].shows.axis() == Some(edge.axis());
        let has_a_length = self.tree.entries[entry_in_it].size.is_some()
            || self.drawn_lengths.borrow().contains_key(&entry_in_it);
        (goes_along_it && has_a_length && !slide.is_over()).then(|| PanelOverPages {
            entry: panel,
            edge,
            slide,
            docked_place: Some(DockedPlace {
                row_or_column,
                area: AreaInWindow::default(),
                room,
            }),
            is_docked_when_in: false,
            focus: cx.focus_handle(),
            gives_keyboard_back: !slide.comes_in,
            _when_keyboard_moves: None,
        })
    }

    /// Docks them where they are, also if a part is still missing.
    pub(super) fn dock_what_still_slides_in(&mut self) {
        let tree = &mut self.tree;
        self.at_edges.over_pages.retain(|panel| {
            if panel.is_docked_when_in {
                tree.show_panel(panel.entry);
            }
            !panel.is_docked_when_in
        });
    }

    fn dock_what_came_in(&mut self) {
        let tree = &mut self.tree;
        self.at_edges.over_pages.retain(|panel| {
            let is_docked_now = panel.is_docked_when_in && panel.slide.is_over();
            if is_docked_now {
                tree.show_panel(panel.entry);
            }
            !is_docked_now
        });
    }

    /// Moves everything that slides to where it is now, and asks for another frame if
    /// anything still moves.
    pub(super) fn follow_slides(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.at_edges.mouse.size_of_window = window.viewport_size();
        let now = cx.background_executor().now();
        for panel in &mut self.at_edges.over_pages {
            panel.slide.go_on(now, &self.at_edges.feel);
            if let Some(place) = &panel.docked_place {
                // Noted again when that is drawn.
                place.area.set(None);
            }
        }
        self.dock_what_came_in();
        let over_pages = &mut self.at_edges.over_pages;
        over_pages.retain(|panel| panel.slide.comes_in || !panel.slide.is_over());
        if over_pages.iter().any(|panel| !panel.slide.is_over()) {
            window.request_animation_frame();
        }
        if over_pages.iter().any(|panel| panel.gives_keyboard_back) {
            cx.defer_in(window, Self::give_keyboard_back);
        }
    }

    /// For a row or column: notes where it is, if a panel slides to or from its place there.
    pub(super) fn render_area_to_slide_in(&self, children: &[EntryIndex]) -> Option<Div> {
        let mut over_pages = self.at_edges.over_pages.iter();
        let places = over_pages
            .by_ref()
            .filter_map(|panel| panel.docked_place.as_ref());
        let areas: Vec<_> = places
            .filter(|place| self.tree.entries[place.row_or_column].shows.children() == children)
            .map(|place| place.area.clone())
            .collect();
        let note = canvas(
            move |bounds, _, _| areas.iter().for_each(|area| area.set(Some(bounds))),
            |_, _, _, _| {},
        );
        let note = note.size_full();
        self.is_any_panel_over_pages()
            .then(|| div().absolute().top_0().left_0().size_full().child(note))
    }

    fn give_keyboard_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut has_it = false;
        for peeking in &mut self.at_edges.over_pages {
            if std::mem::take(&mut peeking.gives_keyboard_back) {
                has_it |= peeking.focus.contains_focused(window, cx);
            }
        }
        if has_it {
            self.focus_page(window, cx);
        }
    }

    fn find_over_pages(&self, entry: EntryIndex) -> Option<usize> {
        let mut over_pages = self.at_edges.over_pages.iter();
        over_pages.position(|panel| panel.entry == entry)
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
            has_open_child: false,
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

    /// Call this when the answer for [`Self::ask_for_open_popovers_with`] is another one, and
    /// not in the middle of what changed it.
    pub fn popover_opened_or_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_at_mouse(window, cx);
    }

    /// Does what the rules say now, for every panel that can peek or does.
    pub(super) fn look_at_mouse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut panels = self.tree.find_hidden_panels_that_show_at_edges();
        for over_pages in &self.at_edges.over_pages {
            // What an action shows comes whatever the mouse does.
            if over_pages.is_docked_when_in {
                panels.retain(|(panel, _)| *panel != over_pages.entry);
            } else if over_pages.is_peeking()
                && !panels.iter().any(|(panel, _)| *panel == over_pages.entry)
            {
                panels.push((over_pages.entry, over_pages.edge));
            }
        }
        let watchers = &mut self.at_edges.watchers;
        watchers.retain(|watched, _| panels.iter().any(|(panel, _)| panel == watched));
        self.at_edges.mouse.size_of_window = window.viewport_size();
        self.at_edges.mouse.is_app_in_front = window.is_window_active();
        let now = cx.background_executor().now();
        let mouse = self.describe_mouse(now);
        let mut open_floating_panels = self.open_floating_panels.iter();
        let is_window_blocked = open_floating_panels.any(|open| open.blocks_window);
        let has_something_else_to_do = self.line_drag.is_some() || is_window_blocked;
        let mut next_look: Option<Instant> = None;
        let mut look_by = |time: Instant| {
            next_look = Some(next_look.map_or(time, |earlier| earlier.min(time)));
        };
        for (panel, edge) in panels {
            let peeking = self.find_over_pages(panel);
            let peeking = peeking.map(|place| &self.at_edges.over_pages[place]);
            let edge = peeking.map_or(edge, |peeking| peeking.edge);
            let length = self.find_length_at_edge(panel, edge);
            let at_edge = PanelAtEdge {
                edge,
                length,
                state: match peeking {
                    None => StateOfPanelAtEdge::Hidden,
                    Some(peeking) if peeking.slide.comes_in => StateOfPanelAtEdge::Open,
                    Some(peeking) => StateOfPanelAtEdge::SlidingOut {
                        length_now: length * peeking.slide.share_on_screen(),
                    },
                },
                is_kept_open: self.at_edges.pressed_in == Some(panel)
                    || peeking.is_some_and(|peeking| {
                        // Only while you type. A row or button can have the keyboard after a
                        // click, and what it opens is noticed below.
                        !peeking.gives_keyboard_back
                            && peeking.focus.contains_focused(window, cx)
                            && is_text_field_focused(window)
                    }),
                // Nothing behind a floating panel that blocks the window can be used, whoever
                // opened it.
                has_open_child: is_window_blocked || self.has_open_popover(panel, cx),
                must_wait: has_something_else_to_do
                    || self
                        .at_edges
                        .over_pages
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
                    self.let_panel_peek(panel, edge, window, cx);
                }
                WhatToDoWithPanelAtEdge::SlideOut => self.slide_out_over_pages(panel, cx),
                WhatToDoWithPanelAtEdge::Nothing => {}
            }
        }
        let must_follow_mouse = !mouse.is_inside_window && mouse.is_app_in_front;
        if must_follow_mouse && self.is_any_panel_over_pages() {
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

    fn has_open_popover(&self, panel: EntryIndex, cx: &App) -> bool {
        match (&self.tree.entries[panel].shows, &self.ask_for_open_popover) {
            (Shows::Mod(panel), Some(ask)) => ask(&panel.id, cx),
            _ => false,
        }
    }

    fn let_panel_peek(
        &mut self,
        panel: EntryIndex,
        edge: EdgeOfWindow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut over_pages = self.at_edges.over_pages.iter();
        // It may still be going.
        let place = over_pages.position(|other| other.entry == panel);
        let before = place.map(|place| self.at_edges.over_pages.remove(place));
        let share = before.as_ref().map(|panel| panel.slide.share_on_screen());
        let focus = before.map_or_else(|| cx.focus_handle(), |panel| panel.focus);
        // So that it goes when the keyboard does, also while the mouse is still.
        let when_keyboard_moves = [
            cx.on_focus_in(&focus, window, Self::look_at_mouse),
            cx.on_focus_out(&focus, window, |this, _, window, cx| {
                this.look_at_mouse(window, cx);
            }),
        ];
        self.at_edges.over_pages.push(PanelOverPages {
            entry: panel,
            edge,
            slide: Slide::start(share.unwrap_or(0.), true, &self.at_edges.feel, cx),
            docked_place: None,
            is_docked_when_in: false,
            focus,
            gives_keyboard_back: false,
            _when_keyboard_moves: Some(when_keyboard_moves),
        });
        cx.notify();
    }

    fn slide_out_over_pages(&mut self, panel: EntryIndex, cx: &mut Context<Self>) {
        let Some(place) = self.find_over_pages(panel) else {
            return;
        };
        let slide = self.at_edges.over_pages[place].slide;
        if !slide.comes_in {
            return;
        }
        let slide = Slide::start(slide.share_on_screen(), false, &self.at_edges.feel, cx);
        let over_pages = &mut self.at_edges.over_pages[place];
        over_pages.slide = slide;
        over_pages.is_docked_when_in = false;
        over_pages.gives_keyboard_back = true;
        cx.notify();
    }

    fn slide_every_peeking_panel_out(&mut self, cx: &mut Context<Self>) {
        let peeking = self.at_edges.over_pages.iter();
        let peeking = peeking.filter(|panel| panel.is_peeking());
        for panel in peeking.map(|panel| panel.entry).collect::<Vec<_>>() {
            self.slide_out_over_pages(panel, cx);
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
                            this.at_edges.pressed_in = this.find_peeking_panel_at(event.position);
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

    fn find_peeking_panel_at(&self, position: Point<Pixels>) -> Option<EntryIndex> {
        let mut peeking = self.at_edges.over_pages.iter();
        let is_here = |peeking: &&PanelOverPages| {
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
            distance < length * peeking.slide.share_on_screen()
        };
        Some(peeking.rfind(is_here)?.entry)
    }

    /// Goes over the page. A press there that no panel or box is in front of ends all peeking,
    /// and the page gets it too.
    pub(super) fn render_listener_over_page(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.is_any_panel_over_pages() {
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

    /// Each at its edge, and over everything that is docked.
    pub(super) fn render_panels_over_pages(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let line_color = self.theme.read(cx).colors().border;
        let feel = &self.at_edges.feel;
        let draw = |peeking: &PanelOverPages| {
            let PanelOverPages { entry, edge, .. } = *peeking;
            let length = self.find_length_at_edge(entry, edge);
            let share = peeking.slide.share_on_screen();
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
            let is_peeking = peeking.docked_place.is_none();
            let panel = panel
                .when(is_peeking, |panel| {
                    panel.debug_selector(|| "peeking panel".into())
                })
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
                .child(line.bg(line_color));
            match &peeking.docked_place {
                None => panel.into_any_element(),
                Some(place) => PlacedOverArea {
                    area: place.area.clone(),
                    strips_to_stay_beside: Vec::new(),
                    contents: div().relative().size_full().child(panel).into_any_element(),
                }
                .into_any_element(),
            }
        };
        self.at_edges.over_pages.iter().map(draw).collect()
    }

    /// Where they are drawn, for what should stay beside them.
    pub(super) fn find_strips_of_panels_over_pages(&self) -> Vec<StripAtEdge> {
        let over_pages = self.at_edges.over_pages.iter();
        let strips = over_pages.map(|panel| StripAtEdge {
            edge: panel.edge,
            length: self.find_length_at_edge(panel.entry, panel.edge),
            share_on_screen: panel.slide.share_on_screen(),
            area: match &panel.docked_place {
                Some(place) => place.area.clone(),
                None => AreaInWindow::default(),
            },
        });
        strips.collect()
    }

    /// Those in the corner with the buttons of the window.
    pub(super) fn find_rooms_of_panels_over_pages(&self) -> Vec<(EntryIndex, Room)> {
        let mut rooms = Vec::new();
        for panel in &self.at_edges.over_pages {
            let room = match &panel.docked_place {
                Some(place) => place.room,
                None => panel.edge.is_at_start().then(|| {
                    let length = self.find_length_at_edge(panel.entry, panel.edge);
                    let is_at_top = panel.edge == EdgeOfWindow::Top;
                    make_room_while_peeking(is_at_top.then_some(length))
                }),
            };
            rooms.extend(room.map(|room| (panel.entry, room)));
        }
        rooms
    }
}
