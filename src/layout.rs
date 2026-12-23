//! Decides where everything in the window sits, and draws it there. It knows
//! that a mod has a panel, but not what the mod is for. See docs/05-ui.md.
//!
//! It also has a temporary menu and shortcuts, only for testing the core. Mods
//! replace them in stage 7.

mod layout_file;

pub use layout_file::{ChosenLayout, Panel, choose_layout};

use crate::{
    browser::{self, Browser},
    causes::Cause,
    problem_list::{About, ProblemList},
    reactivity::when_something_changes,
    tabs::TabId,
};
use anyhow::Result;
use gpui::{
    Action, Along, AnyElement, AnyView, App, Axis, Context, CursorStyle, Div, Entity, KeyBinding,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, NativeView, Pixels, Point, Render,
    SharedString, Subscription, Window, actions, anchored, canvas, deferred, div, prelude::*, px,
    relative, rgb,
};
use gpui_base::input::{Escape, Input, InputEvent, InputState};
use layout_file::{EntryIndex, LayoutTree, Shows};
use std::{cell::RefCell, collections::HashMap, path::Path, path::PathBuf, rc::Rc};

/// How close to a line the pointer must be to drag it, on each side.
const REACH_OF_LINE: Pixels = px(3.);
/// Dragging leaves at least this much, unless the layout says otherwise, so that
/// nothing gets lost.
const USUAL_MIN: Pixels = px(40.);
/// Wide, so that the menu overlaps the page.
const MENU_WIDTH: Pixels = px(320.);
const START_URL: &str = "https://duckduckgo.com/";
const HELP: [&str; 6] = [
    "Cmd+T: new tab",
    "Cmd+W: close tab",
    "Ctrl+Tab, Ctrl+Shift+Tab: switch",
    "Cmd+[, Cmd+]: back, forward",
    "Cmd+R: reload",
    "Right-click a mod: this menu",
];

actions!(
    change_browse,
    [
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        Back,
        Forward,
        Reload
    ]
);

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("cmd-[", Back, None),
        KeyBinding::new("cmd-]", Forward, None),
        KeyBinding::new("cmd-r", Reload, None),
    ]);
    when_something_changes(|_, cx| cx.refresh_windows(), cx);
}

/// For [`Browser::new`]. Pages see keys first, so without this a page could keep
/// our shortcuts.
pub fn reserve_shortcuts(view: &NativeView) {
    view.reserve_action::<NewTab>();
    view.reserve_action::<CloseTab>();
    view.reserve_action::<NextTab>();
    view.reserve_action::<PreviousTab>();
    view.reserve_action::<Back>();
    view.reserve_action::<Forward>();
    view.reserve_action::<Reload>();
}

pub struct WindowLayout {
    browser: Entity<Browser>,
    /// Shown above whatever they are about.
    problems: Entity<ProblemList>,
    tree: LayoutTree,
    /// Where `tree` came from. `None` if no file could be used.
    file_in_use: Option<PathBuf>,
    /// By the ID of each mod's panel. Hidden panels have one too.
    mod_views: HashMap<String, AnyView>,
    /// How long each entry was when it was last drawn.
    drawn_lengths: Rc<RefCell<HashMap<EntryIndex, Pixels>>>,
    line_drag: Option<LineDrag>,
    menu: Option<OpenMenu>,
}

/// The line between two entries that are beside or above each other.
#[derive(Clone)]
struct Line {
    axis: Axis,
    before: EntryIndex,
    after: EntryIndex,
    /// Everything that takes up space in the same row or column.
    all: Vec<EntryIndex>,
}

/// Only the line moves during a drag. The entries are resized once, at the end,
/// because heavy pages can't keep up. See docs/research/two-page-test.md.
struct LineDrag {
    line: Line,
    started_at: Pixels,
    moved_by: Pixels,
}

struct OpenMenu {
    position: Point<Pixels>,
    field: Entity<InputState>,
    _submit: Subscription,
}

