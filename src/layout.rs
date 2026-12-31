//! Decides where everything in the window sits, and draws it there. It knows
//! that a mod has a panel, but not what the mod is for. See plans/05-ui.md.

mod copy_error_for_agent_button;
mod layout_file;
mod mouse_at_edges;
mod panels_at_edges;
mod place_over_pages;
mod strip_that_moves_window;
mod system_traffic_light_buttons;
mod where_mouse_is;

pub use layout_file::{
    ChosenLayout, DockedEntryToFind, EdgeOfWindow, MenuItem, MenuItems, Panel, WhatIsBeside,
    choose_layout,
};

/// Where a panel is. A docked one has what is beside it at each edge: `None` at the edge of the
/// window.
#[derive(Clone, Debug, PartialEq)]
pub enum PositionOfPanel {
    Docked {
        left: Option<WhatIsBeside>,
        right: Option<WhatIsBeside>,
        top: Option<WhatIsBeside>,
        bottom: Option<WhatIsBeside>,
        can_drag: EdgesThatCanBeDragged,
    },
    Floating,
    InTab,
}

/// Whether each edge of a docked panel is on a line that the user can drag, as on screen. A mod
/// can then make its own part of the panel a handle for it, with
/// [`WindowLayout::start_dragging_edge_of_panel`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EdgesThatCanBeDragged {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}
pub use strip_that_moves_window::render_strip_that_moves_window;
pub use system_traffic_light_buttons::describe_title_bar;

use crate::{
    browser::Browser,
    installed_mods::InstalledMods,
    problem_list::{About, ProblemList},
    reactivity::{Key, publish, when_something_changes},
    styled_components_for_mods::{draw_floating_panel, is_text_field_focused},
    tabs::{ShownInTab, TabId},
    theme::{Theme, size_of_one_rem},
};
use copy_error_for_agent_button::CopyErrorForAgentButton;
use gpui::{
    Along, AnyElement, AnyView, App, Axis, Bounds, Context, CursorStyle, Div, Entity, EventEmitter,
    FocusHandle, KeyDownEvent, KeyUpEvent, Modifiers, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, NavigationDirection, Pixels, Point, Render,
    SharedString, Stateful, StyleRefinement, Window, canvas, deferred, div, prelude::*, px,
    relative, rgb,
};
use layout_file::{EntryIndex, FloatingPanel, FloatingPosition, LayoutTree, Shows};
use panels_at_edges::PanelsAtEdges;
use place_over_pages::{AreaInWindow, PlacedOverArea, StripAtEdge};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    path::Path,
    path::PathBuf,
    rc::Rc,
};
use system_traffic_light_buttons::SystemTrafficLightButtons;

/// How close to a line the pointer must be to drag it, on each side.
const REACH_OF_LINE: Pixels = px(3.);
/// Dragging leaves at least this much, unless the layout says otherwise, so that
/// nothing gets lost.
const USUAL_MIN: Pixels = px(40.);

/// Between a floating panel and the edges of what it is over.
const SPACE_AROUND_FLOATING_PANEL: Pixels = px(16.);
/// The same for one in a corner of the page.
const SPACE_AROUND_PANEL_IN_CORNER: Pixels = px(12.);
/// A frameless mod that doesn't work gets a frame, so that you can read why and close it.
const WIDTH_OF_BROKEN_FRAMELESS_PANEL: Pixels = px(440.);

/// Looking for a text field in a floating panel stops after this many things that Tab
/// reaches.
const MOST_STOPS_BEFORE_A_TEXT_FIELD: usize = 200;

/// Redraws all of every window when the theme changes, because everything uses it. Each view
/// asks for a redraw by itself after any other change.
pub fn init(cx: &mut App) {
    let redraw_everything = |key, cx: &mut App| {
        if key == Key::Theme {
            cx.refresh_windows();
        }
    };
    when_something_changes(redraw_everything, cx);
}

pub struct WindowLayout {
    browser: Entity<Browser>,
    /// Shown above whatever they are about.
    problems: Entity<ProblemList>,
    theme: Entity<Theme>,
    /// For the titles of floating panels.
    installed_mods: Entity<InstalledMods>,
    tree: LayoutTree,
    /// Where `tree` came from. `None` if no file could be used.
    file_in_use: Option<PathBuf>,
    /// By the ID of each mod's panel. Hidden panels have one too.
    mod_views: HashMap<String, AnyView>,
    /// By the ID of each terminal in a row or column, hidden or not.
    terminal_views: HashMap<String, AnyView>,
    /// `None` until someone makes them.
    get_views_of_terminals: Option<GetViewsOfTerminals>,
    /// `None` until someone wants to know.
    tell_terminals_on_screen: Option<TellTerminalsOnScreen>,
    /// Those drawn while the window is drawn now.
    terminals_drawn: RefCell<BTreeSet<String>>,
    /// How long each entry was when it was last drawn.
    drawn_lengths: Rc<RefCell<HashMap<EntryIndex, Pixels>>>,
    line_drag: Option<LineDrag>,
    /// Those that stay come first, because the other kind is drawn over them.
    open_floating_panels: Vec<OpenFloatingPanel>,
    /// The tabs that show a mod, once they have been on screen. The last one to close may
    /// still be here, until the next tab is chosen.
    panels_in_tabs: Vec<PanelInTab>,
    area_of_pages: AreaInWindow,
    /// Where the messages about the browser are, with what is below them.
    area_with_messages: AreaInWindow,
    /// Where the red, yellow and green buttons of macOS go.
    system_traffic_light_buttons: Rc<SystemTrafficLightButtons>,
    /// Which entries were hidden when mods were last told that panels moved.
    hidden_entries_that_mods_know: Vec<bool>,
    /// Whether the window was in full screen when it was last drawn.
    is_full_screen: bool,
    /// `None` until someone wants those presses.
    use_side_button_of_mouse: Option<UseSideButtonOfMouse>,
    /// `None` until someone wants to know.
    hear_keys_let_go: Option<HearKeysLetGo>,
    /// `None` until someone knows.
    ask_for_open_popover: Option<AskForOpenPopover>,
    /// Those that slide in or out, and the mouse that makes them.
    at_edges: PanelsAtEdges,
}

/// A floating panel was open, and isn't any more. Its view has been used, so the next time
/// needs a fresh one: see [`WindowLayout::replace_view`].
pub struct FloatingPanelClosed(pub Panel);

impl EventEmitter<FloatingPanelClosed> for WindowLayout {}

/// A mod came into a tab that is on screen, or a tab with one closed or shows something else.
/// Those that came need a view: see [`WindowLayout::panels_in_tabs_to_fill`].
pub struct PanelsInTabsChanged;

impl EventEmitter<PanelsInTabsChanged> for WindowLayout {}

/// A mod that has the whole area of the pages while its tab is on screen.
struct PanelInTab {
    tab: TabId,
    /// Its ID is that of the tab.
    panel: Panel,
}

/// One that is on screen.
struct OpenFloatingPanel {
    panel: Panel,
    /// Of the whole box, with everything in it.
    focus: FocusHandle,
    /// What gets the keyboard when it closes.
    focus_afterwards: Option<FocusHandle>,
    /// Whether a click outside closes it. Then it has the keyboard for as long as it is
    /// there, and nothing behind it can be used.
    blocks_window: bool,
    /// Whether it should get the keyboard as soon as it is drawn.
    wants_keyboard: bool,
}

/// Returns whether it used the press. Then nothing else gets it.
type UseSideButtonOfMouse = Rc<dyn Fn(NavigationDirection, &mut App) -> bool>;
/// Told about every key that is let go, wherever the keyboard is in the window.
type HearKeysLetGo = Rc<dyn Fn(KeysLetGo, &mut App)>;

/// What GPUI's key bindings never hear of: keys that are let go. See
/// [`WindowLayout::when_keys_are_let_go`].
#[derive(Clone, Debug, PartialEq)]
pub enum KeysLetGo {
    /// Some modifier was pressed or let go. These are the ones held now.
    ModifiersHeldNow(Modifiers),
    /// A key that isn't a modifier came up, such as `"tab"`, as GPUI names it.
    KeyCameUp(String),
    /// Another app, or nothing, has the keyboard now. Keys let go meanwhile are never heard.
    WindowLostTheKeyboard,
}
/// Gets the ID of every terminal in the layout that is used now, and gives a view for each.
type GetViewsOfTerminals =
    Box<dyn Fn(&[String], &mut Window, &mut App) -> HashMap<String, AnyView>>;
/// Told each time the window is drawn, before what is in it is placed, which terminals are in it.
type TellTerminalsOnScreen = Box<dyn Fn(&BTreeSet<String>, &mut App)>;
/// Gets the ID of a panel.
type AskForOpenPopover = Box<dyn Fn(&str, &App) -> bool>;
type ClosePanel = Rc<dyn Fn(&mut Window, &mut App)>;

/// The line between two entries that are beside or above each other.
#[derive(Clone)]
struct Line {
    axis: Axis,
    before: EntryIndex,
    after: EntryIndex,
    /// Everything that takes up space in the same row or column.
    all: Vec<EntryIndex>,
}

/// Everything beside the line, pages too, resizes as the pointer moves. A heavy page
/// draws its new size less often than the panels, so the gap behind it has the colour
/// of the theme. See plans/research/live-resize-test.md.
struct LineDrag {
    line: Line,
    started_at: Pixels,
    moved_by: Pixels,
    /// How long each entry was when the drag began. Every move resizes from these.
    lengths_at_start: HashMap<EntryIndex, Pixels>,
    /// `size` and `share` of each entry beside the line when the drag began, so that a
    /// cancelled drag changes nothing.
    sizes_at_start: Vec<SizeAtStart>,
}

struct SizeAtStart {
    index: EntryIndex,
    size: Option<Pixels>,
    share: f32,
}