impl WindowLayout {
    /// Shows only the page until [`Self::set_layout`] is called.
    pub fn new(
        browser: Entity<Browser>,
        problems: Entity<ProblemList>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&problems, |_, _, cx| cx.notify()).detach();
        // A mod that had the keyboard may have gone. Without this, shortcuts
        // would stop working until the next click.
        cx.on_focus_lost(window, |this, window, cx| this.focus_page(window, cx))
            .detach();
        let mut this = Self {
            browser,
            problems,
            tree: LayoutTree::with_only_pages(),
            file_in_use: None,
            mod_views: HashMap::new(),
            drawn_lengths: Rc::default(),
            line_drag: None,
            menu: None,
        };
        // Nothing has had the keyboard yet, so it can't be lost either. Without this,
        // shortcuts wouldn't work in a window without tabs.
        this.focus_page(window, cx);
        this
    }

    /// Every panel of the layout on screen, including hidden ones.
    pub fn panels(&self) -> impl Iterator<Item = &Panel> {
        self.tree.panels()
    }

    /// The file that the layout on screen came from, if any could be used.
    pub fn file_in_use(&self) -> Option<&Path> {
        self.file_in_use.as_deref()
    }

    /// The panels of `layout` that need a view before it can be shown. The others
    /// are on screen already, with the same mod.
    pub fn panels_to_fill(&self, layout: &ChosenLayout) -> Vec<Panel> {
        let panels = layout.tree.panels();
        panels
            .filter(|panel| !self.panels().any(|shown| shown == *panel))
            .cloned()
            .collect()
    }

    /// Moves everything to where `layout` says. `new_views` has a view for each of
    /// [`Self::panels_to_fill`], by the panel's ID. Views that stay are only
    /// moved. Sizes changed by dragging go back to what the file says.
    pub fn set_layout(
        &mut self,
        layout: ChosenLayout,
        new_views: HashMap<String, AnyView>,
        cx: &mut Context<Self>,
    ) {
        self.tree = layout.tree;
        self.file_in_use = layout.file;
        self.mod_views.extend(new_views);
        let tree = &self.tree;
        self.mod_views
            .retain(|id, _| tree.panels().any(|panel| panel.id == *id));
        self.drawn_lengths.borrow_mut().clear();
        self.line_drag = None;
        cx.notify();
    }

    fn open_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.update(cx, |browser, cx| {
            let new_tab = browser::NewTab::with_url(START_URL);
            report(browser.open(new_tab, Cause::browser(), window, cx));
        });
    }

    /// Shows the tab `step` places after this one, in the order they opened.
    fn switch_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.update(cx, |browser, cx| {
            let tabs = browser.read_tab_store().tabs();
            let shown = browser.read_tab_store().shown();
            let Some(index) = tabs.iter().position(|tab| Some(tab.id) == shown) else {
                return;
            };
            let next = (index as isize + step).rem_euclid(tabs.len() as isize);
            let next = tabs[next as usize].id;
            browser.show(next, true, Cause::browser(), window, cx);
        });
    }

    /// Handles a shortcut that acts on the tab that is showing.
    fn on_shown_tab<A: Action>(
        cx: &mut Context<Self>,
        act: impl Fn(&mut Browser, TabId, &mut Window, &mut Context<Browser>) + 'static,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.close_menu(window, cx);
            this.browser.update(cx, |browser, cx| {
                if let Some(tab) = browser.read_tab_store().shown() {
                    act(browser, tab, window, cx);
                }
            });
        })
    }

    fn open_menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Address, then Enter"));
        field.update(cx, |field, cx| field.focus(window, cx));
        let submit = cx.subscribe_in(&field, window, |this, field, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let address = field.read(cx).value().to_string();
                this.close_menu(window, cx);
                this.go_to(&address, window, cx);
            }
        });
        self.menu = Some(OpenMenu {
            position: event.position,
            field,
            _submit: submit,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_none() {
            return;
        }
        self.focus_page(window, cx);
        cx.notify();
    }

    /// Gives the keyboard to the page.
    fn focus_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self
            .browser
            .update(cx, |browser, cx| browser.focus_handle(cx));
        window.focus(&focus, cx);
    }

    fn go_to(&mut self, address: &str, window: &mut Window, cx: &mut Context<Self>) {
        let address = address.trim();
        if address.is_empty() {
            return;
        }
        let url = if address.contains("://") {
            address.to_string()
        } else {
            format!("https://{address}")
        };
        self.browser.update(cx, |browser, cx| {
            if let Some(tab) = browser.read_tab_store().shown() {
                report(browser.navigate(tab, &url, window, cx));
            }
        });
    }

    fn render_menu(&self, menu: &OpenMenu, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let content = div()
            .id("menu")
            .debug_selector(|| "menu".into())
            // Without this, clicks on the menu would also reach the page.
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_menu(window, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.close_menu(window, cx)))
            .w(MENU_WIDTH)
            .p_2()
            .rounded_lg()
            .border_1()
            .border_color(rgb(0xd4d4d8))
            .bg(rgb(0xffffff))
            .shadow_lg()
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(0xa1a1aa))
                    .child(Input::new(&menu.field)),
            )
            .child(
                div()
                    .px_2()
                    .pt_2()
                    .text_xs()
                    .text_color(rgb(0x71717a))
                    .children(HELP),
            );
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(8.))
                .child(content),
        )
    }

    fn start_dragging_line(&mut self, line: Line, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        self.line_drag = Some(LineDrag {
            started_at: pointer.along(line.axis),
            moved_by: px(0.),
            line,
        });
        cx.notify();
    }

    fn move_line(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &self.line_drag else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            // We missed the release, so we can't tell where it was.
            self.line_drag = None;
            cx.notify();
            return;
        }
        let moved_by = event.position.along(drag.line.axis) - drag.started_at;
        let moved_by = self.limit_movement(&drag.line, moved_by);
        if let Some(drag) = &mut self.line_drag
            && drag.moved_by != moved_by
        {
            drag.moved_by = moved_by;
            cx.notify();
        }
    }

    fn stop_dragging_line(&mut self, cx: &mut Context<Self>) {
        if let Some(LineDrag { line, moved_by, .. }) = self.line_drag.take() {
            if moved_by != px(0.) {
                self.resize_beside_line(&line, moved_by);
            }
            cx.notify();
        }
    }

    /// Keeps the entries on both sides of a line within their limits.
    fn limit_movement(&self, line: &Line, moved_by: Pixels) -> Pixels {
        let (can_shrink_before, can_grow_before) = self.room_to_resize(line.before);
        let (can_shrink_after, can_grow_after) = self.room_to_resize(line.after);
        moved_by
            .max(-can_shrink_before.min(can_grow_after))
            .min(can_grow_before.min(can_shrink_after))
    }

    /// How much shorter and how much longer an entry can become.
    fn room_to_resize(&self, index: EntryIndex) -> (Pixels, Pixels) {
        let entry = &self.tree.entries[index];
        let length = self.drawn_length(index);
        let min = entry.min.unwrap_or(USUAL_MIN);
        let max = entry.max.unwrap_or(Pixels::MAX);
        ((length - min).max(px(0.)), (max - length).max(px(0.)))
    }

    fn drawn_length(&self, index: EntryIndex) -> Pixels {
        let lengths = self.drawn_lengths.borrow();
        lengths.get(&index).copied().unwrap_or_default()
    }

    /// Only the two entries beside the line change.
    fn resize_beside_line(&mut self, line: &Line, moved_by: Pixels) {
        for &index in &line.all {
            let drawn_length = self.drawn_length(index);
            let (length, is_beside_line) = if index == line.before {
                (drawn_length + moved_by, true)
            } else if index == line.after {
                (drawn_length - moved_by, true)
            } else {
                (drawn_length, false)
            };
            let entry = &mut self.tree.entries[index];
            match &mut entry.size {
                Some(size) if is_beside_line => *size = length,
                Some(_) => {}
                // Sharing by length keeps the others exactly as they were.
                None => entry.share = f32::from(length).max(1.),
            }
        }
    }

    fn render_entry(&self, index: EntryIndex, cx: &mut Context<Self>) -> AnyElement {
        match &self.tree.entries[index].shows {
            Shows::Split { axis, children } => {
                self.render_split(*axis, children, cx).into_any_element()
            }
            Shows::Mod(panel) => div()
                .size_full()
                .flex()
                .flex_col()
                .debug_selector(|| format!("panel {}", panel.id))
                .bg(rgb(0xf4f4f5))
                .on_mouse_down(MouseButton::Right, cx.listener(Self::open_menu))
                .children(self.render_problems(&About::Panel(panel.id.clone()), "mod-problems", cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .children(self.mod_views.get(&panel.id).cloned()),
                )
                .into_any_element(),
            Shows::Pages => self.render_pages(cx).into_any_element(),
        }
    }

    fn render_split(
        &self,
        axis: Axis,
        children: &[EntryIndex],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let visible = self.tree.visible_among(children);
        let entries = &self.tree.entries;
        // If every size is fixed, the last entry takes what is left.
        let all_have_sizes = visible.iter().all(|&index| entries[index].size.is_some());
        let mut children = Vec::new();
        for (position, &index) in visible.iter().enumerate() {
            let entry = &entries[index];
            let is_last = position + 1 == visible.len();
            let share = match entry.size {
                None => entry.share,
                Some(_) if all_have_sizes && is_last => 1.,
                Some(_) => 0.,
            };
            let min = entry.min.unwrap_or_default();
            let child = div()
                .relative()
                .flex_grow(share)
                .flex_shrink(1.)
                .flex_basis(entry.size.unwrap_or_default())
                .map(|child| match axis {
                    Axis::Horizontal => child.h_full().min_w(min),
                    Axis::Vertical => child.w_full().min_h(min),
                })
                .when_some(entry.max, |child, max| match axis {
                    Axis::Horizontal => child.max_w(max),
                    Axis::Vertical => child.max_h(max),
                })
                .child(
                    div()
                        .size_full()
                        .overflow_hidden()
                        .child(self.render_entry(index, cx)),
                );
            let line = position.checked_sub(1).map(|before| Line {
                axis,
                before: visible[before],
                after: index,
                all: visible.clone(),
            });
            // In the later entry, so that it is drawn over both.
            children.push(child.children(line.map(|line| self.render_line(line, cx))));
        }
        let drawn_lengths = self.drawn_lengths.clone();
        div()
            .size_full()
            .flex()
            .when(axis == Axis::Vertical, |split| split.flex_col())
            .children(children)
            .on_children_prepainted(move |bounds, _, _| {
                let lengths = bounds.iter().map(|bounds| bounds.size.along(axis));
                let lengths = visible.iter().copied().zip(lengths);
                drawn_lengths.borrow_mut().extend(lengths);
            })
    }

    fn render_line(&self, line: Line, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let entries = &self.tree.entries;
        let can_drag = entries[line.before].resizable && entries[line.after].resizable;
        let axis = line.axis;
        let is_this_line = |drag: &&LineDrag| drag.line.after == line.after;
        let drag = self.line_drag.as_ref().filter(is_this_line);
        let name = format!("line {}", line.after);
        div()
            .absolute()
            .size_full()
            .top_0()
            .left_0()
            .child(place_along(axis, px(0.), px(1.)).bg(rgb(0xd4d4d8)))
            .children(drag.map(|drag| {
                place_along(axis, drag.moved_by - px(1.), px(3.))
                    .debug_selector(|| "dragged line".into())
                    .bg(rgb(0x3b82f6))
            }))
            .when(can_drag, |area| {
                area.child(
                    place_along(axis, -REACH_OF_LINE, REACH_OF_LINE * 2.)
                        .id(SharedString::from(name))
                        // Without this, the page would get the press.
                        .occlude()
                        .cursor(resize_cursor(axis))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.start_dragging_line(line.clone(), event.position, cx);
                            }),
                        ),
                )
            })
    }

    /// Follows a drag wherever the pointer goes. Listeners on an element miss a
    /// release over a page.
    fn render_drag_listeners(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let layout = cx.weak_entity();
        let listeners = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let for_moves = layout.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        for_moves
                            .update(cx, |this, cx| this.move_line(event, cx))
                            .ok();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() && event.button == MouseButton::Left {
                        layout
                            .update(cx, |this, cx| this.stop_dragging_line(cx))
                            .ok();
                    }
                });
            },
        );
        // Over everything, so that nothing else reacts to the pointer meanwhile.
        let shield = self.line_drag.as_ref().map(|drag| {
            let shield = div().absolute().top_0().left_0().size_full().occlude();
            deferred(shield.cursor(resize_cursor(drag.line.axis)))
        });
        div().absolute().child(listeners).children(shield)
    }

    fn render_pages(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let browser = self.browser.read(cx);
        div()
            .size_full()
            .debug_selector(|| "pages".into())
            .map(|area| match browser.shown_view() {
                Some(page) => area.child(page),
                None => area
                    .track_focus(browser.empty_focus())
                    .p_4()
                    .child("No tab open"),
            })
    }

    /// At most half as high as what it is in, so that a mod which still works can
    /// be used. But there is always room for one line, also in a thin bar.
    fn render_problems(
        &self,
        about: &About,
        name: &'static str,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let text = self.problems.read(cx).text_about(about)?;
        Some(render_problem_text(text, name))
    }
}

fn render_problem_text(text: String, name: &'static str) -> gpui::Stateful<Div> {
    div()
        .id(name)
        .debug_selector(|| name.into())
        .flex_none()
        .max_h(relative(0.5))
        .min_h(px(24.))
        .overflow_y_scroll()
        .px_2()
        .py_0p5()
        .text_xs()
        .text_color(rgb(0x991b1b))
        .bg(rgb(0xfee2e2))
        .child(SharedString::from(text))
}

/// A strip across a row or column, this far from where its parent starts.
fn place_along(axis: Axis, start: Pixels, length: Pixels) -> Div {
    let strip = div().absolute();
    match axis {
        Axis::Horizontal => strip.top_0().h_full().left(start).w(length),
        Axis::Vertical => strip.left_0().w_full().top(start).h(length),
    }
}

fn resize_cursor(axis: Axis) -> CursorStyle {
    match axis {
        Axis::Horizontal => CursorStyle::ResizeColumn,
        Axis::Vertical => CursorStyle::ResizeRow,
    }
}

impl Render for WindowLayout {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.as_ref().map(|menu| self.render_menu(menu, cx));
        let entry = self.render_entry(self.tree.root, cx);
        let drag_listeners = self.render_drag_listeners(cx);
        let problems = self.problems.read(cx);
        let notice = problems.notice().map(str::to_string);
        let frozen = problems.text_about_frozen_data_mods();
        // Shortcuts go to whatever has the keyboard. Without an area for pages,
        // the page that has it isn't drawn, so the window takes its place.
        let focus_without_pages = (!self.tree.shows_pages()).then(|| {
            self.browser
                .update(cx, |browser, cx| browser.focus_handle(cx))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_sm()
            .text_color(rgb(0x18181b))
            .when_some(focus_without_pages, |area, focus| area.track_focus(&focus))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| {
                this.close_menu(window, cx);
                this.open_tab(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.close_menu(window, cx);
                this.switch_tab(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
                this.close_menu(window, cx);
                this.switch_tab(-1, window, cx);
            }))
            .on_action(Self::on_shown_tab::<CloseTab>(
                cx,
                |browser, tab, window, cx| browser.close(tab, Cause::browser(), window, cx),
            ))
            .on_action(Self::on_shown_tab::<Back>(cx, |browser, tab, _, _| {
                browser.back(tab)
            }))
            .on_action(Self::on_shown_tab::<Forward>(cx, |browser, tab, _, _| {
                browser.forward(tab)
            }))
            .on_action(Self::on_shown_tab::<Reload>(
                cx,
                |browser, tab, window, cx| report(browser.reload(tab, window, cx)),
            ))
            .children(notice.map(|notice| {
                render_problem_text(notice, "notice")
                    .text_color(rgb(0x1e3a8a))
                    .bg(rgb(0xdbeafe))
            }))
            .children(self.render_problems(&About::Storage, "storage-problems", cx))
            .children(self.render_problems(&About::Layout, "layout-problems", cx))
            .children(frozen.map(|text| render_problem_text(text, "data-mod-problems")))
            .child(div().flex_1().min_h_0().w_full().child(entry))
            .child(drag_listeners)
            .children(menu)
    }
}

fn report(result: Result<()>) {
    if let Err(error) = result {
        eprintln!("{error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{browser::PageEvent, fake_web_engine::FakeWeb, mod_finder::LayoutFile};
    use gpui::{Bounds, Focusable, Modifiers, TestAppContext, VisualTestContext, point};

    const PANEL_AND_PAGES: &str =
        r#"{ "row": [{ "mod": "panel", "size": 240 }, { "pages": true }] }"#;

    const IN_PANEL: Point<Pixels> = point(px(100.), px(100.));
    const ON_PAGE: Point<Pixels> = point(px(700.), px(400.));

    fn open(cx: &mut TestAppContext) -> (Entity<WindowLayout>, FakeWeb, &mut VisualTestContext) {
        open_with_layout(PANEL_AND_PAGES, cx)
    }

    fn understand(layout: &str) -> ChosenLayout {
        let layout = choose_layout(vec![LayoutFile {
            path: "layout.json".into(),
            text: Ok(layout.into()),
        }]);
        assert!(layout.errors.is_empty(), "{:?}", layout.errors);
        layout
    }

    fn open_with_layout<'a>(
        layout: &str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<WindowLayout>, FakeWeb, &'a mut VisualTestContext) {
        let layout = understand(layout);
        cx.update(|cx| {
            gpui_shell::init(cx);
            init(cx);
        });
        let (web, events) = FakeWeb::new();
        let engine = Box::new(web.clone());
        let (view, cx) = cx.add_window_view(|window, cx| {
            let browser = cx.new(|cx| Browser::new(engine, events, reserve_shortcuts, window, cx));
            let problems = cx.new(|_| ProblemList::new(|_| {}));
            let mut view = WindowLayout::new(browser, problems, window, cx);
            show_layout(&mut view, layout, cx);
            view.open_tab(window, cx);
            view
        });
        cx.run_until_parked();
        (view, web, cx)
    }

    /// Returns how many panels needed a new view.
    fn show_layout(
        view: &mut WindowLayout,
        layout: ChosenLayout,
        cx: &mut Context<WindowLayout>,
    ) -> usize {
        let panels = view.panels_to_fill(&layout);
        let views = panels
            .iter()
            .map(|panel| (panel.id.clone(), cx.new(|_| RedrawCounter(0)).into()))
            .collect();
        view.set_layout(layout, views, cx);
        panels.len()
    }

    fn tab_ids(view: &Entity<WindowLayout>, cx: &mut VisualTestContext) -> Vec<TabId> {
        view.read_with(cx, |view, cx| {
            let tabs = view.browser.read(cx).read_tab_store().tabs();
            tabs.iter().map(|tab| tab.id).collect()
        })
    }

    fn shown(view: &Entity<WindowLayout>, cx: &mut VisualTestContext) -> Option<TabId> {
        view.read_with(cx, |view, cx| {
            view.browser.read(cx).read_tab_store().shown()
        })
    }

    fn right_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    }

    fn menu_is_open(view: &Entity<WindowLayout>, cx: &mut VisualTestContext) -> bool {
        view.read_with(cx, |view, _| view.menu.is_some())
    }

    fn page_is_focused(view: &Entity<WindowLayout>, cx: &mut VisualTestContext) -> bool {
        view.update_in(cx, |view, window, cx| {
            let page = view.browser.read(cx).shown_view();
            page.is_some_and(|page| page.focus_handle(cx).is_focused(window))
        })
    }

    /// Draws nothing, but counts how often it is asked to.
    struct RedrawCounter(usize);

    impl Render for RedrawCounter {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0 += 1;
            div()
        }
    }