impl WindowLayout {
    /// Shows only the page until [`Self::set_layout`] is called.
    pub fn new(
        browser: Entity<Browser>,
        problems: Entity<ProblemList>,
        theme: Entity<Theme>,
        installed_mods: Entity<InstalledMods>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&problems, |_, _, cx| cx.notify()).detach();
        // For when nobody has to choose the next tab any more.
        cx.observe(&browser, |this, _, cx| this.follow_tabs(cx))
            .detach();
        let this = cx.weak_entity();
        let follow_what_it_shows = move |key, cx: &mut App| match key {
            Key::Tabs | Key::ShownTab => {
                let this = this.clone();
                // The tabs are still being changed now.
                cx.defer(move |cx| {
                    let follow_tabs = |this: &mut Self, cx: &mut Context<Self>| {
                        this.follow_tabs(cx);
                        cx.notify();
                    };
                    this.update(cx, follow_tabs).ok();
                });
            }
            // The titles of floating panels.
            Key::InstalledMods => {
                this.update(cx, |_, cx| cx.notify()).ok();
            }
            _ => {}
        };
        when_something_changes(follow_what_it_shows, cx);
        // A mod that had the keyboard may have gone. Without this, shortcuts
        // would stop working until the next click.
        cx.on_focus_lost(window, |this, window, cx| {
            // A floating panel takes it back by itself.
            let mut open = this.open_floating_panels.iter();
            if !open.any(|open| open.blocks_window) {
                this.focus_page(window, cx);
            }
        })
        .detach();
        Self::follow_activation(window, cx);
        let tell_when_keyboard_is_lost =
            |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                let hear = this.hear_keys_let_go.clone();
                if let Some(hear) = hear.filter(|_| !window.is_window_active()) {
                    hear(KeysLetGo::WindowLostTheKeyboard, cx);
                }
            };
        cx.observe_window_activation(window, tell_when_keyboard_is_lost)
            .detach();
        let mut this = Self {
            browser,
            problems,
            theme,
            installed_mods,
            tree: LayoutTree::with_only_pages(),
            file_in_use: None,
            mod_views: HashMap::new(),
            terminal_views: HashMap::new(),
            get_views_of_terminals: None,
            tell_terminals_on_screen: None,
            terminals_drawn: RefCell::default(),
            drawn_lengths: Rc::default(),
            line_drag: None,
            open_floating_panels: Vec::new(),
            panels_in_tabs: Vec::new(),
            area_of_pages: Rc::default(),
            area_with_messages: Rc::default(),
            system_traffic_light_buttons: Rc::default(),
            hidden_entries_that_mods_know: Vec::new(),
            is_full_screen: false,
            use_side_button_of_mouse: None,
            hear_keys_let_go: None,
            ask_for_open_popover: None,
            at_edges: PanelsAtEdges::default(),
        };
        // Tabs from before the browser was closed are there already.
        this.follow_tabs(cx);
        // Nothing has had the keyboard yet, so it can't be lost either. Without this,
        // shortcuts wouldn't work in a window without tabs.
        this.focus_page(window, cx);
        this
    }

    /// Asks this first about every press of a button on the side of the mouse, wherever the
    /// pointer is, also over a page. With a key held down, the press is left alone.
    pub fn when_side_button_of_mouse_is_pressed(
        &mut self,
        use_press: impl Fn(NavigationDirection, &mut App) -> bool + 'static,
    ) {
        self.use_side_button_of_mouse = Some(Rc::new(use_press));
    }

    /// Tells this about every key that is let go, and every change of the modifiers held,
    /// wherever the keyboard is in the window, also in a page. And when the window loses the
    /// keyboard, because then the rest is never heard.
    pub fn when_keys_are_let_go(&mut self, hear: impl Fn(KeysLetGo, &mut App) + 'static) {
        self.hear_keys_let_go = Some(Rc::new(hear));
    }

    /// `get` gives a view for each terminal of a layout, by its ID, each time a layout is used.
    /// The same ID should be the same terminal. `tell` hears each time the window is drawn which
    /// of them are in it, before they are placed. A terminal draws over everything, so one that
    /// isn't in the window must be hidden.
    pub fn get_views_of_terminals_from(
        &mut self,
        get: impl Fn(&[String], &mut Window, &mut App) -> HashMap<String, AnyView> + 'static,
        tell: impl Fn(&BTreeSet<String>, &mut App) + 'static,
    ) {
        self.get_views_of_terminals = Some(Box::new(get));
        self.tell_terminals_on_screen = Some(Box::new(tell));
    }

    /// Asks this whether the mod in a panel shows something in front of everything else, also
    /// outside its panel. A panel that is there only because of the mouse stays meanwhile.
    pub fn ask_for_open_popovers_with(&mut self, ask: impl Fn(&str, &App) -> bool + 'static) {
        self.ask_for_open_popover = Some(Box::new(ask));
    }

    /// `ask` says where, in the window, the mod in a panel drew `SystemTrafficLightButtons` when
    /// that panel was last drawn. The buttons of macOS go to the first panel in a frame that has
    /// them, and are hidden if none has.
    pub fn ask_for_system_traffic_light_buttons_with(
        &mut self,
        ask: impl Fn(&str, &App) -> Option<Bounds<Pixels>> + 'static,
    ) {
        self.system_traffic_light_buttons.ask_with(Box::new(ask));
    }

    /// So that tests can pretend that macOS changed, which gpui can't do in tests.
    #[cfg(test)]
    pub fn theme(&self) -> Entity<Theme> {
        self.theme.clone()
    }

    /// Each of the red, yellow and green buttons, from the left, in the window. Empty while
    /// they are hidden, or in full screen.
    pub fn find_system_traffic_light_buttons(&self, window: &Window) -> Vec<Bounds<Pixels>> {
        self.system_traffic_light_buttons.find_each_button(window)
    }

    /// Every panel of the layout on screen, including hidden ones and closed floating ones.
    /// Then the mods in tabs, also in tabs that aren't on screen now.
    pub fn panels(&self) -> impl Iterator<Item = &Panel> {
        let in_tabs = self.panels_in_tabs.iter().map(|in_tab| &in_tab.panel);
        self.tree.panels().chain(in_tabs)
    }

    /// Those that you can see, in the order of the layout. Then hidden ones that show at an edge
    /// now, the mod in the tab on screen, and open floating ones are last.
    pub fn panels_on_screen(&self, cx: &App) -> Vec<&Panel> {
        let mut panels = self.tree.panels_on_screen();
        panels.extend(self.panels_that_came_over_pages().filter_map(|entry| {
            match &self.tree.entries[entry].shows {
                Shows::Mod(panel) => Some(panel),
                _ => None,
            }
        }));
        if self.tree.shows_pages() {
            panels.extend(self.shown_panel_in_tab(cx));
        }
        panels.extend(self.open_floating_panels.iter().map(|open| &open.panel));
        panels
    }

    /// The mods in tabs that have no view yet. Give each one with [`Self::replace_view`].
    pub fn panels_in_tabs_to_fill(&self) -> Vec<Panel> {
        let panels = self.panels_in_tabs.iter().map(|in_tab| &in_tab.panel);
        panels
            .filter(|panel| !self.mod_views.contains_key(&panel.id))
            .cloned()
            .collect()
    }

    /// `None` if the tab on screen has a page.
    fn shown_panel_in_tab(&self, cx: &App) -> Option<&Panel> {
        let shown = self.browser.read(cx).read_tab_store().shown()?;
        self.find_panel_in_tab(shown)
    }

    fn find_panel_in_tab(&self, tab: TabId) -> Option<&Panel> {
        let mut in_tabs = self.panels_in_tabs.iter();
        Some(&in_tabs.find(|in_tab| in_tab.tab == tab)?.panel)
    }

    /// Makes a panel for the mod in the tab on screen, if it has none, and drops those whose
    /// tab has closed or shows something else.
    fn follow_tabs(&mut self, cx: &mut Context<Self>) {
        let browser = self.browser.read(cx);
        let tabs = browser.read_tab_store();
        let leaving = browser.leaving_tab();
        let find_mod_in = |tab: TabId| match tabs.tab(tab)?.shows() {
            ShownInTab::Mod(mod_id) => Some(mod_id),
            ShownInTab::WebPage => None,
        };
        let mod_views = &mut self.mod_views;
        let mut have_changed = false;
        self.panels_in_tabs.retain(|PanelInTab { tab, panel }| {
            let stays = leaving == Some(*tab) || find_mod_in(*tab) == Some(&panel.mod_id);
            if !stays {
                mod_views.remove(&panel.id);
                have_changed = true;
            }
            stays
        });
        if let Some(tab) = tabs.shown()
            && let Some(mod_id) = find_mod_in(tab)
            && self.find_panel_in_tab(tab).is_none()
        {
            let panel = Panel {
                id: tab.to_string(),
                mod_id: mod_id.into(),
                is_frameless: false,
            };
            self.panels_in_tabs.push(PanelInTab { tab, panel });
            have_changed = true;
        }
        if have_changed {
            cx.emit(PanelsInTabsChanged);
            cx.notify();
        }
    }

    /// Whether this mod has a panel in a row or column, hidden or not.
    pub fn has_docked_panel(&self, mod_id: &str) -> bool {
        self.tree.has_docked_panel(mod_id)
    }

    /// Hides the docked panel with this mod or terminal, or shows it if it is hidden. Everything
    /// else takes the space, and the panel slides over that. Its view is kept, and so is its
    /// size. This lasts until [`Self::set_layout`]. One that only shows at its edge now is
    /// docked. Returns whether there is one.
    pub fn show_or_hide_docked_panel(
        &mut self,
        wanted: DockedEntryToFind,
        cx: &mut Context<Self>,
    ) -> bool {
        let panel = self.tree.find_docked_entry(wanted);
        if panel.is_some_and(|panel| self.is_docked_or_will_be(panel)) {
            return self.hide_docked_panel(wanted, cx);
        }
        self.show_docked_panel(wanted, cx)
    }

    /// Whether the docked panel with this mod or terminal is on screen, or sliding in to stay.
    pub fn is_docked_panel_shown(&self, wanted: DockedEntryToFind) -> bool {
        let panel = self.tree.find_docked_entry(wanted);
        panel.is_some_and(|panel| self.is_docked_or_will_be(panel))
    }

    /// Shows the docked panel with this mod or terminal, if it is hidden. One that only shows at
    /// its edge now is docked. Returns whether there is one.
    pub fn show_docked_panel(&mut self, wanted: DockedEntryToFind, cx: &mut Context<Self>) -> bool {
        let panel = self.tree.find_docked_entry(wanted);
        if let Some(panel) = panel {
            self.slide_docked_panel_in(panel, cx);
        }
        self.draw_after_showing_or_hiding(cx);
        panel.is_some()
    }

    /// Hides the docked panel with this mod or terminal, if it is on screen. Its view is kept,
    /// and so is its size. It doesn't show at its edge until the mouse has been elsewhere.
    /// Returns whether there is one.
    pub fn hide_docked_panel(&mut self, wanted: DockedEntryToFind, cx: &mut Context<Self>) -> bool {
        let panel = self.tree.find_docked_entry(wanted);
        if let Some(panel) = panel {
            self.slide_panel_out(panel, cx);
        }
        self.draw_after_showing_or_hiding(cx);
        panel.is_some()
    }

    fn draw_after_showing_or_hiding(&mut self, cx: &mut Context<Self>) {
        // The line may be beside something else now.
        self.cancel_line_drag();
        cx.notify();
    }

    /// Whether the layout has a floating panel with this mod.
    pub fn can_float(&self, mod_id: &str) -> bool {
        self.find_floating_panel(mod_id).is_some()
    }

    /// If it floats twice, the first in the file.
    fn find_floating_panel(&self, mod_id: &str) -> Option<&FloatingPanel> {
        let mut floating = self.tree.floating.iter();
        floating.find(|floating| floating.panel.mod_id == mod_id)
    }

    fn find_floating(&self, panel: &Panel) -> Option<&FloatingPanel> {
        let mut floating = self.tree.floating.iter();
        floating.find(|floating| floating.panel == *panel)
    }

    /// Opens the floating panel with this mod, and gives it the keyboard. It replaces the one
    /// that a click outside would close, and one that stays in the same position. Returns
    /// whether there is one.
    pub fn open_floating_panel(
        &mut self,
        mod_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(wanted) = self.find_floating_panel(mod_id).cloned() else {
            return false;
        };
        cx.notify();
        let mut open = self.open_floating_panels.iter_mut();
        let already_open = open.find(|open| open.panel == wanted.panel);
        let is_already_open = already_open.is_some();
        if let Some(open) = already_open {
            open.wants_keyboard = true;
        }
        let mut focus_afterwards = window.focused(cx);
        for open in std::mem::take(&mut self.open_floating_panels) {
            let takes_its_place = !wanted.closes_on_click_outside
                && self
                    .find_floating(&open.panel)
                    .is_some_and(|floating| floating.position == wanted.position);
            if open.panel == wanted.panel || !(open.blocks_window || takes_its_place) {
                self.open_floating_panels.push(open);
                continue;
            }
            if open.focus.contains_focused(window, cx) {
                focus_afterwards = open.focus_afterwards;
            }
            cx.emit(FloatingPanelClosed(open.panel));
        }
        if !is_already_open {
            self.open_floating_panels.push(OpenFloatingPanel {
                panel: wanted.panel,
                focus: cx.focus_handle(),
                focus_afterwards,
                blocks_window: wanted.closes_on_click_outside,
                wants_keyboard: true,
            });
        }
        self.look_at_mouse(window, cx);
        true
    }

    /// Closes the panel with this ID. Does nothing if it isn't an open floating one.
    pub fn close_floating_panel(
        &mut self,
        panel_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut open = self.open_floating_panels.iter();
        let Some(place) = open.position(|open| open.panel.id == panel_id) else {
            return;
        };
        let open = self.open_floating_panels.remove(place);
        // Otherwise something else took it, such as the page of a tab that the mod opened.
        if open.focus.contains_focused(window, cx) {
            match open.focus_afterwards {
                Some(before) if before.is_rendered(window) => window.focus(&before, cx),
                _ => self.focus_page(window, cx),
            }
        }
        cx.emit(FloatingPanelClosed(open.panel));
        // A peeking panel may have stayed only for this one.
        self.look_at_mouse(window, cx);
        cx.notify();
    }

    /// Call this after the open floating panels were drawn. Whatever else has the keyboard
    /// gets it back later. One that blocks the window always takes it, or Escape would go to
    /// the page and not close the panel.
    fn give_keyboard_to_floating_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut open = self.open_floating_panels.iter_mut();
        let Some(open) = open.rfind(|open| open.blocks_window || open.wants_keyboard) else {
            return;
        };
        if !open.focus.is_rendered(window) {
            return;
        }
        open.wants_keyboard = false;
        if open.focus.contains_focused(window, cx) {
            return;
        }
        // What has gone from the screen can't have it later.
        let focused = window.focused(cx);
        if let Some(focused) = focused.filter(|focused| focused.is_rendered(window)) {
            open.focus_afterwards = Some(focused);
        }
        focus_first_text_field_in(&open.focus, window, cx);
    }

    /// Puts another view in a panel. Does nothing if the panel has gone.
    pub fn replace_view(&mut self, panel: &Panel, view: AnyView, cx: &mut Context<Self>) {
        if self.panels().any(|known| known == panel) {
            self.mod_views.insert(panel.id.clone(), view);
            cx.notify();
        }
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

    /// How round `layout.json` makes the corners of the page. 0 for square.
    pub fn corner_radius_of_pages(&self) -> Pixels {
        self.tree.corner_radius_of_pages
    }

    /// Moves everything to where `layout` says. `new_views` has a view for each of
    /// [`Self::panels_to_fill`], by the panel's ID. Views that stay are only
    /// moved. Sizes changed by dragging go back to what the file says.
    pub fn set_layout(
        &mut self,
        layout: ChosenLayout,
        new_views: HashMap<String, AnyView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let terminal_ids = layout.tree.terminal_ids();
        if let Some(get) = &self.get_views_of_terminals {
            self.terminal_views = get(&terminal_ids, window, cx);
        }
        self.tree = layout.tree;
        self.file_in_use = layout.file;
        self.mod_views.extend(new_views);
        let tree = &self.tree;
        let in_tabs = &self.panels_in_tabs;
        self.mod_views.retain(|id, _| {
            let is_in_tab = in_tabs.iter().any(|in_tab| in_tab.panel.id == *id);
            is_in_tab || tree.panels().any(|panel| panel.id == *id)
        });
        self.open_floating_panels.retain_mut(|open| {
            let mut floating = tree.floating.iter();
            let floating = floating.find(|floating| floating.panel == open.panel);
            open.blocks_window = floating.is_some_and(|floating| floating.closes_on_click_outside);
            floating.is_some()
        });
        self.open_floating_panels
            .sort_by_key(|open| open.blocks_window);
        self.drawn_lengths.borrow_mut().clear();
        self.line_drag = None;
        self.forget_panels_at_edges();
        // Mods that asked where they are, while nothing holds the layout.
        self.hidden_entries_that_mods_know = self.find_hidden_entries();
        cx.defer(|cx| publish(Key::Layout, cx));
        cx.notify();
    }

    fn find_hidden_entries(&self) -> Vec<bool> {
        self.tree.entries.iter().map(|entry| entry.hidden).collect()
    }

    /// Tells mods that asked, once a panel was hidden or shown, or the window went in or out of
    /// full screen. They draw again in the next frame.
    fn tell_mods_what_changed_in_the_window(
        &mut self,
        is_full_screen: bool,
        cx: &mut Context<Self>,
    ) {
        let hidden = self.find_hidden_entries();
        if hidden != self.hidden_entries_that_mods_know {
            self.hidden_entries_that_mods_know = hidden;
            cx.defer(|cx| publish(Key::Layout, cx));
        }
        if is_full_screen != self.is_full_screen {
            self.is_full_screen = is_full_screen;
            cx.defer(|cx| publish(Key::FullScreen, cx));
        }
    }

    /// Whether the window was in full screen when it was last drawn. Then macOS hides its buttons.
    pub fn is_full_screen(&self) -> bool {
        self.is_full_screen
    }

    /// Where the panel with this ID is. `None` if there is none. Hidden panels beside it are
    /// skipped, unless `include_hidden`.
    pub fn find_position_of_panel(
        &self,
        panel_id: &str,
        include_hidden: bool,
    ) -> Option<PositionOfPanel> {
        let is_it = |panel: &Panel| panel.id == panel_id;
        if self
            .panels_in_tabs
            .iter()
            .any(|in_tab| is_it(&in_tab.panel))
        {
            return Some(PositionOfPanel::InTab);
        }
        if self
            .tree
            .floating
            .iter()
            .any(|floating| is_it(&floating.panel))
        {
            return Some(PositionOfPanel::Floating);
        }
        let entry = self.find_entry_of_docked_panel(panel_id)?;
        let beside = |edge| self.tree.find_what_is_beside(entry, edge, include_hidden);
        let can_drag = |edge| {
            self.find_line_that_can_be_dragged_along(entry, edge)
                .is_some()
        };
        Some(PositionOfPanel::Docked {
            left: beside(EdgeOfWindow::Left),
            right: beside(EdgeOfWindow::Right),
            top: beside(EdgeOfWindow::Top),
            bottom: beside(EdgeOfWindow::Bottom),
            can_drag: EdgesThatCanBeDragged {
                left: can_drag(EdgeOfWindow::Left),
                right: can_drag(EdgeOfWindow::Right),
                top: can_drag(EdgeOfWindow::Top),
                bottom: can_drag(EdgeOfWindow::Bottom),
            },
        })
    }

    fn find_entry_of_docked_panel(&self, panel_id: &str) -> Option<EntryIndex> {
        let entries = &self.tree.entries;
        (0..entries.len()).find(
            |&entry| matches!(&entries[entry].shows, Shows::Mod(panel) if panel.id == panel_id),
        )
    }

    /// The line on screen that an edge of the entry lies on, if the user can drag it there.
    fn find_line_that_can_be_dragged_along(
        &self,
        entry: EntryIndex,
        edge: EdgeOfWindow,
    ) -> Option<Line> {
        let found = self.tree.find_line_along_edge(entry, edge)?;
        let Shows::Split { children, .. } = &self.tree.entries[found.split].shows else {
            return None;
        };
        let line = Line {
            axis: edge.axis(),
            before: found.before,
            after: found.after,
            all: self.tree.visible_among(children),
        };
        self.can_drag(&line).then_some(line)
    }

    fn can_drag(&self, line: &Line) -> bool {
        let entries = &self.tree.entries;
        entries[line.before].resizable && entries[line.after].resizable
    }

    /// Does what a press on the line along this edge of a docked panel does: starts dragging
    /// it, or puts back the sizes from the file on the second press of a double-click. For a
    /// mod that makes its own part of the panel a handle for the line. Nothing happens if the
    /// line can't be dragged there.
    pub fn start_dragging_edge_of_panel(
        &mut self,
        panel_id: &str,
        edge: EdgeOfWindow,
        pointer: Point<Pixels>,
        click_count: usize,
        cx: &mut Context<Self>,
    ) {
        let entry = self.find_entry_of_docked_panel(panel_id);
        let line = entry.and_then(|entry| self.find_line_that_can_be_dragged_along(entry, edge));
        let Some(line) = line else {
            return;
        };
        match click_count {
            2 => self.put_back_sizes_from_file_beside(&line, cx),
            _ => self.start_dragging_line(line, pointer, cx),
        }
    }

    /// Gives the keyboard to the page.
    fn focus_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self
            .browser
            .update(cx, |browser, cx| browser.focus_handle(cx));
        window.focus(&focus, cx);
    }

    /// For a press in a docked panel. A text field, row or button prevents the default, because it
    /// decides itself who has the keyboard.
    fn stop_typing_after_press_on_blank_part(
        &mut self,
        _: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !window.default_prevented() && is_text_field_focused(window) {
            self.focus_page(window, cx);
        }
    }

    fn start_dragging_line(&mut self, line: Line, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        self.dock_what_still_slides_in();
        let sizes_at_start = line
            .all
            .iter()
            .map(|&index| {
                let entry = &self.tree.entries[index];
                SizeAtStart {
                    index,
                    size: entry.size,
                    share: entry.share,
                }
            })
            .collect();
        self.line_drag = Some(LineDrag {
            started_at: pointer.along(line.axis),
            moved_by: px(0.),
            lengths_at_start: self.drawn_lengths.borrow().clone(),
            sizes_at_start,
            line,
        });
        cx.notify();
    }

    fn move_line(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(drag) = &self.line_drag else {
            return;
        };
        // macOS can send a move without a button in the middle of a drag, so ask it. If the button
        // is up, we missed the release, and the line stays where the pointer last dragged it.
        if event.pressed_button != Some(MouseButton::Left) && !is_left_button_held_down() {
            self.stop_dragging_line(cx);
            return;
        }
        let moved_by = event.position.along(drag.line.axis) - drag.started_at;
        let moved_by = limit_movement(&self.tree, drag, moved_by);
        if moved_by == drag.moved_by {
            return;
        }
        if let Some(mut drag) = self.line_drag.take() {
            drag.moved_by = moved_by;
            self.put_back_sizes_from(&drag);
            resize_beside_line(&mut self.tree, &drag);
            self.line_drag = Some(drag);
            cx.notify();
        }
    }

    /// Everything is already where the pointer left it.
    fn stop_dragging_line(&mut self, cx: &mut Context<Self>) {
        if self.line_drag.take().is_some() {
            cx.notify();
        }
    }

    /// For a double-click on the line. Only the two beside it change, as in a drag.
    fn put_back_sizes_from_file_beside(&mut self, line: &Line, cx: &mut Context<Self>) {
        self.dock_what_still_slides_in();
        let drawn_lengths = self.drawn_lengths.borrow().clone();
        put_back_sizes_from_file(&mut self.tree, line, &drawn_lengths);
        cx.notify();
    }

    /// Puts back the sizes from before the drag.
    fn cancel_line_drag(&mut self) {
        if let Some(drag) = self.line_drag.take() {
            self.put_back_sizes_from(&drag);
        }
    }

    fn put_back_sizes_from(&mut self, drag: &LineDrag) {
        for at_start in &drag.sizes_at_start {
            let entry = &mut self.tree.entries[at_start.index];
            entry.size = at_start.size;
            entry.share = at_start.share;
        }
    }

    fn render_entry(&self, index: EntryIndex, cx: &mut Context<Self>) -> AnyElement {
        match &self.tree.entries[index].shows {
            Shows::Split { axis, children } => {
                self.render_split(*axis, children, cx).into_any_element()
            }
            Shows::Mod(panel) => self
                .render_panel(panel, cx)
                .on_any_mouse_down(cx.listener(Self::stop_typing_after_press_on_blank_part))
                .into_any_element(),
            Shows::Terminal(id) => {
                self.terminals_drawn.borrow_mut().insert(id.clone());
                div()
                    .size_full()
                    .debug_selector(|| format!("terminal place {id}"))
                    .children(self.terminal_views.get(id).cloned())
                    .into_any_element()
            }
            Shows::Pages => self.render_pages_below_messages(cx).into_any_element(),
        }
    }

    /// A mod, and above it what is wrong with it.
    fn render_panel(&self, panel: &Panel, cx: &App) -> Div {
        self.system_traffic_light_buttons
            .note_panel_drawn(&panel.id);
        let problems = self.render_problems(&About::Panel(panel.id.clone()), "mod-problems", cx);
        // GPUI repeats what it drew last until this view asks to be drawn again. It can only
        // do that for a view with a size that doesn't depend on what is in it.
        let fill_panel = |view: AnyView| view.cached(StyleRefinement::default().size_full());
        div()
            .size_full()
            .flex()
            .flex_col()
            .debug_selector(|| format!("panel {}", panel.id))
            .bg(self.theme.read(cx).colors().surface)
            .children(problems)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .children(self.mod_views.get(&panel.id).cloned().map(fill_panel)),
            )
    }

    /// A frameless mod, which is as large as it wants to be. With what is wrong with it, if
    /// anything is.
    fn render_frameless_contents(&self, panel: &Panel, cx: &App) -> Div {
        self.system_traffic_light_buttons
            .note_panel_drawn(&panel.id);
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .debug_selector(|| format!("panel {}", panel.id))
            .children(self.render_problems(&About::Panel(panel.id.clone()), "mod-problems", cx))
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .min_h_0()
                    .children(self.mod_views.get(&panel.id).cloned()),
            )
    }

    /// The floating panels that are open. Behind one that blocks the window is a shield,
    /// between it and everything else.
    /// First those that go under a panel that slides in over the page area, such as one at
    /// `fullPage`. Then the others, which are above everything.
    fn render_floating_panels(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Vec<AnyElement>) {
        if self.open_floating_panels.is_empty() {
            return (Vec::new(), Vec::new());
        }
        // The text fields in them are only known once they have been drawn.
        cx.defer_in(window, Self::give_keyboard_to_floating_panel);
        let strips = self.find_strips_of_panels_over_pages();
        let (mut over_page_area, mut over_everything) = (Vec::new(), Vec::new());
        for open in &self.open_floating_panels {
            let Some(floating) = self.find_floating(&open.panel) else {
                continue;
            };
            let drawn = match floating.goes_under_panel_that_slides_in {
                true => &mut over_page_area,
                false => &mut over_everything,
            };
            let close: ClosePanel = {
                let (layout, id) = (cx.weak_entity(), open.panel.id.clone());
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    let close = |this: &mut Self, cx: &mut Context<Self>| {
                        this.close_floating_panel(&id, window, cx);
                    };
                    layout.update(cx, close).ok();
                })
            };
            let panel = self.render_floating_panel(open, floating, close.clone(), cx);
            if open.blocks_window {
                let shield = div()
                    .id("around the floating panel")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    // The page never hears of a click here.
                    .occlude()
                    .on_any_mouse_down(move |_, window, cx| close(window, cx));
                drawn.push(shield.into_any_element());
            }
            // One that goes under them doesn't move aside for them.
            let strips_to_stay_beside = match floating.goes_under_panel_that_slides_in {
                true => &[][..],
                false => &strips[..],
            };
            drawn.push(self.place_floating_panel(panel, floating.position, strips_to_stay_beside));
        }
        (over_page_area, over_everything)
    }

    /// It isn't wider or higher than what it is over. One in a corner stays beside the panels
    /// that are drawn over the page, if it fits there, unless `strips_over_pages` is empty. One at
    /// `fullPage` is exactly the page area, like the page.
    fn place_floating_panel(
        &self,
        panel: AnyElement,
        position: FloatingPosition,
        strips_over_pages: &[StripAtEdge],
    ) -> AnyElement {
        let area = div().size_full().flex().child(panel);
        let in_corner = |area: Div| {
            let area = area.p(SPACE_AROUND_PANEL_IN_CORNER).into_any_element();
            PlacedOverArea {
                area: self.area_of_pages.clone(),
                strips_to_stay_beside: strips_over_pages.to_vec(),
                contents: area,
            }
            .into_any_element()
        };
        match position {
            FloatingPosition::Center => area
                .absolute()
                .top_0()
                .left_0()
                .p(SPACE_AROUND_FLOATING_PANEL)
                .items_center()
                .justify_center()
                .into_any_element(),
            FloatingPosition::TopLeft => in_corner(area.items_start().justify_start()),
            FloatingPosition::TopRight => in_corner(area.items_start().justify_end()),
            FloatingPosition::BottomLeft => in_corner(area.items_end().justify_start()),
            FloatingPosition::BottomRight => in_corner(area.items_end().justify_end()),
            FloatingPosition::FullPage => PlacedOverArea {
                area: self.area_of_pages.clone(),
                strips_to_stay_beside: Vec::new(),
                contents: area.into_any_element(),
            }
            .into_any_element(),
        }
    }

    /// A frameless one has a frame after all while something is wrong with it. One at
    /// `pages` has no frame, but isn't frameless: it gets the whole page area, and shows what
    /// is behind it where the mod draws nothing.
    fn render_floating_panel(
        &self,
        open: &OpenFloatingPanel,
        floating: &FloatingPanel,
        close: ClosePanel,
        cx: &App,
    ) -> AnyElement {
        let size = floating.size;
        let about = About::Panel(open.panel.id.clone());
        let is_broken = self.problems.read(cx).text_about(&about).is_some();
        let draw_frame = |contents: AnyElement| {
            let title = self.installed_mods.read(cx).title_of(&open.panel.mod_id);
            let title = SharedString::from(title.to_string());
            let close = close.clone();
            let on_close = move |window: &mut Window, cx: &mut App| close(window, cx);
            draw_floating_panel(title, contents, on_close, cx).flex_none()
        };
        let panel = match size {
            None if floating.position == FloatingPosition::FullPage => self
                .render_panel(&open.panel, cx)
                .bg(gpui::transparent_black()),
            Some(size) => draw_frame(self.render_panel(&open.panel, cx).into_any_element())
                .w(size.width)
                .h(size.height),
            None if is_broken => {
                let contents = self.render_frameless_contents(&open.panel, cx);
                draw_frame(contents.into_any_element()).w(WIDTH_OF_BROKEN_FRAMELESS_PANEL)
            }
            None => div()
                .flex()
                .min_w_0()
                .min_h_0()
                .child(self.render_frameless_contents(&open.panel, cx)),
        };
        panel
            .id(SharedString::from(format!(
                "floating panel {}",
                open.panel.id
            )))
            .debug_selector(|| "floating panel".into())
            .max_w_full()
            .max_h_full()
            .occlude()
            .track_focus(&open.focus)
            .tab_group()
            // A mod hears it first, so that Escape can close its own menu.
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    close(window, cx);
                }
            })
            .into_any_element()
    }

    fn render_split(
        &self,
        axis: Axis,
        children: &[EntryIndex],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let visible = self.tree.visible_among(children);
        let entries = &self.tree.entries;
        let area_to_slide_in = self.render_area_to_slide_in(children);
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
            let handle = line.and_then(|line| self.render_handle_to_drag_line(line, cx));
            children.push(child.children(handle));
        }
        let drawn_lengths = self.drawn_lengths.clone();
        div()
            .size_full()
            .flex()
            .when(axis == Axis::Vertical, |split| split.flex_col())
            .children(children)
            // Last, because the others are measured in their order.
            .children(area_to_slide_in)
            .on_children_prepainted(move |bounds, _, _| {
                let lengths = bounds.iter().map(|bounds| bounds.size.along(axis));
                let lengths = visible.iter().copied().zip(lengths);
                drawn_lengths.borrow_mut().extend(lengths);
            })
    }

    /// Only where the user can drag it, and invisible: mods draw their own edges.
    fn render_handle_to_drag_line(
        &self,
        line: Line,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.can_drag(&line) {
            return None;
        }
        let axis = line.axis;
        let name = format!("line {}", line.after);
        Some(
            div().absolute().size_full().top_0().left_0().child(
                place_along(axis, -REACH_OF_LINE, REACH_OF_LINE * 2.)
                    .id(SharedString::from(name))
                    // Without this, the page would get the press.
                    .occlude()
                    .cursor(resize_cursor(axis))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            // The first press of the two has started and ended a drag
                            // that moved nothing.
                            match event.click_count {
                                2 => this.put_back_sizes_from_file_beside(&line, cx),
                                _ => this.start_dragging_line(line.clone(), event.position, cx),
                            }
                        }),
                    ),
            ),
        )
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

    /// Hears a press before anything under the pointer does.
    fn render_side_button_listener(&self) -> impl IntoElement + use<> {
        let use_press = self.use_side_button_of_mouse.clone();
        let listener = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let Some(use_press) = use_press else { return };
                window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                    if let MouseButton::Navigate(button) = event.button
                        && phase.capture()
                        && !event.modifiers.modified()
                        && use_press(button, cx)
                    {
                        // This also keeps it from the page.
                        cx.stop_propagation();
                    }
                });
            },
        );
        div().absolute().child(listener)
    }

    /// On the element around everything, so that it hears wherever the keyboard is. The key
    /// that comes up is heard first, so that nothing inside can keep it.
    fn listen_for_keys_let_go(&self, root: Div) -> Div {
        let Some(hear) = self.hear_keys_let_go.clone() else {
            return root;
        };
        let hear_key = hear.clone();
        root.capture_key_up(move |event: &KeyUpEvent, _, cx| {
            hear_key(KeysLetGo::KeyCameUp(event.keystroke.key.clone()), cx);
        })
        .on_modifiers_changed(move |event: &ModifiersChangedEvent, _, cx| {
            hear(KeysLetGo::ModifiersHeldNow(event.modifiers), cx);
        })
    }

    /// Messages about the whole browser are only above the page, so that they never move or
    /// cover a panel.
    fn render_pages_below_messages(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let messages = self.render_messages_about_the_browser(cx);
        let pages = self.render_pages(cx).into_any_element();
        self.render_below_messages(messages, pages)
    }

    fn render_below_messages(&self, messages: Vec<Stateful<Div>>, below: AnyElement) -> Div {
        let area_with_messages = self.area_with_messages.clone();
        let note_area = canvas(
            move |bounds, _, _| area_with_messages.set(Some(bounds)),
            |_, _, _, _| {},
        );
        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .child(note_area.absolute().top_0().left_0().size_full())
            .children(messages)
            .child(div().flex_1().min_h_0().w_full().child(below))
    }

    /// The same messages once more, in the same place, because a panel that slid in over the
    /// page may cover them.
    fn render_messages_over_panels_over_pages(
        &self,
        messages: Vec<Stateful<Div>>,
    ) -> Option<impl IntoElement> {
        let is_needed = self.is_any_panel_over_pages() && !messages.is_empty();
        let messages = messages.into_iter().map(|text| text.occlude());
        is_needed.then(|| PlacedOverArea {
            area: self.area_with_messages.clone(),
            strips_to_stay_beside: Vec::new(),
            contents: div()
                .id("messages over panels")
                .size_full()
                .flex()
                .flex_col()
                .children(messages)
                .into_any_element(),
        })
    }

    /// What is special about this run, and what is wrong with anything but a panel.
    fn render_messages_about_the_browser(&self, cx: &App) -> Vec<Stateful<Div>> {
        let problems = self.problems.read(cx);
        let notice = problems.notice().map(|notice| {
            render_problem_text(notice.to_string(), "notice", None)
                .text_color(rgb(0x1e3a8a))
                .bg(rgb(0xdbeafe))
        });
        let frozen = problems.text_about_frozen_data_mods();
        let messages = [
            notice,
            self.render_problems(&About::Storage, "storage-problems", cx),
            self.render_problems(&About::Theme, "theme-problems", cx),
            self.render_problems(&About::Shortcuts, "shortcuts-problems", cx),
            self.render_problems(&About::Layout, "layout-problems", cx),
            self.render_problems(
                &About::SystemTrafficLightButtons,
                "system-traffic-light-buttons-problems",
                cx,
            ),
            self.render_problems(&About::Menu, "menu-problems", cx),
            frozen.map(|text| self.render_error_text(text, "data-mod-problems")),
        ];
        // Higher than those of a panel, which may have to fit in a thin bar.
        let messages = messages.into_iter().flatten();
        messages.map(|text| text.px_3().py_2()).collect()
    }

    /// The page or the mod of the tab on screen.
    fn render_pages(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // Shows in the page's rounded corners, and beside a page that resizes until it has drawn
        // its new size. Black otherwise. Mods can't draw there: the page is over them.
        let behind_pages = self.theme.read(cx).colors().behind_page_web_view;
        let browser = self.browser.read(cx);
        let views = [browser.shown_view(), browser.leaving_view()];
        for view in views.into_iter().flatten() {
            view.set_background(behind_pages, cx);
        }
        let area_of_pages = self.area_of_pages.clone();
        let note_area = canvas(
            move |bounds, _, _| area_of_pages.set(Some(bounds)),
            |_, _, _, _| {},
        );
        let listener = self.render_listener_over_page(cx);
        let browser = self.browser.read(cx);
        div()
            .size_full()
            .relative()
            .child(note_area.absolute().top_0().left_0().size_full())
            .debug_selector(|| "pages".into())
            .map(|area| {
                if let Some(page) = browser.shown_view() {
                    return area.child(page);
                }
                let area = area.track_focus(browser.empty_focus());
                if let Some(panel) = self.shown_panel_in_tab(cx) {
                    return area.child(self.render_panel(panel, cx));
                }
                let leaving = browser.leaving_view().map(IntoElement::into_any_element);
                let leaving = leaving.or_else(|| {
                    let panel = self.find_panel_in_tab(browser.leaving_tab()?)?;
                    Some(self.render_panel(panel, cx).into_any_element())
                });
                match leaving {
                    // With a shield over it.
                    Some(leaving) => area
                        .child(leaving)
                        .child(div().absolute().size_full().top_0().left_0().occlude()),
                    None => area.child(self.render_area_without_a_page(cx)),
                }
            })
            // Over the page, which hears everything itself otherwise.
            .children(listener)
    }

    /// When no tab is open: shaped like a page, with its rounded corners in the colour that is
    /// in a page's corners, so that the frame around the page still goes around it.
    fn render_area_without_a_page(&self, cx: &App) -> Div {
        let colors = self.theme.read(cx).colors();
        div().size_full().bg(colors.behind_page_web_view).child(
            div()
                .size_full()
                .rounded(self.tree.corner_radius_of_pages)
                .bg(colors.background)
                .debug_selector(|| "area without a page".into()),
        )
    }

    /// At most half as high as what it is in, so that a mod which still works can
    /// be used. But there is always room for one line, also in a thin bar.
    fn render_problems(
        &self,
        about: &About,
        name: &'static str,
        cx: &App,
    ) -> Option<Stateful<Div>> {
        let text = self.problems.read(cx).text_about(about)?;
        Some(self.render_error_text(text, name))
    }

    /// With a button that copies it for the user's agent.
    fn render_error_text(&self, text: String, name: &'static str) -> Stateful<Div> {
        let button = CopyErrorForAgentButton {
            problems: self.problems.clone(),
            shown_error: text.clone().into(),
            name,
        };
        render_problem_text(text, name, Some(button))
    }
}