    #[gpui::test]
    fn clicking_the_menu_over_the_page_keeps_it_open(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        right_click(IN_PANEL, cx);
        let menu = cx.debug_bounds("menu").unwrap();
        assert!(
            menu.right() > bounds_of("panel panel", cx).right(),
            "the menu should overlap the page"
        );

        cx.simulate_click(
            point(menu.right() - px(10.), menu.center().y),
            Modifiers::default(),
        );
        assert!(menu_is_open(&view, cx));
    }

    #[gpui::test]
    fn typing_goes_to_the_menu_then_back_to_the_page(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        assert!(page_is_focused(&view, cx));

        // Opening the menu again while it is open must not lose the page.
        right_click(IN_PANEL, cx);
        right_click(point(px(20.), px(400.)), cx);
        assert!(!page_is_focused(&view, cx));
        cx.simulate_input("hello");
        view.read_with(cx, |view, cx| {
            let menu = view.menu.as_ref().unwrap();
            assert_eq!(menu.field.read(cx).value(), "hello");
        });

        cx.simulate_keystrokes("escape");
        assert!(!menu_is_open(&view, cx));
        assert!(page_is_focused(&view, cx));
    }

    #[gpui::test]
    fn clicking_outside_closes_the_menu(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        for outside in [ON_PAGE, point(px(20.), px(400.))] {
            right_click(IN_PANEL, cx);
            assert!(menu_is_open(&view, cx));
            cx.simulate_click(outside, Modifiers::default());
            assert!(!menu_is_open(&view, cx));
            assert!(page_is_focused(&view, cx));
        }
    }

    #[gpui::test]
    fn an_address_typed_in_the_menu_loads_in_the_shown_tab(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        right_click(IN_PANEL, cx);
        cx.simulate_input("apple.com");
        cx.simulate_keystrokes("enter");
        assert!(!menu_is_open(&view, cx));
        let tab = shown(&view, cx).unwrap();
        assert_eq!(web.calls(tab).last().unwrap(), "load https://apple.com");
    }

    #[gpui::test]
    fn switching_tabs_keeps_every_page_and_loads_nothing(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        cx.simulate_keystrokes("cmd-t cmd-t");
        let tabs = tab_ids(&view, cx);
        assert_eq!(tabs.len(), 3);
        assert_eq!(shown(&view, cx), Some(tabs[2]));

        for (keys, expected) in [
            ("ctrl-tab", tabs[0]),
            ("ctrl-tab", tabs[1]),
            ("ctrl-shift-tab", tabs[0]),
            ("ctrl-shift-tab", tabs[2]),
        ] {
            cx.simulate_keystrokes(keys);
            assert_eq!(shown(&view, cx), Some(expected));
            assert!(page_is_focused(&view, cx));
        }
        for tab in tabs {
            assert_eq!(web.calls(tab), [format!("load {START_URL}")]);
        }
    }

    #[gpui::test]
    fn closing_a_tab_shows_the_most_recently_viewed_one(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        cx.simulate_keystrokes("cmd-t cmd-t");
        let tabs = tab_ids(&view, cx);
        cx.simulate_keystrokes("ctrl-tab"); // Viewed in the order 1, 2, 3, 1.

        cx.simulate_keystrokes("cmd-w");
        assert_eq!(shown(&view, cx), Some(tabs[2]));
        assert!(page_is_focused(&view, cx));
        assert!(!web.is_open(tabs[0]));
    }