/// Or else the box itself, which also hears Escape.
fn focus_first_text_field_in(panel: &FocusHandle, window: &mut Window, cx: &mut App) {
    window.focus(panel, cx);
    for _ in 0..MOST_STOPS_BEFORE_A_TEXT_FIELD {
        window.focus_next(cx);
        let next = window.focused(cx);
        if next.is_none_or(|next| next == *panel || !panel.contains(&next, window)) {
            break;
        }
        if is_text_field_focused(window) {
            return;
        }
    }
    window.focus(panel, cx);
}

/// The text scrolls, and the button beside it stays at the top.
fn render_problem_text(
    text: String,
    name: &'static str,
    button: Option<CopyErrorForAgentButton>,
) -> Stateful<Div> {
    let text = div()
        .id(SharedString::from(format!("{name} text")))
        .flex_1()
        .min_w_0()
        .overflow_y_scroll()
        .child(SharedString::from(text));
    div()
        .id(name)
        .debug_selector(|| name.into())
        .flex_none()
        .flex()
        .gap_2()
        .max_h(relative(0.5))
        .min_h(px(24.))
        .px_2()
        .py_0p5()
        .text_xs()
        .text_color(rgb(0x991b1b))
        .bg(rgb(0xfee2e2))
        .child(text)
        .children(button.map(|button| div().flex_none().child(button)))
}