    #[gpui::test]
    fn shortcuts_still_work_after_the_last_tab_closes(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        cx.simulate_keystrokes("cmd-w");
        assert_eq!(shown(&view, cx), None);
        assert!(!web.is_open(tab));

        // With nothing open, these do nothing.
        cx.simulate_keystrokes("cmd-w cmd-r ctrl-tab");
        cx.simulate_keystrokes("cmd-t");
        assert_eq!(tab_ids(&view, cx).len(), 1);
        assert!(page_is_focused(&view, cx));
    }

    #[gpui::test]
    fn shortcuts_reach_the_shown_page_even_from_the_menu(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        cx.simulate_keystrokes("cmd-[ cmd-]");
        right_click(IN_PANEL, cx);
        cx.simulate_keystrokes("cmd-r");
        assert!(!menu_is_open(&view, cx));
        assert_eq!(web.calls(tab)[1..], ["back", "forward", "reload"]);
    }

    #[gpui::test]
    fn a_new_window_opens_as_a_tab_and_can_close_itself(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let opener = shown(&view, cx);
        let tab = TabId::new();
        let opened = PageEvent::Opened {
            tab,
            opener: opener.unwrap(),
            url: "https://example.com/".into(),
            page: web.page(tab),
        };
        web.send(opened, cx);
        assert_eq!(shown(&view, cx), Some(tab));
        // WebKit loads the address itself, so loading it here would be twice.
        assert!(web.calls(tab).is_empty());

        web.send(PageEvent::Closed(tab), cx);
        assert_eq!(shown(&view, cx), opener);
    }

    #[gpui::test]
    fn only_a_real_change_redraws(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        // Any change redraws every window, so another one can do the counting.
        let counter = cx.add_window(|_, _| RedrawCounter(0));
        cx.run_until_parked();
        let redraws =
            |cx: &mut VisualTestContext| counter.read_with(cx, |counter, _| counter.0).unwrap();

        let before = redraws(cx);
        web.set_title(tab, "Title", cx);
        assert_eq!(redraws(cx), before + 1);
        web.set_title(tab, "Title", cx);
        assert_eq!(redraws(cx), before + 1);
    }