/// A strip across a row or column, this far from where its parent starts.
fn place_along(axis: Axis, start: Pixels, length: Pixels) -> Div {
    let strip = div().absolute();
    match axis {
        Axis::Horizontal => strip.top_0().h_full().left(start).w(length),
        Axis::Vertical => strip.left_0().w_full().top(start).h(length),
    }
}

/// Keeps the entries on both sides of the line within their limits.
fn limit_movement(tree: &LayoutTree, drag: &LineDrag, moved_by: Pixels) -> Pixels {
    let room = |index| room_to_resize(tree, drag, index);
    let (can_shrink_before, can_grow_before) = room(drag.line.before);
    let (can_shrink_after, can_grow_after) = room(drag.line.after);
    moved_by
        .max(-can_shrink_before.min(can_grow_after))
        .min(can_grow_before.min(can_shrink_after))
}

/// How much shorter and how much longer an entry can become than at the start of the drag.
fn room_to_resize(tree: &LayoutTree, drag: &LineDrag, index: EntryIndex) -> (Pixels, Pixels) {
    let entry = &tree.entries[index];
    let length = length_at_start(drag, index);
    let min = entry.min.unwrap_or(USUAL_MIN);
    let max = entry.max.unwrap_or(Pixels::MAX);
    ((length - min).max(px(0.)), (max - length).max(px(0.)))
}

fn length_at_start(drag: &LineDrag, index: EntryIndex) -> Pixels {
    drag.lengths_at_start
        .get(&index)
        .copied()
        .unwrap_or_default()
}

/// Only the two entries beside the line change.
fn resize_beside_line(tree: &mut LayoutTree, drag: &LineDrag) {
    let (line, moved_by) = (&drag.line, drag.moved_by);
    for &index in &line.all {
        let drawn_length = length_at_start(drag, index);
        let (length, is_beside_line) = if index == line.before {
            (drawn_length + moved_by, true)
        } else if index == line.after {
            (drawn_length - moved_by, true)
        } else {
            (drawn_length, false)
        };
        let entry = &mut tree.entries[index];
        match &mut entry.size {
            Some(size) if is_beside_line => *size = length,
            Some(_) => {}
            // Sharing by length keeps the others exactly as they were.
            None => entry.share = f32::from(length).max(1.),
        }
    }
}

/// The two entries beside `line` get what `layout.json` says. An entry without a size there
/// shares the space that is left equally with the others, so two of those beside the line
/// become equally long. What the others get is taken from or given to an entry without a size
/// beside the line, if there is one, so that the other lines stay where they are.
fn put_back_sizes_from_file(
    tree: &mut LayoutTree,
    line: &Line,
    drawn_lengths: &HashMap<EntryIndex, Pixels>,
) {
    let drawn = |index| drawn_lengths.get(&index).copied().unwrap_or_default();
    let (before, after) = (drawn(line.before), drawn(line.after));
    let in_file = |index: EntryIndex| tree.entries[index].size_in_file;
    let (new_before, new_after) = match (in_file(line.before), in_file(line.after)) {
        (Some(size_before), Some(size_after)) => (size_before, size_after),
        (Some(size_before), None) => (size_before, after + before - size_before),
        (None, Some(size_after)) => (before + after - size_after, size_after),
        (None, None) => ((before + after) / 2., (before + after) / 2.),
    };
    for &index in &line.all {
        let length = if index == line.before {
            new_before
        } else if index == line.after {
            new_after
        } else {
            drawn(index)
        };
        let is_beside_line = index == line.before || index == line.after;
        let entry = &mut tree.entries[index];
        match &mut entry.size {
            Some(size) if is_beside_line => *size = length,
            Some(_) => {}
            // Sharing by length keeps the others exactly as they were.
            None => entry.share = f32::from(length).max(1.),
        }
    }
}

/// Asks macOS, whatever the events said.
#[cfg(not(test))]
fn is_left_button_held_down() -> bool {
    objc2_app_kit::NSEvent::pressedMouseButtons() & 1 != 0
}

#[cfg(test)]
fn is_left_button_held_down() -> bool {
    tests::IS_LEFT_BUTTON_HELD_DOWN.get()
}

fn resize_cursor(axis: Axis) -> CursorStyle {
    match axis {
        Axis::Horizontal => CursorStyle::ResizeColumn,
        Axis::Vertical => CursorStyle::ResizeRow,
    }
}