    fn bounds_of(name: &'static str, cx: &mut VisualTestContext) -> Bounds<Pixels> {
        cx.debug_bounds(name)
            .unwrap_or_else(|| panic!("{name} is not on screen"))
    }

    fn width_of(name: &'static str, cx: &mut VisualTestContext) -> f32 {
        bounds_of(name, cx).size.width.into()
    }

    fn height_of(name: &'static str, cx: &mut VisualTestContext) -> f32 {
        bounds_of(name, cx).size.height.into()
    }

    /// Where to press to drag the left or top edge of something.
    fn edge_of(name: &'static str, axis: Axis, cx: &mut VisualTestContext) -> Point<Pixels> {
        let bounds = bounds_of(name, cx);
        match axis {
            Axis::Horizontal => point(bounds.left(), bounds.center().y),
            Axis::Vertical => point(bounds.center().x, bounds.top()),
        }
    }

    fn press(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    }

    fn move_to(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
    }

    fn release(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    }

    fn drag(from: Point<Pixels>, by: Point<Pixels>, cx: &mut VisualTestContext) {
        press(from, cx);
        move_to(from + by, cx);
        release(from + by, cx);
    }

    #[gpui::test]
    fn only_the_line_moves_until_you_let_go(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let before = bounds_of("pages", cx);
        let edge = edge_of("pages", Axis::Horizontal, cx);
        press(edge, cx);
        // Over the page, then back over the panel.
        for x in [100., 300., -50.] {
            move_to(edge + point(px(x), px(20.)), cx);
            let line = bounds_of("dragged line", cx);
            assert_eq!(line.center().x, edge.x + px(x + 0.5));
            assert_eq!(bounds_of("pages", cx), before);
        }
        move_to(ON_PAGE, cx);
        release(ON_PAGE, cx);
        assert!(cx.debug_bounds("dragged line").is_none());
        assert_eq!(bounds_of("pages", cx).left(), ON_PAGE.x);
        assert_eq!(bounds_of("pages", cx).right(), before.right());
        assert_eq!(bounds_of("panel panel", cx).right(), ON_PAGE.x);
        assert!(page_is_focused(&view, cx));

        // Moving on without the button changes nothing.
        cx.simulate_mouse_move(IN_PANEL, None, Modifiers::default());
        assert_eq!(bounds_of("pages", cx).left(), ON_PAGE.x);
    }

    #[gpui::test]
    fn a_drag_whose_release_was_missed_changes_nothing(cx: &mut TestAppContext) {
        let (_, _, cx) = open(cx);
        let edge = edge_of("pages", Axis::Horizontal, cx);
        press(edge, cx);
        move_to(ON_PAGE, cx);
        cx.simulate_mouse_move(IN_PANEL, None, Modifiers::default());
        assert!(cx.debug_bounds("dragged line").is_none());
        release(IN_PANEL, cx);
        assert_eq!(width_of("panel panel", cx), 240.);
    }