impl Render for WindowLayout {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.read(cx);
        let (background, foreground) = (theme.colors().background, theme.colors().foreground);
        let font_family = SharedString::from(theme.font().family.clone());
        // Text sizes such as `text_xs()` follow it, here and in mods.
        window.set_rem_size(px(size_of_one_rem(theme.font())));
        self.follow_slides(window, cx);
        self.tell_mods_what_changed_in_the_window(window.is_fullscreen(), cx);
        self.system_traffic_light_buttons.forget_panels_drawn();
        self.terminals_drawn.borrow_mut().clear();
        let root = self.tree.root;
        let entry = self
            .tree
            .takes_space(root)
            .then(|| self.render_entry(root, cx));
        let panels_over_pages = self.render_panels_over_pages(cx);
        let drag_listeners = self.render_drag_listeners(cx);
        // Noted again if they are drawn.
        self.area_of_pages.set(None);
        self.area_with_messages.set(None);
        let (floating_panels_over_page_area, floating_panels) =
            self.render_floating_panels(window, cx);
        // Now, because the terminals are placed after this, in the same frame.
        if let Some(tell) = &self.tell_terminals_on_screen {
            tell(&self.terminals_drawn.borrow(), cx);
        }
        let render_messages = |cx: &App| self.render_messages_about_the_browser(cx);
        let messages_over_panels_over_pages =
            self.render_messages_over_panels_over_pages(render_messages(cx));
        let entry = div().size_full().children(entry).into_any_element();
        let entry = match self.tree.shows_pages() {
            true => entry,
            false => self
                .render_below_messages(render_messages(cx), entry)
                .into_any_element(),
        };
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
            // First, because listeners are asked in the order in which they are drawn.
            .children(self.render_listener_for_edges(cx))
            .child(self.render_side_button_listener())
            .map(|root| self.listen_for_keys_let_go(root))
            .bg(background)
            .text_sm()
            .text_color(foreground)
            .font_family(font_family)
            .when_some(focus_without_pages, |area, focus| area.track_focus(&focus))
            .child(div().flex_1().min_h_0().w_full().child(entry))
            // Before the panels that slide in over the page area, which go over them.
            .children(floating_panels_over_page_area)
            .children(panels_over_pages)
            .children(messages_over_panels_over_pages)
            .child(drag_listeners)
            // Last, so that it is above the pages and every panel. Menus of mods are drawn
            // later still, so one that opens in it is above it.
            .children(floating_panels)
            // Last, so that every panel has been drawn before it.
            .child(
                self.system_traffic_light_buttons
                    .render_element_that_moves_them(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        browser::{NewTab, PageEvent},
        causes::Cause,
        fake_web_engine::FakeWeb,
        mod_finder::TextFile,
        reactivity::publish,
        tabs::TabId,
    };
    use gpui::{Bounds, Focusable, Modifiers, TestAppContext, VisualTestContext, point};
    use std::cell::Cell;

    thread_local! {
        /// What macOS would answer.
        pub static IS_LEFT_BUTTON_HELD_DOWN: Cell<bool> = const { Cell::new(false) };
    }

    const ADDRESS: &str = "https://example.com/";
    const PANEL_AND_PAGES: &str =
        r#"{ "row": [{ "mod": "panel", "size": 240 }, { "pages": true }] }"#;

    const PANEL_PAGES_AND_FRAMELESS: &str = r#"{
        "row": [{ "mod": "panel", "size": 240 }, { "pages": true }],
        "floating": [{ "mod": "frameless", "frameless": true, "closeOnClickOutside": false }]
    }"#;

    const IN_PANEL: Point<Pixels> = point(px(100.), px(100.));
    const ON_PAGE: Point<Pixels> = point(px(700.), px(400.));

    fn open(cx: &mut TestAppContext) -> (Entity<WindowLayout>, FakeWeb, &mut VisualTestContext) {
        open_with_layout(PANEL_AND_PAGES, cx)
    }

    fn understand(layout: &str) -> ChosenLayout {
        let layout = choose_layout(TextFile {
            path: "layout.json".into(),
            text: Ok(layout.into()),
        });
        assert_eq!(layout.error, None);
        layout
    }

    fn open_with_layout<'a>(
        layout: &str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<WindowLayout>, FakeWeb, &'a mut VisualTestContext) {
        let layout = understand(layout);
        cx.update(|cx| {
            crate::styled_components_for_mods::init(cx);
            init(cx);
            // So that everything is where it ends up. Tests of what slides turn it on again.
            cx.set_reduce_motion(true);
        });
        let (web, events) = FakeWeb::new();
        let engine = Box::new(web.clone());
        let (view, cx) = cx.add_window_view(|window, cx| {
            let browser = cx.new(|cx| Browser::new(engine, events, |_| {}, window, cx));
            let problems = cx.new(|_| ProblemList::new("/setup".into(), |_| {}));
            let theme = cx.new(|cx| Theme::new(window, cx));
            let installed = cx.new(|_| InstalledMods::default());
            let mut view = WindowLayout::new(browser, problems, theme, installed, window, cx);
            show_layout(&mut view, layout, window, cx);
            open_tab(&mut view, window, cx);
            view
        });
        cx.run_until_parked();
        (view, web, cx)
    }

    fn open_tab(view: &mut WindowLayout, window: &mut Window, cx: &mut Context<WindowLayout>) {
        view.browser.update(cx, |browser, cx| {
            let new_tab = NewTab::with_url(ADDRESS);
            browser.open(new_tab, Cause::browser(), window, cx).unwrap();
        });
    }

    fn show_tab(view: &Entity<WindowLayout>, tab: TabId, cx: &mut VisualTestContext) {
        view.update_in(cx, |view, window, cx| {
            view.browser.update(cx, |browser, cx| {
                browser.show(tab, true, Cause::browser(), window, cx);
            });
        });
        cx.run_until_parked();
    }

    fn close_shown_tab(view: &Entity<WindowLayout>, cx: &mut VisualTestContext) {
        let tab = shown(view, cx).unwrap();
        view.update_in(cx, |view, window, cx| {
            view.browser.update(cx, |browser, cx| {
                browser.close(tab, Cause::browser(), window, cx);
            });
        });
        cx.run_until_parked();
    }

    /// Returns how many panels needed a new view.
    fn show_layout(
        view: &mut WindowLayout,
        layout: ChosenLayout,
        window: &mut Window,
        cx: &mut Context<WindowLayout>,
    ) -> usize {
        let panels = view.panels_to_fill(&layout);
        let views = panels
            .iter()
            .map(|panel| (panel.id.clone(), cx.new(|_| RedrawCounter(0)).into()))
            .collect();
        view.set_layout(layout, views, window, cx);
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

    fn page_is_focused(view: &Entity<WindowLayout>, cx: &mut VisualTestContext) -> bool {
        view.update_in(cx, |view, window, cx| {
            let page = view.browser.read(cx).shown_view();
            page.is_some_and(|page| page.focus_handle(cx).is_focused(window))
        })
    }

    /// How often the window was drawn: a panel without a size of its own can't be reused, so
    /// it is drawn every time.
    fn open_frameless_panel(
        view: &Entity<WindowLayout>,
        cx: &mut VisualTestContext,
    ) -> Entity<RedrawCounter> {
        view.update_in(cx, |view, window, cx| {
            assert!(view.open_floating_panel("frameless", window, cx));
        });
        cx.run_until_parked();
        counter_in("frameless", view, cx)
    }

    /// The only view with this mod.
    fn counter_in(
        mod_id: &str,
        view: &Entity<WindowLayout>,
        cx: &mut VisualTestContext,
    ) -> Entity<RedrawCounter> {
        view.read_with(cx, |view, _| {
            let panel = view.panels().find(|panel| panel.mod_id == mod_id).unwrap();
            let mod_view = view.mod_views[&panel.id].clone();
            mod_view.downcast::<RedrawCounter>().unwrap()
        })
    }

    fn redraws(counter: &Entity<RedrawCounter>, cx: &mut VisualTestContext) -> usize {
        counter.read_with(cx, |counter, _| counter.0)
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
    fn switching_tabs_keeps_every_page_and_loads_nothing(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        view.update_in(cx, open_tab);
        view.update_in(cx, open_tab);
        cx.run_until_parked();
        let tabs = tab_ids(&view, cx);
        assert_eq!(tabs.len(), 3);
        assert_eq!(shown(&view, cx), Some(tabs[2]));

        for tab in [tabs[0], tabs[1], tabs[0], tabs[2]] {
            show_tab(&view, tab, cx);
            assert_eq!(shown(&view, cx), Some(tab));
            assert!(page_is_focused(&view, cx));
        }
        for tab in tabs {
            assert_eq!(web.calls(tab), [format!("load {ADDRESS}")]);
        }
    }

    #[gpui::test]
    fn closing_a_tab_shows_the_most_recently_viewed_one(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        view.update_in(cx, open_tab);
        view.update_in(cx, open_tab);
        cx.run_until_parked();
        let tabs = tab_ids(&view, cx);
        show_tab(&view, tabs[0], cx); // Viewed in the order 1, 2, 3, 1.

        close_shown_tab(&view, cx);
        assert_eq!(shown(&view, cx), Some(tabs[2]));
        assert!(page_is_focused(&view, cx));
        assert!(!web.is_open(tabs[0]));
    }

    #[gpui::test]
    fn a_page_gets_the_keyboard_also_after_there_was_none(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        close_shown_tab(&view, cx);
        assert_eq!(shown(&view, cx), None);
        assert!(!web.is_open(tab));

        view.update_in(cx, open_tab);
        cx.run_until_parked();
        assert_eq!(tab_ids(&view, cx).len(), 1);
        assert!(page_is_focused(&view, cx));
    }

    #[gpui::test]
    fn without_a_tab_the_page_area_is_still_shaped_like_a_page(cx: &mut TestAppContext) {
        let (view, _, cx) = open_with_layout(
            r#"{ "row": [{ "mod": "panel", "size": 240 }, { "pages": true, "cornerRadius": 10 }] }"#,
            cx,
        );
        assert!(cx.debug_bounds("area without a page").is_none());

        close_shown_tab(&view, cx);
        cx.run_until_parked();
        let shape = cx.debug_bounds("area without a page").unwrap();
        assert_eq!(Some(shape), cx.debug_bounds("pages"));

        view.update_in(cx, open_tab);
        cx.run_until_parked();
        assert!(cx.debug_bounds("area without a page").is_none());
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
        let (view, web, cx) = open_with_layout(PANEL_PAGES_AND_FRAMELESS, cx);
        let tab = shown(&view, cx).unwrap();
        let window_draws = open_frameless_panel(&view, cx);

        let before = redraws(&window_draws, cx);
        web.set_title(tab, "Title", cx);
        assert_eq!(redraws(&window_draws, cx), before + 1);
        web.set_title(tab, "Title", cx);
        assert_eq!(redraws(&window_draws, cx), before + 1);
    }

    #[gpui::test]
    fn a_panel_is_reused_until_it_asks_to_be_drawn_again(cx: &mut TestAppContext) {
        let (view, web, cx) = open_with_layout(PANEL_PAGES_AND_FRAMELESS, cx);
        let tab = shown(&view, cx).unwrap();
        let window_draws = open_frameless_panel(&view, cx);
        let panel = counter_in("panel", &view, cx);
        let count = |cx: &mut VisualTestContext| (redraws(&window_draws, cx), redraws(&panel, cx));

        let (window_before, before) = count(cx);
        web.set_title(tab, "Title", cx);
        // The titles of floating panels may be different now.
        cx.update(|_, cx| publish(Key::InstalledMods, cx));
        assert_eq!(count(cx), (window_before + 2, before));
        cx.update(|_, cx| publish(Key::Downloads, cx));
        assert_eq!(count(cx), (window_before + 2, before));

        panel.update(cx, |_, cx| cx.notify());
        assert_eq!(count(cx), (window_before + 3, before + 1));
        cx.update(|_, cx| publish(Key::Theme, cx));
        assert_eq!(count(cx), (window_before + 4, before + 2));
        // It has another size now.
        let edge = edge_of("pages", Axis::Horizontal, cx);
        drag(edge, point(px(20.), px(0.)), cx);
        assert!(redraws(&panel, cx) > before + 2);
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
    fn everything_beside_the_line_follows_the_pointer(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let before = bounds_of("pages", cx);
        let edge = edge_of("pages", Axis::Horizontal, cx);
        press(edge, cx);
        // Over the page, then back over the panel.
        for x in [100., 300., -50.] {
            move_to(edge + point(px(x), px(20.)), cx);
            assert_eq!(bounds_of("pages", cx).left(), edge.x + px(x));
            assert_eq!(bounds_of("pages", cx).right(), before.right());
            assert_eq!(bounds_of("panel panel", cx).right(), edge.x + px(x));
        }
        move_to(ON_PAGE, cx);
        release(ON_PAGE, cx);
        assert_eq!(bounds_of("pages", cx).left(), ON_PAGE.x);
        assert_eq!(bounds_of("pages", cx).right(), before.right());
        assert_eq!(bounds_of("panel panel", cx).right(), ON_PAGE.x);
        assert!(page_is_focused(&view, cx));

        // Moving on without the button changes nothing.
        cx.simulate_mouse_move(IN_PANEL, None, Modifiers::default());
        assert_eq!(bounds_of("pages", cx).left(), ON_PAGE.x);
    }

    /// A frame around the page, as in the Arc template. Each strip of it can be a handle for the
    /// line beside the tabs, which is on its left edge.
    const TABS_BESIDE_A_FRAME: &str = r#"{ "row": [
        { "mod": "tabs", "size": 240 },
        { "column": [
            { "mod": "top", "size": 8, "resizable": false },
            { "row": [{ "mod": "left", "size": 8, "resizable": false }, { "pages": true }] }
        ] }
    ] }"#;

    fn can_drag_edges_of(
        panel_id: &str,
        view: &Entity<WindowLayout>,
        cx: &mut VisualTestContext,
    ) -> EdgesThatCanBeDragged {
        let position = view.read_with(cx, |layout, _| {
            layout.find_position_of_panel(panel_id, false)
        });
        match position {
            Some(PositionOfPanel::Docked { can_drag, .. }) => can_drag,
            other => panic!("{panel_id} is not docked: {other:?}"),
        }
    }

    fn press_on_edge_of_panel(
        panel_id: &'static str,
        edge: EdgeOfWindow,
        click_count: usize,
        view: &Entity<WindowLayout>,
        cx: &mut VisualTestContext,
    ) -> Point<Pixels> {
        let pointer = bounds_of(panel_id, cx).center();
        let id = panel_id.trim_start_matches("panel ");
        view.update(cx, |layout, cx| {
            layout.start_dragging_edge_of_panel(id, edge, pointer, click_count, cx)
        });
        pointer
    }

    #[gpui::test]
    fn a_mod_drags_the_line_along_an_edge_of_its_panel_from_inside_it(cx: &mut TestAppContext) {
        let (view, _, cx) = open_with_layout(TABS_BESIDE_A_FRAME, cx);
        let only_left = EdgesThatCanBeDragged {
            left: true,
            ..Default::default()
        };
        assert_eq!(can_drag_edges_of("left", &view, cx), only_left);
        // Its bottom edge is a line too, but the strip itself can't be resized.
        assert_eq!(can_drag_edges_of("top", &view, cx), only_left);
        let only_right = EdgesThatCanBeDragged {
            right: true,
            ..Default::default()
        };
        assert_eq!(can_drag_edges_of("tabs", &view, cx), only_right);

        // From the middle of the strip, 4 pixels from the line, which moves as far as the pointer.
        let pointer = press_on_edge_of_panel("panel left", EdgeOfWindow::Left, 1, &view, cx);
        move_to(pointer + point(px(30.), px(0.)), cx);
        release(pointer + point(px(30.), px(0.)), cx);
        assert_eq!(width_of("panel tabs", cx), 270.);
        assert_eq!(bounds_of("panel left", cx).left(), px(270.));

        // An edge that can't be dragged does nothing.
        let pointer = press_on_edge_of_panel("panel left", EdgeOfWindow::Right, 1, &view, cx);
        move_to(pointer + point(px(30.), px(0.)), cx);
        release(pointer + point(px(30.), px(0.)), cx);
        assert_eq!(width_of("panel tabs", cx), 270.);

        // A double-click puts back the size from the file, as on the line.
        press_on_edge_of_panel("panel top", EdgeOfWindow::Left, 1, &view, cx);
        press_on_edge_of_panel("panel top", EdgeOfWindow::Left, 2, &view, cx);
        release(point(px(0.), px(0.)), cx);
        assert_eq!(width_of("panel tabs", cx), 240.);
    }

    #[gpui::test]
    fn no_edge_can_be_dragged_beside_a_hidden_panel(cx: &mut TestAppContext) {
        let layout =
            TABS_BESIDE_A_FRAME.replace(r#""size": 240"#, r#""size": 240, "hidden": true"#);
        let (view, _, cx) = open_with_layout(&layout, cx);
        assert_eq!(
            can_drag_edges_of("left", &view, cx),
            EdgesThatCanBeDragged::default()
        );
        let pointer = press_on_edge_of_panel("panel left", EdgeOfWindow::Left, 1, &view, cx);
        move_to(pointer + point(px(30.), px(0.)), cx);
        release(pointer + point(px(30.), px(0.)), cx);
        assert_eq!(bounds_of("panel left", cx).left(), px(0.));
    }

    #[gpui::test]
    fn a_drag_whose_release_was_missed_keeps_its_size(cx: &mut TestAppContext) {
        let (_, _, cx) = open(cx);
        let edge = edge_of("pages", Axis::Horizontal, cx);
        press(edge, cx);
        move_to(edge + point(px(60.), px(0.)), cx);
        // The button is up now, and the line no longer follows.
        for by in [200., -100.] {
            cx.simulate_mouse_move(edge + point(px(by), px(0.)), None, Modifiers::default());
            assert_eq!(width_of("panel panel", cx), 300.);
        }
        move_to(edge, cx);
        assert_eq!(width_of("panel panel", cx), 300.);
    }

    #[gpui::test]
    fn a_drag_goes_on_after_a_move_without_a_button(cx: &mut TestAppContext) {
        let (_, _, cx) = open(cx);
        let edge = edge_of("pages", Axis::Horizontal, cx);
        press(edge, cx);
        move_to(edge + point(px(60.), px(0.)), cx);
        IS_LEFT_BUTTON_HELD_DOWN.set(true);
        cx.simulate_mouse_move(edge + point(px(70.), px(0.)), None, Modifiers::default());
        assert_eq!(width_of("panel panel", cx), 310.);
        move_to(edge + point(px(-40.), px(0.)), cx);
        assert_eq!(width_of("panel panel", cx), 200.);
        IS_LEFT_BUTTON_HELD_DOWN.set(false);
        release(edge + point(px(-40.), px(0.)), cx);
        assert_eq!(width_of("panel panel", cx), 200.);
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

    fn double_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        for click_count in [1, 2] {
            cx.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count,
                first_mouse: false,
            });
            release(at, cx);
        }
    }

    #[gpui::test]
    fn a_double_click_on_a_line_puts_back_the_sizes_of_the_file_beside_it(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "first", "size": 200 },
            { "mod": "second" },
            { "pages": true },
            { "mod": "last", "size": 100 }
        ] }"#;
        let (_, _, cx) = open_with_layout(layout, cx);
        let names = ["panel first", "panel second", "pages", "panel last"];
        let widths = |cx: &mut VisualTestContext| names.map(|name| width_of(name, cx));
        let in_file = widths(cx);
        let assert_widths = |expected: [f32; 4], cx: &mut VisualTestContext| {
            for (name, (width, expected)) in names.iter().zip(widths(cx).into_iter().zip(expected))
            {
                assert!(
                    (width - expected).abs() <= 1.,
                    "{name}: {width}, {expected}"
                );
            }
        };
        for (line, by) in [(1, 30.), (2, -40.), (3, 50.)] {
            drag(
                edge_of(names[line], Axis::Horizontal, cx),
                point(px(by), px(0.)),
                cx,
            );
        }
        let [first, second, pages, last] = widths(cx);

        // A size in the file, and one without: the other lines stay.
        double_click(edge_of("panel second", Axis::Horizontal, cx), cx);
        let second = second + first - in_file[0];
        assert_widths([in_file[0], second, pages, last], cx);
        double_click(edge_of("panel last", Axis::Horizontal, cx), cx);
        let pages = pages + last - in_file[3];
        assert_widths([in_file[0], second, pages, in_file[3]], cx);
        // Two without a size share equally, as at the start.
        double_click(edge_of("pages", Axis::Horizontal, cx), cx);
        assert_widths(in_file, cx);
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

    fn show_or_hide(view: &Entity<WindowLayout>, mod_id: &str, cx: &mut VisualTestContext) {
        assert!(view.update(cx, |view, cx| {
            view.show_or_hide_docked_panel(DockedEntryToFind::WithMod(mod_id), cx)
        }));
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_rest_takes_the_space_of_a_panel_that_hides(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "left", "size": 200 },
            { "column": [
                { "mod": "top", "size": 40 }, { "pages": true }, { "mod": "bottom", "size": 100 }
            ] },
            { "size": 150, "column": [{ "mod": "upper" }, { "mod": "lower", "size": 60 }] }
        ] }"#;
        let (view, _, cx) = open_with_layout(layout, cx);
        // A size that you dragged comes back too.
        drag(
            edge_of("pages", Axis::Horizontal, cx),
            point(px(30.), px(0.)),
            cx,
        );
        let before = bounds_of("pages", cx);
        assert_eq!(before.left(), px(230.));
        let view_of_left = view.read_with(cx, |view, _| {
            view.mod_views.get("left").unwrap().entity_id()
        });
        for _ in 0..3 {
            show_or_hide(&view, "left", cx);
            assert!(cx.debug_bounds("panel left").is_none());
            let pages = bounds_of("pages", cx);
            assert_eq!((pages.left(), pages.right()), (px(0.), before.right()));
            show_or_hide(&view, "left", cx);
            assert_eq!(bounds_of("pages", cx), before);
        }
        for (mod_id, wider, higher) in [("top", 0., 40.), ("bottom", 0., 100.), ("upper", 0., 0.)] {
            show_or_hide(&view, mod_id, cx);
            let size = bounds_of("pages", cx).size;
            assert_eq!(size.width, before.size.width + px(wider), "{mod_id}");
            assert_eq!(size.height, before.size.height + px(higher), "{mod_id}");
            show_or_hide(&view, mod_id, cx);
            assert_eq!(bounds_of("pages", cx), before);
        }
        // Once everything in a column is hidden, the column takes no space either.
        show_or_hide(&view, "upper", cx);
        assert_eq!(
            height_of("panel lower", cx),
            height_of("panel left", cx),
            "what is left in the column fills it"
        );
        show_or_hide(&view, "lower", cx);
        assert_eq!(bounds_of("pages", cx).right(), before.right() + px(150.));
        show_or_hide(&view, "lower", cx);
        show_or_hide(&view, "upper", cx);
        assert_eq!(bounds_of("pages", cx), before);

        view.update(cx, |view, cx| {
            assert_eq!(
                view.mod_views.get("left").unwrap().entity_id(),
                view_of_left
            );
            assert!(!view.show_or_hide_docked_panel(DockedEntryToFind::WithMod("not there"), cx));
            assert!(!view.show_docked_panel(DockedEntryToFind::WithMod("not there"), cx));
        });
    }

    #[gpui::test]
    fn a_panel_in_something_hidden_can_be_shown(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "hidden": true, "size": 200, "column": [{ "mod": "first" }, { "mod": "second" }] },
            { "pages": true }
        ] }"#;
        let (view, _, cx) = open_with_layout(layout, cx);
        assert_eq!(bounds_of("pages", cx).left(), px(0.));
        show_or_hide(&view, "second", cx);
        assert_eq!(width_of("panel second", cx), 200.);
        show_or_hide(&view, "second", cx);
        assert!(cx.debug_bounds("panel second").is_none());
        assert!(cx.debug_bounds("panel first").is_some());
        // Showing one that is on screen changes nothing.
        view.update(cx, |view, cx| {
            assert!(view.show_docked_panel(DockedEntryToFind::WithMod("first"), cx))
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("panel first").is_some());
        // And hiding a hidden one.
        for _ in 0..2 {
            view.update(cx, |view, cx| {
                assert!(view.hide_docked_panel(DockedEntryToFind::WithMod("first"), cx))
            });
            cx.run_until_parked();
            assert!(cx.debug_bounds("panel first").is_none());
        }
        view.update(cx, |view, cx| {
            assert!(!view.hide_docked_panel(DockedEntryToFind::WithMod("not there"), cx));
        });
    }

    #[gpui::test]
    fn hiding_a_panel_ends_a_drag(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        press(edge_of("pages", Axis::Horizontal, cx), cx);
        move_to(ON_PAGE, cx);
        show_or_hide(&view, "panel", cx);
        release(ON_PAGE, cx);
        assert_eq!(bounds_of("pages", cx).left(), px(0.));
        show_or_hide(&view, "panel", cx);
        assert_eq!(width_of("panel panel", cx), 240.);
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
            let filled =
                view.update_in(cx, |view, window, cx| show_layout(view, layout, window, cx));
            cx.run_until_parked();
            filled
        };
        // Not even in the middle of a drag.
        press(edge + point(px(50.), px(0.)), cx);
        assert_eq!(change_to(moved, cx), 1);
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
    fn only_what_is_not_hidden_is_on_screen(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "hidden", "hidden": true },
            { "column": [{ "mod": "inside" }], "hidden": true },
            { "column": [{ "mod": "first" }, { "pages": true }] },
            { "mod": "second" }
        ] }"#;
        let (view, _, cx) = open_with_layout(layout, cx);
        view.read_with(cx, |view, cx| {
            let on_screen = view.panels_on_screen(cx).into_iter();
            let on_screen: Vec<_> = on_screen.map(|panel| panel.mod_id.as_str()).collect();
            assert_eq!(on_screen, ["first", "second"]);
            assert_eq!(view.panels().count(), 4);
        });
    }

    fn count_moves() -> usize {
        strip_that_moves_window::tests::MOVES.with(|moves| moves.take())
    }

    /// macOS draws its buttons over the corner and gets presses on them itself. Around them, the
    /// corner is whatever is there, a panel or the page, also in full screen.
    #[gpui::test]
    fn the_corner_belongs_to_what_is_there(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "tabs", "size": 240 },
            { "column": [{ "mod": "bar", "size": 44 }, { "pages": true }] }
        ] }"#;
        let (view, _, cx) = open_with_layout(layout, cx);
        assert!(cx.debug_bounds("window buttons").is_none());
        assert_eq!(bounds_of("panel tabs", cx).origin, point(px(0.), px(0.)));
        assert_eq!(bounds_of("panel bar", cx).left(), px(240.));
        show_or_hide(&view, "tabs", cx);
        assert_eq!(bounds_of("panel bar", cx).origin, point(px(0.), px(0.)));
        show_or_hide(&view, "bar", cx);
        assert_eq!(bounds_of("pages", cx).origin, point(px(0.), px(0.)));
        // A press beside the buttons doesn't move the window.
        drag(point(px(78.), px(20.)), point(px(5.), px(5.)), cx);
        assert_eq!(count_moves(), 0);
    }

    #[gpui::test]
    fn messages_about_the_browser_are_only_above_the_page(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let panel = bounds_of("panel panel", cx);
        let pages = bounds_of("pages", cx);
        let problems = view.read_with(cx, |view, _| view.problems.clone());
        problems.update(cx, |problems, cx| {
            problems.set_notice("Something is special".into(), cx);
        });
        cx.run_until_parked();
        let notice = bounds_of("notice", cx);
        assert_eq!(notice.origin, pages.origin);
        assert_eq!(notice.size.width, pages.size.width);
        assert!(notice.size.height >= px(32.), "{notice:?}");
        assert_eq!(bounds_of("panel panel", cx), panel);
        // The page is below it, so nothing of a website is hidden.
        let pages_below = bounds_of("pages", cx);
        assert_eq!(pages_below.top(), notice.bottom());
        assert_eq!(pages_below.bottom(), pages.bottom());

        // Without pages, it must still be seen.
        view.update_in(cx, |view, window, cx| {
            show_layout(view, understand(r#"{ "mod": "panel" }"#), window, cx);
            cx.notify();
        });
        cx.run_until_parked();
        let notice = bounds_of("notice", cx);
        assert_eq!(notice.origin, point(px(0.), px(0.)));
        assert_eq!(bounds_of("panel panel", cx).top(), notice.bottom());
    }

    #[gpui::test]
    fn the_button_beside_an_error_copies_it_for_an_agent(cx: &mut TestAppContext) {
        let (view, _, cx) = open_with_layout(PANEL_AND_PAGES, cx);
        let problems = view.read_with(cx, |view, _| view.problems.clone());
        problems.update(cx, |problems, cx| {
            let panel = crate::problem_list::LoadResult {
                name: "panel".into(),
                problems: vec!["it broke at line 3".into()],
                ..Default::default()
            };
            problems.set_load_result(About::Panel("panel".into()), panel, cx);
            problems.set_notice("Something is special".into(), cx);
        });
        cx.run_until_parked();
        // Not beside a notice, which is no error.
        assert!(cx.debug_bounds("copy notice for agent").is_none());
        let error = bounds_of("mod-problems", cx);
        let button = bounds_of("copy mod-problems for agent", cx);
        assert!(error.contains(&button.origin) && error.contains(&button.bottom_right()));

        cx.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap();
        assert!(copied.contains("panel: it broke at line 3"), "{copied}");
        assert!(copied.contains("My setup folder is /setup."), "{copied}");
        // It still works after "Copied" has gone again.
        wait(2100, cx);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("nothing".into()));
        cx.simulate_click(button.center(), Modifiers::default());
        cx.run_until_parked();
        let again = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap();
        assert_eq!(again, copied);
    }

    const PEEKING: &str = "peeking panel";
    const HIDDEN_PANEL_AND_PAGES: &str = r#"{ "row": [
        { "mod": "panel", "size": 240, "hidden": true, "autoShowOnHoverIfHidden": true },
        { "pages": true }
    ] }"#;

    fn open_moving<'a>(
        layout: &str,
        cx: &'a mut TestAppContext,
    ) -> (Entity<WindowLayout>, &'a mut VisualTestContext) {
        let (view, _, cx) = open_with_layout(layout, cx);
        cx.update(|window, cx| {
            cx.set_reduce_motion(false);
            window.activate_window();
        });
        hover(ON_PAGE, cx);
        (view, cx)
    }

    fn hover(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
    }

    fn leave_to(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_event(gpui::MouseExitEvent {
            position: at,
            pressed_button: None,
            modifiers: Modifiers::default(),
        });
    }

    /// Lets time pass, and draws the frames that were asked for.
    fn wait(milliseconds: u64, cx: &mut VisualTestContext) {
        for _ in 0..milliseconds / 10 {
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(10));
            cx.update(|window, cx| window.simulate_next_frame(cx));
            cx.run_until_parked();
        }
    }

    const AT_LEFT_EDGE: Point<Pixels> = point(px(4.), px(300.));

    #[gpui::test]
    fn a_hidden_panel_slides_in_over_the_page_and_out_again(cx: &mut TestAppContext) {
        let (view, cx) = open_moving(HIDDEN_PANEL_AND_PAGES, cx);
        let pages = bounds_of("pages", cx);
        let draws = counter_in("panel", &view, cx);
        hover(AT_LEFT_EDGE, cx);
        let mut right_before = px(0.);
        for _ in 0..15 {
            wait(10, cx);
            let panel = bounds_of(PEEKING, cx);
            assert!(panel.right() > right_before && panel.right() < px(240.));
            assert_eq!(panel.size.width, px(240.));
            assert_eq!(bounds_of("pages", cx), pages);
            right_before = panel.right();
        }
        wait(50, cx);
        let panel = bounds_of(PEEKING, cx);
        assert_eq!(panel.origin, point(px(0.), px(0.)));
        assert_eq!(panel.size.height, pages.bottom());
        assert_eq!(bounds_of("panel panel", cx), panel);
        view.read_with(cx, |view, cx| {
            assert_eq!(view.panels_on_screen(cx).len(), 1);
        });
        // Nothing is drawn while it just stays.
        let before = redraws(&draws, cx);
        hover(IN_PANEL, cx);
        wait(2000, cx);
        assert_eq!(redraws(&draws, cx), before);

        hover(ON_PAGE, cx);
        wait(290, cx);
        assert_eq!(bounds_of(PEEKING, cx), panel);
        wait(100, cx);
        let right = bounds_of(PEEKING, cx).right();
        assert!(right > px(0.) && right < px(240.));
        // It comes back from there.
        hover(AT_LEFT_EDGE, cx);
        wait(10, cx);
        assert!(bounds_of(PEEKING, cx).right() > right);
        wait(200, cx);
        assert_eq!(bounds_of(PEEKING, cx), panel);
        hover(ON_PAGE, cx);
        wait(480, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        assert_eq!(bounds_of("pages", cx), pages);
    }

    #[gpui::test]
    fn a_fast_mouse_that_leaves_the_window_counts_until_it_goes_elsewhere(cx: &mut TestAppContext) {
        let (_, cx) = open_moving(HIDDEN_PANEL_AND_PAGES, cx);
        let outside = point(px(-300.), px(300.));
        leave_to(outside, cx);
        wait(1000, cx);
        assert_eq!(bounds_of(PEEKING, cx).left(), px(0.));
        // Only macOS knows that it moved on, above the window.
        let says = |position| where_mouse_is::tests::POSITION.with(|said| said.set(position));
        says(Some(point(px(-300.), px(-500.))));
        wait(540, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        says(None);
    }

    #[gpui::test]
    fn without_the_setting_nothing_peeks(cx: &mut TestAppContext) {
        let layout = HIDDEN_PANEL_AND_PAGES.replace(", \"autoShowOnHoverIfHidden\": true", "");
        let (_, cx) = open_moving(&layout, cx);
        hover(AT_LEFT_EDGE, cx);
        wait(300, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
    }

    #[gpui::test]
    fn every_edge_works(cx: &mut TestAppContext) {
        let auto = r#""hidden": true, "autoShowOnHoverIfHidden": true"#;
        let layout = format!(
            r#"{{ "column": [
                {{ "mod": "top", "size": 50, {auto} }},
                {{ "row": [{{ "pages": true }}, {{ "mod": "right", "size": 5000, "max": 150, {auto} }}] }},
                {{ "mod": "bottom", "size": 5, "min": 70, {auto} }}
            ] }}"#
        );
        let (_, cx) = open_moving(&layout, cx);
        let window = cx.update(|window, _| window.viewport_size());
        let pages = bounds_of("pages", cx);
        let middle = point(window.width / 2., window.height / 2.);
        for (at, origin, size) in [
            (
                point(middle.x, px(2.)),
                point(px(0.), px(0.)),
                gpui::size(window.width, px(50.)),
            ),
            (
                point(window.width - px(2.), middle.y),
                point(window.width - px(150.), px(0.)),
                gpui::size(px(150.), window.height),
            ),
            (
                point(middle.x, window.height - px(2.)),
                point(px(0.), window.height - px(70.)),
                gpui::size(window.width, px(70.)),
            ),
        ] {
            hover(at, cx);
            wait(200, cx);
            assert_eq!(bounds_of(PEEKING, cx), Bounds::new(origin, size));
            assert_eq!(bounds_of("pages", cx), pages);
            hover(middle, cx);
            wait(500, cx);
            assert!(cx.debug_bounds(PEEKING).is_none());
        }
    }

    #[gpui::test]
    fn showing_a_peeking_panel_docks_it_where_it_is(cx: &mut TestAppContext) {
        let (view, cx) = open_moving(HIDDEN_PANEL_AND_PAGES, cx);
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        let panel = bounds_of(PEEKING, cx);
        show_or_hide(&view, "panel", cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        assert_eq!(bounds_of("panel panel", cx), panel);
        assert_eq!(bounds_of("pages", cx).left(), px(240.));
        hover(ON_PAGE, cx);
        wait(1000, cx);
        assert_eq!(bounds_of("panel panel", cx), panel);

        // Hidden with the mouse over it, it stays away until the mouse goes to the edge.
        hover(IN_PANEL, cx);
        show_or_hide(&view, "panel", cx);
        wait(200, cx);
        hover(IN_PANEL, cx);
        wait(300, cx);
        assert!(cx.debug_bounds("panel panel").is_none());
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        assert_eq!(bounds_of(PEEKING, cx), panel);
        // One that was only peeking, with the mouse at the edge, which must leave that first.
        view.update(cx, |view, cx| {
            assert!(view.hide_docked_panel(DockedEntryToFind::WithMod("panel"), cx))
        });
        wait(200, cx);
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        assert_eq!(bounds_of("pages", cx).left(), px(0.));
    }

    #[gpui::test]
    fn a_press_on_the_page_ends_peeking_and_one_on_the_panel_does_not(cx: &mut TestAppContext) {
        let (view, cx) = open_moving(HIDDEN_PANEL_AND_PAGES, cx);
        let open = |cx: &mut VisualTestContext| {
            hover(ON_PAGE, cx);
            hover(AT_LEFT_EDGE, cx);
            wait(200, cx);
            assert_eq!(bounds_of(PEEKING, cx).left(), px(0.));
        };
        open(cx);
        press(IN_PANEL, cx);
        release(IN_PANEL, cx);
        wait(500, cx);
        assert!(cx.debug_bounds(PEEKING).is_some());
        assert!(page_is_focused(&view, cx));
        // A drag out of it keeps it there until the button is let go.
        press(IN_PANEL, cx);
        move_to(ON_PAGE, cx);
        wait(1000, cx);
        assert_eq!(bounds_of(PEEKING, cx).left(), px(0.));
        release(ON_PAGE, cx);
        wait(480, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());

        open(cx);
        press(ON_PAGE, cx);
        release(ON_PAGE, cx);
        wait(160, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        // Selecting text towards the edge, and letting go there.
        press(ON_PAGE, cx);
        for at in [AT_LEFT_EDGE, point(px(-50.), px(300.))] {
            move_to(at, cx);
            wait(200, cx);
        }
        release(point(px(-50.), px(300.)), cx);
        leave_to(point(px(-50.), px(300.)), cx);
        wait(200, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
    }

    #[gpui::test]
    fn typing_keeps_a_panel_open_until_escape(cx: &mut TestAppContext) {
        let (view, cx) = open_moving(HIDDEN_PANEL_AND_PAGES, cx);
        let [focus, focus_of_button] = cx.update(|_, cx| [(); 2].map(|()| cx.focus_handle()));
        let (field, button) = (focus.clone(), focus_of_button.clone());
        view.update(cx, |view, cx| {
            let panel = view.panels().next().unwrap().clone();
            let with_field = cx.new(|_| HasFieldAndButton { field, button });
            view.replace_view(&panel, with_field.into(), cx);
        });
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        let take_keyboard = |cx: &mut VisualTestContext| {
            cx.update(|window, cx| window.focus(&focus, cx));
            cx.run_until_parked();
        };
        take_keyboard(cx);
        hover(ON_PAGE, cx);
        wait(1000, cx);
        assert_eq!(bounds_of(PEEKING, cx).left(), px(0.));
        // When the page has it, the panel goes, also while the mouse is still.
        view.update_in(cx, |view, window, cx| view.focus_page(window, cx));
        cx.run_until_parked();
        wait(480, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());

        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        take_keyboard(cx);
        cx.simulate_keystrokes("escape");
        wait(20, cx);
        assert!(page_is_focused(&view, cx));
        wait(160, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());

        // You can't type in a button, so that doesn't hold it.
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        cx.update(|window, cx| window.focus(&focus_of_button, cx));
        cx.run_until_parked();
        hover(ON_PAGE, cx);
        wait(480, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
    }

    struct HasFieldAndButton {
        field: FocusHandle,
        button: FocusHandle,
    }

    impl Render for HasFieldAndButton {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let field = div().size_4().key_context("Input").track_focus(&self.field);
            let button = div().size_4().track_focus(&self.button);
            div().size_full().child(field).child(button)
        }
    }

    #[gpui::test]
    fn the_background_and_a_box_over_the_window_end_or_stop_peeking(cx: &mut TestAppContext) {
        let layout = HIDDEN_PANEL_AND_PAGES.replace(
            "\"row\"",
            r#""floating": [{ "mod": "box", "width": 200, "height": 100 }], "row""#,
        );
        let (view, cx) = open_moving(&layout, cx);
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        cx.deactivate_window();
        wait(170, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        hover(ON_PAGE, cx);
        wait(500, cx);

        view.update_in(cx, |view, window, cx| {
            view.open_floating_panel("box", window, cx)
        });
        cx.run_until_parked();
        hover(AT_LEFT_EDGE, cx);
        wait(300, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        view.update_in(cx, |view, window, cx| {
            view.close_floating_panel("floating box", window, cx);
        });
        cx.run_until_parked();
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        assert!(cx.debug_bounds(PEEKING).is_some());
        // So does a new layout.
        view.update_in(cx, |view, window, cx| {
            show_layout(view, understand(HIDDEN_PANEL_AND_PAGES), window, cx);
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds(PEEKING).is_none());
    }

    /// The same layout, with these floating panels.
    fn with_floating(layout: &str, floating: &str) -> String {
        layout.replacen('{', &format!(r#"{{ "floating": [{floating}], "#), 1)
    }

    fn open_floating(view: &Entity<WindowLayout>, mod_id: &str, cx: &mut VisualTestContext) {
        view.update_in(cx, |view, window, cx| {
            assert!(view.open_floating_panel(mod_id, window, cx));
        });
        cx.run_until_parked();
    }

    fn close_floating(view: &Entity<WindowLayout>, mod_id: &str, cx: &mut VisualTestContext) {
        view.update_in(cx, |view, window, cx| {
            let panel = view.find_floating_panel(mod_id).unwrap().panel.id.clone();
            view.close_floating_panel(&panel, window, cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    fn a_peeking_panel_stays_while_a_floating_panel_blocks_the_window(cx: &mut TestAppContext) {
        let layout = with_floating(
            HIDDEN_PANEL_AND_PAGES,
            r#"{ "mod": "box", "width": 200, "height": 100, "position": "bottomLeft" },
               { "mod": "next", "width": 200, "height": 100 },
               { "mod": "stays", "width": 200, "height": 100, "position": "topRight",
                 "closeOnClickOutside": false }"#,
        );
        let (view, cx) = open_moving(&layout, cx);
        let peek = |cx: &mut VisualTestContext| {
            hover(ON_PAGE, cx);
            hover(AT_LEFT_EDGE, cx);
            wait(200, cx);
            assert_eq!(bounds_of(PEEKING, cx).left(), px(0.));
        };
        peek(cx);
        hover(ON_PAGE, cx);
        // In the middle of the wait, and without another move of the mouse.
        wait(200, cx);
        open_floating(&view, "box", cx);
        wait(1000, cx);
        hover(ON_PAGE + point(px(10.), px(0.)), cx);
        wait(1000, cx);
        let panel = bounds_of(PEEKING, cx);
        assert_eq!(panel.left(), px(0.));
        // One that takes its place holds it too, and so does either in the background.
        open_floating(&view, "next", cx);
        wait(1000, cx);
        cx.deactivate_window();
        wait(1000, cx);
        assert_eq!(bounds_of(PEEKING, cx), panel);
        assert!(cx.debug_bounds("floating panel").is_some());
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        // The usual wait starts when it closes, though the mouse is still.
        close_floating(&view, "next", cx);
        wait(290, cx);
        assert_eq!(bounds_of(PEEKING, cx), panel);
        wait(190, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());

        // An action still hides it, and the floating panel stays open.
        peek(cx);
        open_floating(&view, "box", cx);
        view.update(cx, |view, cx| {
            assert!(view.hide_docked_panel(DockedEntryToFind::WithMod("panel"), cx))
        });
        wait(1000, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        assert!(cx.debug_bounds("floating panel").is_some());
        close_floating(&view, "box", cx);

        // One that lets you use the page doesn't hold it.
        peek(cx);
        open_floating(&view, "stays", cx);
        hover(ON_PAGE, cx);
        wait(480, cx);
        assert!(cx.debug_bounds(PEEKING).is_none());
        assert!(cx.debug_bounds("floating panel").is_some());
    }

    #[gpui::test]
    fn a_floating_panel_in_a_corner_is_beside_what_peeks(cx: &mut TestAppContext) {
        let auto = r#""hidden": true, "autoShowOnHoverIfHidden": true"#;
        let boxes = ["topLeft", "topRight", "bottomLeft", "bottomRight", "center"];
        let floating = boxes.map(|position| {
            format!(
                r#"{{ "mod": "{position}", "width": 200, "height": 100, "position": "{position}",
                     "closeOnClickOutside": false }}"#
            )
        });
        let layout = format!(
            r#"{{ "column": [
                {{ "mod": "top", "size": 100, {auto} }},
                {{ "row": [
                    {{ "mod": "left", "size": 240, {auto} }},
                    {{ "pages": true }},
                    {{ "mod": "right", "size": 150, {auto} }}
                ] }},
                {{ "mod": "bottom", "size": 70, {auto} }}
            ] }}"#
        );
        let (view, cx) = open_moving(&with_floating(&layout, &floating.join(",")), cx);
        let window = cx.update(|window, _| window.viewport_size());
        let middle = point(window.width / 2., window.height / 2.);
        let place_of = |position: &str, cx: &mut VisualTestContext| {
            open_floating(&view, position, cx);
            let place = bounds_of("floating panel", cx);
            close_floating(&view, position, cx);
            place
        };
        let alone = boxes.map(|position| place_of(position, cx));
        let none = point(px(0.), px(0.));
        for (at, [top_left, top_right, bottom_left, bottom_right]) in [
            (point(px(2.), middle.y), {
                let moved = point(px(240.), px(0.));
                [moved, none, moved, none]
            }),
            (point(window.width - px(2.), middle.y), {
                let moved = point(px(-150.), px(0.));
                [none, moved, none, moved]
            }),
            (point(middle.x, px(2.)), {
                let moved = point(px(0.), px(100.));
                [moved, moved, none, none]
            }),
            (point(middle.x, window.height - px(2.)), {
                let moved = point(px(0.), px(-70.));
                [none, none, moved, moved]
            }),
        ] {
            hover(at, cx);
            wait(200, cx);
            assert!(cx.debug_bounds(PEEKING).is_some());
            let moved = [top_left, top_right, bottom_left, bottom_right, none];
            for ((position, alone), moved) in boxes.iter().zip(alone).zip(moved) {
                let expected = Bounds::new(alone.origin + moved, alone.size);
                assert_eq!(place_of(position, cx), expected, "{position}");
            }
            hover(middle, cx);
            wait(500, cx);
            assert!(cx.debug_bounds(PEEKING).is_none());
        }
    }

    /// Fills its panel with one colour.
    struct PaintedPanel(u32);

    impl Render for PaintedPanel {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().bg(rgb(self.0))
        }
    }

    #[gpui::test]
    fn a_floating_panel_at_full_page_stays_like_the_page_and_what_peeks_goes_over_it(
        cx: &mut TestAppContext,
    ) {
        let floating =
            r#"{ "mod": "glance", "position": "fullPage", "closeOnClickOutside": false }"#;
        let (view, cx) = open_moving(&with_floating(HIDDEN_PANEL_AND_PAGES, floating), cx);
        open_floating(&view, "glance", cx);
        view.update(cx, |view, cx| {
            let panel = view
                .panels()
                .find(|panel| panel.mod_id == "glance")
                .unwrap();
            let painted = cx.new(|_| PaintedPanel(0xff0000));
            view.mod_views.insert(panel.id.clone(), painted.into());
            cx.notify();
        });
        cx.run_until_parked();
        let pages = bounds_of("pages", cx);
        assert_eq!(bounds_of("floating panel", cx), pages);
        hover(AT_LEFT_EDGE, cx);
        for _ in 0..20 {
            wait(10, cx);
            assert_eq!(bounds_of("floating panel", cx), pages);
        }
        let peeking = bounds_of(PEEKING, cx);
        assert!(peeking.right() > pages.left() + px(100.), "{peeking:?}");
        // The one on top is the last that was drawn there.
        let on_top = cx.update(|window, _| {
            let at = point(pages.left() + px(50.), pages.center().y).scale(window.scale_factor());
            let quads = window.painted_quads();
            let mut quads = quads.iter().filter(|quad| quad.bounds.contains(&at));
            let seen = quads.rfind(|quad| !quad.background.is_transparent());
            gpui::Rgba::from(seen.unwrap().background.as_solid().unwrap())
        });
        assert_ne!(
            on_top,
            rgb(0xff0000),
            "the panel that peeks should be over it"
        );
    }

    #[gpui::test]
    fn a_floating_panel_in_a_corner_can_go_under_what_peeks(cx: &mut TestAppContext) {
        let floating = r#"{ "mod": "corner", "position": "topLeft", "width": 200, "height": 100,
            "closeOnClickOutside": false, "whenAnotherPanelSlidesOver": "goesUnderPanel" }"#;
        let (view, cx) = open_moving(&with_floating(HIDDEN_PANEL_AND_PAGES, floating), cx);
        open_floating(&view, "corner", cx);
        let alone = bounds_of("floating panel", cx);
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        assert!(cx.debug_bounds(PEEKING).is_some());
        assert_eq!(bounds_of("floating panel", cx), alone);
    }

    #[gpui::test]
    fn a_floating_panel_moves_with_the_edge_of_a_panel_that_slides(cx: &mut TestAppContext) {
        let layout = with_floating(
            HIDDEN_PANEL_AND_PAGES,
            r#"{ "mod": "box", "width": 200, "height": 100, "position": "bottomLeft" },
               { "mod": "wide", "width": 600, "height": 100, "position": "bottomLeft" }"#,
        );
        let (view, cx) = open_moving(&layout, cx);
        let edge_of_panel = |cx: &mut VisualTestContext| {
            let panel = cx.debug_bounds("panel panel");
            panel.map_or(px(0.), |panel| panel.right())
        };
        let left_of_box = |cx: &mut VisualTestContext| bounds_of("floating panel", cx).left();
        let space = SPACE_AROUND_PANEL_IN_CORNER;
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        open_floating(&view, "box", cx);
        let beside_panel = bounds_of("floating panel", cx);
        assert_eq!(beside_panel.left(), px(240.) + space);
        // Docking what peeks moves nothing.
        show_or_hide(&view, "panel", cx);
        assert_eq!(bounds_of("pages", cx).left(), px(240.));
        assert_eq!(bounds_of("floating panel", cx), beside_panel);

        // Out, and in again.
        for end in [px(0.), px(240.)] {
            show_or_hide(&view, "panel", cx);
            wait(80, cx);
            let edge = edge_of_panel(cx);
            assert!(edge > px(0.) && edge < px(240.), "{edge}");
            assert!((left_of_box(cx) - edge - space).abs() <= px(1.));
            wait(120, cx);
            assert_eq!(edge_of_panel(cx), end);
            assert_eq!(left_of_box(cx), end + space);
        }
        close_floating(&view, "box", cx);

        // One that doesn't fit beside it covers it, at any moment of the slide.
        let width = cx.update(|window, _| window.viewport_size().width);
        let height = px(600.);
        cx.simulate_resize(gpui::size(px(700.), height));
        show_or_hide(&view, "panel", cx);
        wait(200, cx);
        hover(point(px(600.), px(300.)), cx);
        hover(AT_LEFT_EDGE, cx);
        open_floating(&view, "wide", cx);
        for _ in 0..20 {
            let wide = bounds_of("floating panel", cx);
            assert_eq!((wide.left(), wide.size.width), (space, px(600.)));
            wait(10, cx);
        }
        assert_eq!(edge_of_panel(cx), px(240.));
        // It moves beside it as soon as there is room.
        cx.simulate_resize(gpui::size(width.max(px(900.)), height));
        assert_eq!(left_of_box(cx), px(240.) + space);
    }

    #[gpui::test]
    fn a_docked_panel_slides_and_the_page_is_resized_once(cx: &mut TestAppContext) {
        let layout = r#"{ "row": [
            { "mod": "left", "size": 200 },
            { "column": [{ "mod": "top", "size": 50 }, { "mod": "middle", "size": 60 }, { "pages": true }] },
            { "size": 150, "column": [{ "mod": "right" }] }
        ] }"#;
        let (view, cx) = open_moving(layout, cx);
        let pages = bounds_of("pages", cx);
        let window_width = cx.update(|window, _| window.viewport_size().width);
        let names = ["panel left", "panel right", "panel top"];
        let docked = names.map(|name| bounds_of(name, cx));
        let on_screen = |view: &Entity<WindowLayout>, cx: &mut VisualTestContext| {
            view.read_with(cx, |view, cx| view.panels_on_screen(cx).len())
        };

        // The page has all the space at once, and the panel goes out over it.
        show_or_hide(&view, "left", cx);
        assert_eq!(on_screen(&view, cx), 3);
        let mut right_before = docked[0].right() + px(1.);
        for _ in 0..15 {
            let panel = bounds_of("panel left", cx);
            assert_eq!(panel.size, docked[0].size);
            assert!(panel.right() < right_before && panel.right() > px(0.));
            assert_eq!(bounds_of("pages", cx).left(), px(0.));
            assert!(cx.debug_bounds(PEEKING).is_none());
            right_before = panel.right();
            wait(10, cx);
        }
        wait(10, cx);
        assert!(cx.debug_bounds("panel left").is_none());

        // Coming back, the page is only resized at the end. Turning back goes on from there.
        show_or_hide(&view, "left", cx);
        assert_eq!(on_screen(&view, cx), 4);
        wait(50, cx);
        let on_the_way = bounds_of("panel left", cx).right();
        assert!(on_the_way > px(0.) && on_the_way < px(200.));
        show_or_hide(&view, "left", cx);
        assert_eq!(bounds_of("panel left", cx).right(), on_the_way);
        wait(20, cx);
        assert!(bounds_of("panel left", cx).right() < on_the_way);
        show_or_hide(&view, "left", cx);
        wait(50, cx);
        assert_eq!(bounds_of("pages", cx).left(), px(0.));
        wait(150, cx);
        assert_eq!(bounds_of("pages", cx), pages);
        assert_eq!(bounds_of("panel left", cx), docked[0]);

        // One that isn't as long as the edge stays in its own place. The column goes with the
        // only panel in it. Two can move at the same time.
        show_or_hide(&view, "top", cx);
        show_or_hide(&view, "right", cx);
        wait(80, cx);
        let (right, top) = (bounds_of("panel right", cx), bounds_of("panel top", cx));
        assert_eq!(right.size, docked[1].size);
        assert!(right.left() > docked[1].left() && right.left() < window_width);
        assert_eq!(bounds_of("pages", cx).right(), window_width);
        assert_eq!(top.left(), docked[2].left());
        assert!(top.bottom() > px(0.) && top.bottom() < px(50.));
        wait(80, cx);
        assert!(cx.debug_bounds("panel right").is_none());
        show_or_hide(&view, "right", cx);
        show_or_hide(&view, "top", cx);
        wait(200, cx);
        assert_eq!(names.map(|name| bounds_of(name, cx)), docked);

        // One that touches no edge is gone at once.
        show_or_hide(&view, "middle", cx);
        assert!(cx.debug_bounds("panel middle").is_none());
        // A slow frame doesn't make it jump.
        show_or_hide(&view, "left", cx);
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(150));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        assert!(bounds_of("panel left", cx).right() > px(190.));
    }

    #[gpui::test]
    fn messages_stay_above_a_peeking_panel(cx: &mut TestAppContext) {
        let (view, cx) = open_moving(HIDDEN_PANEL_AND_PAGES, cx);
        let problems = view.read_with(cx, |view, _| view.problems.clone());
        problems.update(cx, |problems, cx| {
            problems.set_notice("Something is special".into(), cx);
        });
        cx.run_until_parked();
        let notice = bounds_of("notice", cx);
        hover(AT_LEFT_EDGE, cx);
        wait(200, cx);
        assert_eq!(bounds_of("notice", cx), notice);
        // The one on top is the last that was drawn there.
        let seen = cx.update(|window, _| {
            let at = notice.origin + point(px(100.), px(5.));
            let at = at.scale(window.scale_factor());
            let quads = window.painted_quads();
            let mut quads = quads.iter().filter(|quad| quad.bounds.contains(&at));
            let seen = quads.rfind(|quad| !quad.background.is_transparent());
            seen.unwrap().background.as_solid().unwrap()
        });
        assert_eq!(gpui::Rgba::from(seen), rgb(0xdbeafe));
    }
}