    #[gpui::test]
    fn dragging_stops_at_the_limits(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "panel", "size": 240, "min": 100, "max": 300 },
            { "pages": true },
            { "mod": "other", "size": 100 }
        ] }"#;
        let (_, _, cx) = open_with_layout(layout, cx);
        for (by, expected) in [(-500., 100.), (500., 300.)] {
            let edge = edge_of("pages", Axis::Horizontal, cx);
            drag(edge, point(px(by), px(0.)), cx);
            assert_eq!(width_of("panel panel", cx), expected);
        }
        // Neither side of this line says how small it can get.
        for by in [5000., -5000.] {
            let edge = edge_of("panel other", Axis::Horizontal, cx);
            drag(edge, point(px(by), px(0.)), cx);
            let name = if by > 0. { "panel other" } else { "pages" };
            assert_eq!(width_of(name, cx), f32::from(USUAL_MIN));
        }
    }

    #[gpui::test]
    fn only_the_two_beside_the_line_are_resized(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "first", "size": 200 },
            { "mod": "second" },
            { "pages": true },
            { "mod": "last" }
        ] }"#;
        let (_, _, cx) = open_with_layout(layout, cx);
        let names = ["panel first", "panel second", "pages", "panel last"];
        let mut expected = names.map(|name| width_of(name, cx));
        for (line, by) in [(1, 30.), (2, -40.), (3, 50.), (1, -60.)] {
            let edge = edge_of(names[line], Axis::Horizontal, cx);
            drag(edge, point(px(by), px(0.)), cx);
            expected[line - 1] += by;
            expected[line] -= by;
            for (name, expected) in names.iter().zip(expected) {
                let width = width_of(name, cx);
                assert!(
                    (width - expected).abs() <= 1.,
                    "{name}: {width}, {expected}"
                );
            }
        }
    }

    #[gpui::test]
    fn rows_and_columns_go_inside_each_other(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "side", "size": 200 },
            { "column": [
                { "mod": "top", "size": 40, "resizable": false },
                { "pages": true },
                { "mod": "bottom", "size": 100 }
            ] }
        ] }"#;
        let (_, _, cx) = open_with_layout(layout, cx);
        let [side, top, pages, bottom] =
            ["panel side", "panel top", "pages", "panel bottom"].map(|name| bounds_of(name, cx));
        assert_eq!(side.size.width, px(200.));
        assert_eq!(top.size.height, px(40.));
        assert_eq!(bottom.size.height, px(100.));
        for area in [top, pages, bottom] {
            assert_eq!((area.left(), area.right()), (side.right(), pages.right()));
        }
        assert_eq!((top.bottom(), pages.bottom()), (pages.top(), bottom.top()));
        assert_eq!(side.size.height, bottom.bottom() - top.top());

        // The top one isn't resizable, so its line doesn't move.
        drag(
            edge_of("pages", Axis::Vertical, cx),
            point(px(0.), px(50.)),
            cx,
        );
        assert_eq!(height_of("panel top", cx), 40.);
        drag(
            edge_of("panel bottom", Axis::Vertical, cx),
            point(px(0.), px(-50.)),
            cx,
        );
        assert_eq!(height_of("panel bottom", cx), 150.);
        assert_eq!(height_of("panel top", cx), 40.);
        // The outer line still works beside a column.
        let outer_edge = point(side.right(), pages.center().y);
        drag(outer_edge, point(px(25.), px(0.)), cx);
        assert_eq!(width_of("panel side", cx), 225.);
    }

    #[gpui::test]
    fn the_last_one_fills_the_space_when_every_size_is_fixed(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [{ "mod": "a", "size": 100 }, { "pages": true, "size": 100 }] }"#;
        let (_, _, cx) = open_with_layout(layout, cx);
        assert_eq!(width_of("panel a", cx), 100.);
        assert!(width_of("pages", cx) > 500.);
    }

    #[gpui::test]
    fn a_hidden_panel_takes_no_space(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "hidden", "size": 100, "hidden": true },
            { "mod": "panel", "size": 240 },
            { "pages": true }
        ] }"#;
        let (view, _, cx) = open_with_layout(layout, cx);
        assert!(cx.debug_bounds("panel hidden").is_none());
        assert_eq!(bounds_of("panel panel", cx).left(), px(0.));
        // But its mod is kept.
        assert!(view.read_with(cx, |view, _| view.mod_views.contains_key("hidden")));
    }

    #[gpui::test]
    fn a_new_layout_keeps_the_views_that_stay(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let edge = edge_of("pages", Axis::Horizontal, cx);
        drag(edge, point(px(50.), px(0.)), cx);
        assert_eq!(width_of("panel panel", cx), 290.);
        let view_of = |id: &str, cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| view.mod_views.get(id).map(AnyView::entity_id))
        };
        let panel = view_of("panel", cx);

        let moved = r#"{ "row": [
            { "pages": true },
            { "column": [{ "mod": "other" }, { "mod": "panel", "size": 100 }], "size": 200 }
        ] }"#;
        let change_to = |layout: &str, cx: &mut VisualTestContext| {
            let layout = understand(layout);
            let filled = view.update(cx, |view, cx| show_layout(view, layout, cx));
            cx.run_until_parked();
            filled
        };
        // Not even in the middle of a drag.
        press(edge + point(px(50.), px(0.)), cx);
        assert_eq!(change_to(moved, cx), 1);
        assert!(cx.debug_bounds("dragged line").is_none());
        assert_eq!(bounds_of("pages", cx).left(), px(0.));
        assert_eq!(
            bounds_of("panel panel", cx).left(),
            bounds_of("pages", cx).right()
        );
        assert_eq!(height_of("panel panel", cx), 100.);
        assert_eq!(view_of("panel", cx), panel);
        assert!(page_is_focused(&view, cx));

        // The same panel with another mod is a new view. What was dragged is
        // forgotten.
        let other_mod =
            r#"{ "row": [{ "mod": "new", "id": "panel", "size": 240 }, { "pages": true }] }"#;
        assert_eq!(change_to(other_mod, cx), 1);
        assert_ne!(view_of("panel", cx), panel);
        assert_eq!(view_of("other", cx), None);
        assert_eq!(width_of("panel panel", cx), 240.);
    }

    #[gpui::test]
    fn shortcuts_work_when_the_layout_has_no_pages(cx: &mut TestAppContext) {
        for layout in [
            r#"{ "mod": "panel" }"#,
            r#"{ "row": [{ "mod": "panel" }, { "pages": true, "hidden": true }] }"#,
        ] {
            let mut cx = cx.new_app();
            let (view, _, cx) = open_with_layout(layout, &mut cx);
            assert!(cx.debug_bounds("pages").is_none());
            cx.simulate_keystrokes("cmd-t");
            assert_eq!(tab_ids(&view, cx).len(), 2);
            right_click(IN_PANEL, cx);
            assert!(menu_is_open(&view, cx));
            cx.simulate_keystrokes("escape cmd-w cmd-w cmd-t");
            assert_eq!(tab_ids(&view, cx).len(), 1);
        }
    }
}
