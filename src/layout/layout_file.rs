//! Understands the text of `layout.json`. The format is in plans/05-ui.md.

use crate::{actions::ActionToRun, mod_finder::TextFile};
use gpui::{Axis, Pixels, Size, px, size};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{collections::HashSet, path::PathBuf};

/// A layout that makes sense, and what was wrong on the way to it.
pub struct ChosenLayout {
    pub(super) tree: LayoutTree,
    /// What you add to the menu bar.
    pub menu: MenuItems,
    /// The file it came from, or `None` if it couldn't be used.
    pub file: Option<PathBuf>,
    /// Why it couldn't.
    pub error: Option<String>,
    /// About settings that were ignored.
    pub warnings: Vec<String>,
}

/// A spot in the layout for one mod.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    /// Different for every panel.
    pub id: String,
    pub mod_id: String,
    /// Whether the browser draws nothing around it, so that it is as large as what the mod
    /// draws. Only a floating one can be.
    pub is_frameless: bool,
}

/// What `layout.json` adds to the menus that can have items of yours, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuItems {
    pub tabs: Vec<MenuItem>,
    pub mods: Vec<MenuItem>,
}

/// Nobody has looked at whether its action exists.
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub title: String,
    pub runs: ActionToRun,
}

/// A panel that is drawn over everything else, when someone opens it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FloatingPanel {
    pub panel: Panel,
    /// With its header. `None` if it is frameless.
    pub size: Option<Size<Pixels>>,
    pub position: FloatingPosition,
    /// Otherwise it stays, and what is behind it can be used.
    pub closes_on_click_outside: bool,
    /// `whenAnotherPanelSlidesOver`: a panel that slides in over the page, such as with
    /// `autoShowOnHoverIfHidden`, goes over this one. Otherwise this one is above everything,
    /// and one in a corner moves aside.
    pub goes_under_panel_that_slides_in: bool,
}

/// `whenAnotherPanelSlidesOver` in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum WhenAnotherPanelSlidesOver {
    GoesUnderPanel,
    MovesWithPanel,
}

/// The middle is that of the window, and the corners are those of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum FloatingPosition {
    #[default]
    Center,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    /// Exactly over the page area, without a frame. The mod draws what is over the page,
    /// such as a box with another tab's page in it.
    FullPage,
}

const NAMES_OF_POSITIONS: &str = "\"center\", \"topLeft\", \"topRight\", \"bottomLeft\", \
     \"bottomRight\" or \"fullPage\"";

/// If the file makes no sense, the page gets the whole window, so there is always something to
/// show.
pub fn choose_layout(TextFile { path: file, text }: TextFile) -> ChosenLayout {
    let path = file.display();
    match text.and_then(|text| understand_layout(&text)) {
        Ok(UnderstoodLayout {
            tree,
            menu,
            warnings,
        }) => {
            let warnings = warnings.iter().map(|warning| format!("{path}: {warning}"));
            ChosenLayout {
                tree,
                menu,
                error: None,
                warnings: warnings.collect(),
                file: Some(file),
            }
        }
        Err(error) => ChosenLayout {
            tree: LayoutTree::with_only_pages(),
            menu: MenuItems::default(),
            error: Some(format!("Layout error in {path}: {error}")),
            warnings: Vec::new(),
            file: None,
        },
    }
}

impl ChosenLayout {
    /// As if the file had nothing of these mods: no panels, and no menu items.
    pub fn without_mods(mut self, is_left_out: impl Fn(&str) -> bool) -> Self {
        self.tree.remove_panels(|panel| is_left_out(&panel.mod_id));
        for items in [&mut self.menu.tabs, &mut self.menu.mods] {
            items.retain(|item| {
                let (mod_id, _) = item.runs.action.split_once('.').unwrap_or_default();
                !is_left_out(mod_id)
            });
        }
        self
    }
}

/// Where an entry is in [`LayoutTree::entries`].
pub(super) type EntryIndex = usize;

pub(super) struct LayoutTree {
    pub entries: Vec<Entry>,
    pub root: EntryIndex,
    /// In the order of the file.
    pub floating: Vec<FloatingPanel>,
    /// How round the corners of the page are. 0 for square.
    pub corner_radius_of_pages: Pixels,
}

pub(super) struct Entry {
    pub shows: Shows,
    /// How long it is along its row or column. Without one, it shares the space
    /// that is left.
    pub size: Option<Pixels>,
    /// What `layout.json` says, for when `size` was dragged and should go back.
    pub size_in_file: Option<Pixels>,
    /// How much of the space that is left it gets, compared with the others.
    pub share: f32,
    pub min: Option<Pixels>,
    pub max: Option<Pixels>,
    pub resizable: bool,
    pub hidden: bool,
    /// Whether it comes in over the pages when the mouse is at its edge. Only a panel that
    /// touched one when the file was read.
    pub shows_at_edge_if_hidden: bool,
}

/// A side of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeOfWindow {
    Left,
    Right,
    Top,
    Bottom,
}

impl EdgeOfWindow {
    /// Of a row or column whose first or last entry touches it.
    pub fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Top | Self::Bottom => Axis::Vertical,
        }
    }

    /// Whether the first entry touches it, and not the last.
    pub fn is_at_start(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

/// The line between two entries of a row or column, which is along an edge of something in one
/// of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LineAlongEdge {
    pub split: EntryIndex,
    pub before: EntryIndex,
    pub after: EntryIndex,
}

/// What a panel sees at one of its edges.
#[derive(Clone, Debug, PartialEq)]
pub enum WhatIsBeside {
    Pages,
    /// By its ID.
    Panel(String),
    /// Mods aren't told which.
    Terminal,
    /// A row or column with more than one entry along that edge.
    Several,
}

pub(super) enum Shows {
    Split {
        axis: Axis,
        children: Vec<EntryIndex>,
    },
    Mod(Panel),
    /// By its `terminalId`.
    Terminal(String),
    Pages,
}

/// A docked entry that can be shown and hidden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DockedEntryToFind<'a> {
    /// Of several with this mod, the first in the file.
    WithMod(&'a str),
    WithTerminal(&'a str),
}

impl Shows {
    /// Of a row or column.
    pub fn axis(&self) -> Option<Axis> {
        match self {
            Self::Split { axis, .. } => Some(*axis),
            _ => None,
        }
    }

    /// A row or column without anything in it.
    fn is_nothing(&self) -> bool {
        matches!(self, Self::Split { children, .. } if children.is_empty())
    }

    pub fn children(&self) -> &[EntryIndex] {
        match self {
            Self::Split { children, .. } => children,
            _ => &[],
        }
    }
}

impl LayoutTree {
    /// Every panel, including hidden and floating ones.
    pub fn panels(&self) -> impl Iterator<Item = &Panel> {
        let in_entries = self.entries.iter().filter_map(|entry| match &entry.shows {
            Shows::Mod(panel) => Some(panel),
            _ => None,
        });
        in_entries.chain(self.floating.iter().map(|floating| &floating.panel))
    }

    /// If nothing is left, the page gets the whole window.
    fn remove_panels(&mut self, is_removed: impl Fn(&Panel) -> bool) {
        self.floating
            .retain(|floating| !is_removed(&floating.panel));
        // What is in a row or column comes before it.
        for index in 0..self.entries.len() {
            let children = self.entries[index].shows.children().to_vec();
            let left = children
                .into_iter()
                .filter(|&child| !self.entries[child].shows.is_nothing());
            let left: Vec<_> = left.collect();
            match &mut self.entries[index].shows {
                Shows::Split { children, .. } => *children = left,
                Shows::Mod(panel) if is_removed(panel) => {
                    self.entries[index].shows = Shows::Split {
                        axis: Axis::Horizontal,
                        children: Vec::new(),
                    };
                }
                Shows::Mod(_) | Shows::Terminal(_) | Shows::Pages => {}
            }
        }
        if self.entries[self.root].shows.is_nothing() {
            let only_pages = Self::with_only_pages();
            self.entries = only_pages.entries;
            self.root = only_pages.root;
        }
    }

    /// Every panel that isn't floating or hidden, and isn't in something hidden.
    pub fn panels_on_screen(&self) -> Vec<&Panel> {
        let mut panels = Vec::new();
        self.add_panels_on_screen_in(self.root, &mut panels);
        panels
    }

    fn add_panels_on_screen_in<'a>(&'a self, entry: EntryIndex, panels: &mut Vec<&'a Panel>) {
        let entry = &self.entries[entry];
        match &entry.shows {
            _ if entry.hidden => {}
            Shows::Pages | Shows::Terminal(_) => {}
            Shows::Mod(panel) => panels.push(panel),
            Shows::Split { children, .. } => {
                for &child in children {
                    self.add_panels_on_screen_in(child, panels);
                }
            }
        }
    }

    /// Every terminal in a row or column, hidden or not, in the order of the file.
    pub fn terminal_ids(&self) -> Vec<String> {
        let terminals = self.entries.iter().filter_map(|entry| match &entry.shows {
            Shows::Terminal(id) => Some(id.clone()),
            _ => None,
        });
        terminals.collect()
    }

    pub fn with_only_pages() -> Self {
        let pages = Entry {
            shows: Shows::Pages,
            size: None,
            size_in_file: None,
            share: 1.,
            min: None,
            max: None,
            resizable: true,
            hidden: false,
            shows_at_edge_if_hidden: false,
        };
        Self {
            entries: vec![pages],
            root: 0,
            floating: Vec::new(),
            corner_radius_of_pages: Pixels::ZERO,
        }
    }

    /// The entries of a row or column that take up space.
    pub fn visible_among(&self, children: &[EntryIndex]) -> Vec<EntryIndex> {
        let visible = children.iter().copied();
        visible.filter(|&child| self.takes_space(child)).collect()
    }

    /// A row or column in which everything is hidden takes none either.
    pub fn takes_space(&self, entry: EntryIndex) -> bool {
        let entry = &self.entries[entry];
        !entry.hidden
            && match &entry.shows {
                Shows::Mod(_) | Shows::Terminal(_) | Shows::Pages => true,
                Shows::Split { children, .. } => {
                    children.iter().any(|&child| self.takes_space(child))
                }
            }
    }

    /// The side of the window that a panel touches when it is docked. Hidden entries beside it
    /// aren't in the way. Of several sides, the one across its own row or column wins.
    pub fn find_edge_that_a_panel_touches(&self, panel: EntryIndex) -> Option<EdgeOfWindow> {
        use EdgeOfWindow::{Bottom, Left, Right, Top};
        let path = self.find_path_to(panel)?;
        let axis_around = |entry: EntryIndex| match &self.entries[entry].shows {
            Shows::Split { axis, children } => Some((*axis, children)),
            _ => None,
        };
        let touches = |edge: EdgeOfWindow| {
            let mut has_a_row_or_column_across = false;
            for pair in path.windows(2) {
                let Some((axis, children)) = axis_around(pair[0]) else {
                    return false;
                };
                if axis != edge.axis() {
                    continue;
                }
                has_a_row_or_column_across = true;
                let children = children.iter().copied();
                let place = children.clone().position(|child| child == pair[1]);
                let is_in_the_way = match edge.is_at_start() {
                    true => children
                        .take(place.unwrap_or_default())
                        .any(|child| self.takes_space(child)),
                    false => children
                        .rev()
                        .take_while(|&child| child != pair[1])
                        .any(|child| self.takes_space(child)),
                };
                if is_in_the_way {
                    return false;
                }
            }
            has_a_row_or_column_across
        };
        let around_it = path.iter().rev().nth(1)?;
        let (own_axis, _) = axis_around(*around_it)?;
        let (own, others) = match own_axis {
            Axis::Horizontal => ([Left, Right], [Top, Bottom]),
            Axis::Vertical => ([Top, Bottom], [Left, Right]),
        };
        // One that is alone in its row or column touches both ends of it, so it isn't at either.
        let is_alone = own.iter().all(|&edge| touches(edge));
        let in_order = match is_alone {
            true => [others, own],
            false => [own, others],
        };
        in_order.into_iter().flatten().find(|&edge| touches(edge))
    }

    /// The hidden panels that come in when the mouse is at their edge: for each edge, the
    /// first in the file.
    pub fn find_hidden_panels_that_show_at_edges(&self) -> Vec<(EntryIndex, EdgeOfWindow)> {
        let mut found: Vec<(EntryIndex, EdgeOfWindow)> = Vec::new();
        // Panels are in the order of the file, because each is added before what is around it.
        for (index, entry) in self.entries.iter().enumerate() {
            if entry.shows_at_edge_if_hidden
                && !self.is_docked_on_screen(index)
                && let Some(edge) = self.find_edge_that_a_panel_touches(index)
                && !found.iter().any(|(_, taken)| *taken == edge)
            {
                found.push((index, edge));
            }
        }
        found
    }

    pub fn has_panels_that_show_at_edges(&self) -> bool {
        let mut entries = self.entries.iter();
        entries.any(|entry| entry.shows_at_edge_if_hidden)
    }

    /// Whether neither it nor anything around it is hidden.
    pub fn is_docked_on_screen(&self, panel: EntryIndex) -> bool {
        let path = self.find_path_to(panel).unwrap_or_default();
        path.iter().all(|&entry| !self.entries[entry].hidden)
    }

    /// The entry that decides how far a panel reaches from this edge into the window: itself,
    /// or the row or column that it is in.
    pub fn find_entry_with_length_from(
        &self,
        edge: EdgeOfWindow,
        panel: EntryIndex,
    ) -> Option<EntryIndex> {
        let path = self.find_path_to(panel)?;
        let mut pairs = path.windows(2).rev();
        let is_across = |pair: &&[EntryIndex]| matches!(&self.entries[pair[0]].shows, Shows::Split { axis, .. } if *axis == edge.axis());
        Some(pairs.find(is_across)?[1])
    }

    /// Where a hidden panel would be docked: the row or column that is on screen now, and the
    /// entry in it that comes back with the panel, which is the panel itself or what is around
    /// it. `None` if it isn't hidden, or is alone in the window.
    pub fn find_place_of_hidden_panel(
        &self,
        panel: EntryIndex,
    ) -> Option<(EntryIndex, EntryIndex)> {
        let path = self.find_path_to(panel)?;
        let pair = path.windows(2).find(|pair| !self.takes_space(pair[1]))?;
        self.takes_space(pair[0]).then_some((pair[0], pair[1]))
    }

    /// What is beside an entry at one of its edges. `None` where it is at the edge of the
    /// window. Hidden entries are skipped, unless `include_hidden`. The entry itself may be
    /// hidden, such as a panel that slides in.
    pub fn find_what_is_beside(
        &self,
        entry: EntryIndex,
        edge: EdgeOfWindow,
        include_hidden: bool,
    ) -> Option<WhatIsBeside> {
        let counts = |child: EntryIndex| include_hidden || self.takes_space(child);
        let path = self.find_path_to(entry)?;
        for pair in path.windows(2).rev() {
            let Shows::Split { axis, children } = &self.entries[pair[0]].shows else {
                continue;
            };
            if *axis != edge.axis() {
                continue;
            }
            let place = children.iter().position(|&child| child == pair[1])?;
            let next = match edge.is_at_start() {
                true => children[..place].iter().rev().find(|&&child| counts(child)),
                false => children[place + 1..].iter().find(|&&child| counts(child)),
            };
            if let Some(&next) = next {
                return Some(self.describe_side_of(next, edge, include_hidden));
            }
        }
        None
    }

    /// The line that one edge of an entry lies on, as on screen: the row or column that has
    /// the line, and the two entries in it on either side. The entry itself, or a row or column
    /// that it is at the edge of, is one of them. `None` where it is at the edge of the window,
    /// or if it isn't on screen.
    pub fn find_line_along_edge(
        &self,
        entry: EntryIndex,
        edge: EdgeOfWindow,
    ) -> Option<LineAlongEdge> {
        let path = self.find_path_to(entry)?;
        if !path.iter().all(|&on_path| self.takes_space(on_path)) {
            return None;
        }
        for pair in path.windows(2).rev() {
            let Shows::Split { axis, children } = &self.entries[pair[0]].shows else {
                continue;
            };
            if *axis != edge.axis() {
                continue;
            }
            let visible = self.visible_among(children);
            let place = visible.iter().position(|&child| child == pair[1])?;
            let beside = match edge.is_at_start() {
                true => place.checked_sub(1),
                false => Some(place + 1).filter(|&next| next < visible.len()),
            };
            if let Some(beside) = beside {
                let (before, after) = (place.min(beside), place.max(beside));
                return Some(LineAlongEdge {
                    split: pair[0],
                    before: visible[before],
                    after: visible[after],
                });
            }
        }
        None
    }

    /// The part of `entry` that faces back across `edge`.
    fn describe_side_of(
        &self,
        entry: EntryIndex,
        edge: EdgeOfWindow,
        include_hidden: bool,
    ) -> WhatIsBeside {
        match &self.entries[entry].shows {
            Shows::Pages => WhatIsBeside::Pages,
            Shows::Mod(panel) => WhatIsBeside::Panel(panel.id.clone()),
            Shows::Terminal(_) => WhatIsBeside::Terminal,
            Shows::Split { axis, children } => {
                let children: Vec<_> = match include_hidden {
                    true => children.clone(),
                    false => self.visible_among(children),
                };
                let facing = match (*axis == edge.axis(), edge.is_at_start()) {
                    (true, true) => children.last(),
                    (true, false) => children.first(),
                    (false, _) if children.len() == 1 => children.first(),
                    (false, _) => None,
                };
                match facing {
                    Some(&child) => self.describe_side_of(child, edge, include_hidden),
                    None => WhatIsBeside::Several,
                }
            }
        }
    }

    fn find_path_to(&self, entry: EntryIndex) -> Option<Vec<EntryIndex>> {
        let mut path = Vec::new();
        self.add_path_to(&|found| found == entry, self.root, &mut path)
            .then_some(path)
    }

    /// The docked panel with this mod or terminal, hidden or not.
    pub fn find_docked_entry(&self, wanted: DockedEntryToFind) -> Option<EntryIndex> {
        self.find_path_to_docked_entry(wanted)?.last().copied()
    }

    /// Shows a panel, and everything that it is in.
    pub fn show_panel(&mut self, panel: EntryIndex) {
        for entry in self.find_path_to(panel).unwrap_or_default() {
            self.entries[entry].hidden = false;
        }
    }

    pub fn hide_panel(&mut self, panel: EntryIndex) {
        self.entries[panel].hidden = true;
    }

    /// The entry is last, after every row and column that it is in.
    fn find_path_to_docked_entry(&self, wanted: DockedEntryToFind) -> Option<Vec<EntryIndex>> {
        let is_wanted = |entry: EntryIndex| match (&self.entries[entry].shows, wanted) {
            (Shows::Mod(panel), DockedEntryToFind::WithMod(mod_id)) => panel.mod_id == mod_id,
            (Shows::Terminal(id), DockedEntryToFind::WithTerminal(wanted)) => id == wanted,
            _ => false,
        };
        let mut path = Vec::new();
        self.add_path_to(&is_wanted, self.root, &mut path)
            .then_some(path)
    }

    fn add_path_to(
        &self,
        is_wanted: &dyn Fn(EntryIndex) -> bool,
        entry: EntryIndex,
        path: &mut Vec<EntryIndex>,
    ) -> bool {
        path.push(entry);
        let is_found = is_wanted(entry)
            || match &self.entries[entry].shows {
                Shows::Mod(_) | Shows::Terminal(_) | Shows::Pages => false,
                Shows::Split { children, .. } => children
                    .iter()
                    .any(|&child| self.add_path_to(is_wanted, child, path)),
            };
        if !is_found {
            path.pop();
        }
        is_found
    }

    /// Whether a panel with this mod is in a row or column, hidden or not.
    pub fn has_docked_panel(&self, mod_id: &str) -> bool {
        let wanted = DockedEntryToFind::WithMod(mod_id);
        self.find_path_to_docked_entry(wanted).is_some()
    }

    /// Whether web pages have an area on screen.
    pub fn shows_pages(&self) -> bool {
        self.shows_pages_in(self.root)
    }

    /// Whether they have one in this entry.
    pub fn shows_pages_in(&self, entry: EntryIndex) -> bool {
        let entry = &self.entries[entry];
        !entry.hidden
            && match &entry.shows {
                Shows::Pages => true,
                Shows::Mod(_) | Shows::Terminal(_) => false,
                Shows::Split { children, .. } => {
                    children.iter().any(|&child| self.shows_pages_in(child))
                }
            }
    }
}

#[derive(Deserialize)]
struct EntryInFile {
    row: Option<Vec<EntryInFile>>,
    column: Option<Vec<EntryInFile>>,
    r#mod: Option<String>,
    pages: Option<Value>,
    #[serde(rename = "terminalId")]
    terminal_id: Option<String>,
    id: Option<String>,
    size: Option<f32>,
    min: Option<f32>,
    max: Option<f32>,
    resizable: Option<bool>,
    hidden: Option<bool>,
    #[serde(rename = "cornerRadius")]
    corner_radius: Option<f32>,
    #[serde(rename = "autoShowOnHoverIfHidden")]
    auto_show_on_hover_if_hidden: Option<bool>,
    /// Only in the first entry, like `menu`.
    floating: Option<Vec<FloatingPanelInFile>>,
    menu: Option<MenusInFile>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Deserialize)]
struct FloatingPanelInFile {
    r#mod: Option<String>,
    /// Only to say that terminals don't float.
    #[serde(rename = "terminalId")]
    terminal_id: Option<Value>,
    id: Option<String>,
    width: Option<f32>,
    height: Option<f32>,
    position: Option<Value>,
    frameless: Option<bool>,
    #[serde(rename = "closeOnClickOutside")]
    close_on_click_outside: Option<bool>,
    #[serde(rename = "whenAnotherPanelSlidesOver")]
    when_another_panel_slides_over: Option<Value>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Deserialize)]
struct MenusInFile {
    tabs: Option<Vec<MenuItemInFile>>,
    mods: Option<Vec<MenuItemInFile>>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Deserialize)]
struct MenuItemInFile {
    title: Option<String>,
    action: Option<String>,
    arguments: Option<Value>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

struct UnderstoodLayout {
    tree: LayoutTree,
    menu: MenuItems,
    warnings: Vec<String>,
}

fn understand_layout(text: &str) -> Result<UnderstoodLayout, String> {
    let mut root: EntryInFile = serde_json::from_str(text).map_err(|error| error.to_string())?;
    // For editors and agents.
    root.unknown.remove("$schema");
    let floating = root.floating.take().unwrap_or_default();
    let menu = root.menu.take();
    let mut reader = LayoutReader::default();
    let root = reader.add(root, "the first entry")?;
    let floating = floating.into_iter().enumerate().map(|(index, panel)| {
        let location = format!("entry {} of \"floating\"", index + 1);
        reader.read_floating_panel(panel, &location)
    });
    let floating = floating.collect::<Result<_, _>>()?;
    let menu = menu.map(|menu| reader.read_menus(menu)).transpose()?;
    let mut tree = LayoutTree {
        entries: reader.entries,
        root,
        floating,
        corner_radius_of_pages: reader.corner_radius_of_pages,
    };
    let mut warnings = reader.warnings;
    for (index, location) in reader.places_that_show_at_edges {
        if tree.find_edge_that_a_panel_touches(index).is_none() {
            tree.entries[index].shows_at_edge_if_hidden = false;
            warnings.push(format!(
                "{location}: \"autoShowOnHoverIfHidden\" is ignored, because this panel touches no \
                 side of the window. It must be first or last in its \"row\" or \"column\""
            ));
        }
    }
    Ok(UnderstoodLayout {
        tree,
        menu: menu.unwrap_or_default(),
        warnings,
    })
}

#[derive(Default)]
struct LayoutReader {
    entries: Vec<Entry>,
    warnings: Vec<String>,
    ids: HashSet<String>,
    /// Apart from those of panels, because they are of something else.
    terminal_ids: HashSet<String>,
    has_pages: bool,
    corner_radius_of_pages: Pixels,
    /// The panels with that setting, and where each is in the file.
    places_that_show_at_edges: Vec<(EntryIndex, String)>,
}

impl LayoutReader {
    /// `location` is where the entry is in the file, for messages.
    fn add(&mut self, entry: EntryInFile, location: &str) -> Result<EntryIndex, String> {
        for name in entry.unknown.keys() {
            self.warn_about_unknown_setting(name, location);
        }
        for (name, is_there) in [
            ("floating", entry.floating.is_some()),
            ("menu", entry.menu.is_some()),
        ] {
            if is_there {
                self.warnings.push(format!(
                    "{location}: \"{name}\" only works beside the first \"row\" or \"column\", so \
                     it is ignored"
                ));
            }
        }
        let size = read_length("size", entry.size, location)?;
        let corner_radius = read_length("cornerRadius", entry.corner_radius, location)?;
        let min = read_length("min", entry.min, location)?;
        let max = read_length("max", entry.max, location)?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(format!("{location}: \"min\" is larger than \"max\""));
        }
        let is_terminal = entry.terminal_id.is_some();
        if is_terminal && entry.id.is_some() {
            self.warnings.push(format!(
                "{location}: \"id\" is ignored, because \"terminalId\" names the terminal"
            ));
        }
        let id = match is_terminal {
            true => None,
            false => entry.id.or_else(|| entry.r#mod.clone()),
        };
        if let Some(id) = &id {
            self.add_id(id)?;
        }
        let what = (
            entry.row,
            entry.column,
            entry.r#mod,
            entry.pages,
            entry.terminal_id,
        );
        let shows = match what {
            (Some(row), None, None, None, None) => {
                self.add_split(Axis::Horizontal, row, "row", location)?
            }
            (None, Some(column), None, None, None) => {
                self.add_split(Axis::Vertical, column, "column", location)?
            }
            (None, None, Some(mod_id), None, None) => Shows::Mod(Panel {
                id: id.unwrap_or_else(|| mod_id.clone()),
                mod_id,
                is_frameless: false,
            }),
            (None, None, None, Some(pages), None) => {
                self.read_pages(&pages, location)?;
                self.corner_radius_of_pages = corner_radius.unwrap_or_default();
                Shows::Pages
            }
            (None, None, None, None, Some(terminal_id)) => {
                self.add_terminal_id(&terminal_id, location)?;
                Shows::Terminal(terminal_id)
            }
            _ => {
                return Err(format!(
                    "{location}: needs exactly one of \"row\", \"column\", \"mod\", \"pages\" or \
                     \"terminalId\""
                ));
            }
        };
        if corner_radius.is_some() && !matches!(shows, Shows::Pages) {
            self.warnings.push(format!(
                "{location}: \"cornerRadius\" only works beside \"pages\", so it is ignored. A \
                 mod rounds its own corners"
            ));
        }
        let mut shows_at_edge_if_hidden = entry.auto_show_on_hover_if_hidden.unwrap_or(false);
        if shows_at_edge_if_hidden && !matches!(shows, Shows::Mod(_) | Shows::Terminal(_)) {
            shows_at_edge_if_hidden = false;
            self.warnings.push(format!(
                "{location}: \"autoShowOnHoverIfHidden\" only works for a \"mod\" or a \
                 \"terminalId\", so it is ignored"
            ));
        }
        if shows_at_edge_if_hidden {
            let index = self.entries.len();
            self.places_that_show_at_edges
                .push((index, location.into()));
        }
        self.entries.push(Entry {
            shows,
            size,
            size_in_file: size,
            share: 1.,
            min,
            max,
            resizable: entry.resizable.unwrap_or(true),
            hidden: entry.hidden.unwrap_or(false),
            shows_at_edge_if_hidden,
        });
        Ok(self.entries.len() - 1)
    }

    fn add_terminal_id(&mut self, id: &str, location: &str) -> Result<(), String> {
        if id.trim().is_empty() {
            return Err(format!(
                "{location}: \"terminalId\" needs a name, such as \"main\""
            ));
        }
        match self.terminal_ids.insert(id.into()) {
            true => Ok(()),
            false => Err(format!(
                "two entries have the terminalId \"{id}\". The same ID is the same terminal, so \
                 give one of them another"
            )),
        }
    }

    fn add_id(&mut self, id: &str) -> Result<(), String> {
        match self.ids.insert(id.into()) {
            true => Ok(()),
            false => Err(format!(
                "two entries have the id \"{id}\". Give one of them another \"id\""
            )),
        }
    }

    fn read_floating_panel(
        &mut self,
        panel: FloatingPanelInFile,
        location: &str,
    ) -> Result<FloatingPanel, String> {
        for name in panel.unknown.keys() {
            self.warn_about_unknown_setting(name, location);
        }
        if panel.terminal_id.is_some() {
            return Err(format!(
                "{location}: a terminal can't float. Put {{ \"terminalId\": … }} in a \"row\" or \
                 \"column\""
            ));
        }
        let mod_id = panel
            .r#mod
            .ok_or_else(|| format!("{location}: needs a \"mod\""))?;
        let read = |name, length| match read_length(name, length, location)? {
            Some(length) if length > px(0.) => Ok(length),
            _ => Err(format!(
                "{location}: needs a \"width\" and a \"height\", in pixels, such as 440"
            )),
        };
        let position = match panel.position {
            None => FloatingPosition::default(),
            Some(position) => serde_json::from_value(position)
                .map_err(|_| format!("{location}: \"position\" must be {NAMES_OF_POSITIONS}"))?,
        };
        let fills_pages = position == FloatingPosition::FullPage;
        if fills_pages {
            for (name, given) in [
                ("width", panel.width.is_some()),
                ("height", panel.height.is_some()),
                ("frameless", panel.frameless.is_some()),
            ] {
                if given {
                    self.warnings.push(format!(
                        "{location}: \"{name}\" is ignored, because a panel at \"fullPage\" is as \
                         large as the page area, and has no frame"
                    ));
                }
            }
        }
        // One at `fullPage` has no frame either, but the layout gives it its size, the page area.
        let is_frameless = !fills_pages && panel.frameless.unwrap_or(false);
        let size = match is_frameless {
            false if fills_pages => None,
            false => Some(size(
                read("width", panel.width)?,
                read("height", panel.height)?,
            )),
            true => {
                for (name, length) in [("width", panel.width), ("height", panel.height)] {
                    if length.is_some() {
                        self.warnings.push(format!(
                            "{location}: \"{name}\" is ignored, because a frameless panel is as \
                             large as what its mod draws. Set it in the mod"
                        ));
                    }
                }
                None
            }
        };
        let goes_under_panel_that_slides_in = self.read_when_another_panel_slides_over(
            panel.when_another_panel_slides_over,
            position,
            location,
        )?;
        // Different from the usual one, so that a mod can be in a row and float too.
        let id = panel.id.unwrap_or_else(|| format!("floating {mod_id}"));
        self.add_id(&id)?;
        Ok(FloatingPanel {
            panel: Panel {
                id,
                mod_id,
                is_frameless,
            },
            size,
            position,
            closes_on_click_outside: panel.close_on_click_outside.unwrap_or(true),
            goes_under_panel_that_slides_in,
        })
    }

    /// A panel at `fullPage` goes under, because it is like the page. One in the middle is above,
    /// and one in a corner moves with the panel, unless the file says that they go under.
    fn read_when_another_panel_slides_over(
        &mut self,
        given: Option<Value>,
        position: FloatingPosition,
        location: &str,
    ) -> Result<bool, String> {
        let Some(given) = given else {
            return Ok(position == FloatingPosition::FullPage);
        };
        let given: WhenAnotherPanelSlidesOver = serde_json::from_value(given).map_err(|_| {
            format!(
                "{location}: \"whenAnotherPanelSlidesOver\" must be \"goesUnderPanel\" or \
                     \"movesWithPanel\""
            )
        })?;
        let can_move = !matches!(
            position,
            FloatingPosition::Center | FloatingPosition::FullPage
        );
        if given == WhenAnotherPanelSlidesOver::MovesWithPanel && !can_move {
            self.warnings.push(format!(
                "{location}: \"movesWithPanel\" is ignored, because only a panel in a corner \
                 moves aside. This one goes under the panel"
            ));
        }
        Ok(given == WhenAnotherPanelSlidesOver::GoesUnderPanel || !can_move)
    }

    fn read_menus(&mut self, menus: MenusInFile) -> Result<MenuItems, String> {
        for name in menus.unknown.keys() {
            self.warnings.push(format!(
                "\"menu\": there is no menu \"{name}\" that can have items, only \"tabs\" and \
                 \"mods\", so it is ignored"
            ));
        }
        Ok(MenuItems {
            tabs: self.read_menu("tabs", menus.tabs)?,
            mods: self.read_menu("mods", menus.mods)?,
        })
    }

    fn read_menu(
        &mut self,
        menu: &str,
        items: Option<Vec<MenuItemInFile>>,
    ) -> Result<Vec<MenuItem>, String> {
        let items = items.unwrap_or_default().into_iter().enumerate();
        let items = items.map(|(index, item)| {
            let location = format!("entry {} of \"{menu}\" in \"menu\"", index + 1);
            for name in item.unknown.keys() {
                self.warn_about_unknown_setting(name, &location);
            }
            let is_there = |text: &String| !text.trim().is_empty();
            let (Some(title), Some(action)) =
                (item.title.filter(is_there), item.action.filter(is_there))
            else {
                return Err(format!("{location}: needs a \"title\" and an \"action\""));
            };
            let arguments = item.arguments.unwrap_or_default();
            if !matches!(arguments, Value::Null | Value::Object(_)) {
                return Err(format!(
                    "{location}: \"arguments\" is an object, such as {{ \"text\": \"github.com\" }}"
                ));
            }
            Ok(MenuItem {
                title,
                runs: ActionToRun { action, arguments },
            })
        });
        items.collect()
    }

    fn add_split(
        &mut self,
        axis: Axis,
        children: Vec<EntryInFile>,
        name: &str,
        location: &str,
    ) -> Result<Shows, String> {
        if children.is_empty() {
            return Err(format!("{location}: \"{name}\" has nothing in it"));
        }
        let children = children.into_iter().enumerate().map(|(index, child)| {
            let location = format!("entry {} of the {name} in {location}", index + 1);
            self.add(child, &location)
        });
        Ok(Shows::Split {
            axis,
            children: children.collect::<Result<_, _>>()?,
        })
    }

    fn read_pages(&mut self, pages: &Value, location: &str) -> Result<(), String> {
        match pages {
            Value::Bool(true) => {}
            Value::Object(settings) => {
                for name in settings.keys() {
                    self.warn_about_unknown_setting(name, location);
                }
            }
            _ => return Err(format!("{location}: \"pages\" must be true")),
        }
        if self.has_pages {
            return Err("there can be only one \"pages\" entry".into());
        }
        self.has_pages = true;
        Ok(())
    }

    fn warn_about_unknown_setting(&mut self, name: &str, location: &str) {
        self.warnings.push(format!(
            "{location}: \"{name}\" is not a setting this browser knows, so it is ignored"
        ));
    }
}

fn read_length(name: &str, length: Option<f32>, location: &str) -> Result<Option<Pixels>, String> {
    match length {
        Some(length) if !length.is_finite() || length < 0. => Err(format!(
            "{location}: \"{name}\" must be a number of pixels, 0 or more"
        )),
        length => Ok(length.map(px)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> TextFile {
        TextFile {
            path: path.into(),
            text: Ok(text.into()),
        }
    }

    /// The panels' IDs and mods.
    fn choose(yours: &str) -> (Vec<(String, String)>, ChosenLayout) {
        let layout = choose_layout(file("yours", yours));
        let panels = layout.tree.panels().cloned();
        let panels = panels.map(|panel| (panel.id, panel.mod_id)).collect();
        (panels, layout)
    }

    #[test]
    fn a_panel_is_named_after_its_mod_unless_it_has_an_id() {
        let (panels, layout) = choose(
            r#"{ "column": [
                { "mod": "tabs" },
                { "row": [{ "mod": "tabs", "id": "more-tabs", "hidden": true }, { "pages": true }] }
            ] }"#,
        );
        let expected = [("tabs", "tabs"), ("more-tabs", "tabs")];
        assert_eq!(panels, expected.map(|(id, name)| (id.into(), name.into())));
        assert!(layout.error.is_none());
        assert!(layout.warnings.is_empty());
    }

    #[test]
    fn a_layout_with_a_mistake_is_refused_and_only_the_page_is_shown() {
        for (yours, expected) in [
            ("", "line 1"),
            (
                "{ \"row\": [\n  { \"mod\": \"a\" }\n  { \"pages\": true }\n] }",
                "line 3",
            ),
            ("[]", "invalid"),
            ("{}", "exactly one of"),
            (r#"{ "mod": "a", "pages": true }"#, "exactly one of"),
            (
                r#"{ "row": [{ "size": 10 }] }"#,
                "entry 1 of the row in the first entry",
            ),
            (r#"{ "row": [] }"#, "nothing in it"),
            (
                r#"{ "row": [{ "mod": "a" }], "row": [{ "mod": "b" }] }"#,
                "duplicate",
            ),
            (
                r#"{ "row": [{ "mod": "a" }, { "mod": "a" }] }"#,
                "the id \"a\"",
            ),
            (
                r#"{ "row": [{ "mod": "a" }, { "mod": "b", "id": "a" }] }"#,
                "the id \"a\"",
            ),
            (
                r#"{ "row": [{ "pages": true }, { "pages": true }] }"#,
                "only one \"pages\"",
            ),
            (r#"{ "pages": false }"#, "must be true"),
            (r#"{ "mod": "a", "size": "240" }"#, "line 1"),
            (r#"{ "mod": "a", "size": -1 }"#, "\"size\""),
            (r#"{ "mod": "a", "max": 1e300 }"#, "line 1"),
            (r#"{ "mod": "a", "min": 20, "max": 10 }"#, "larger than"),
            (
                r#"{ "mod": "a", "floating": [{ "width": 1, "height": 1 }] }"#,
                "entry 1 of \"floating\": needs a \"mod\"",
            ),
            (
                r#"{ "mod": "a", "floating": [{ "mod": "b", "width": 9 }] }"#,
                "\"height\", in pixels",
            ),
            (
                r#"{ "mod": "a", "floating": [{ "mod": "b", "width": 0, "height": 9 }] }"#,
                "needs a \"width\"",
            ),
            (
                r#"{ "mod": "a", "floating": [{ "mod": "b", "width": 9, "height": 9 },
                    { "mod": "b", "width": 9, "height": 9 }] }"#,
                "the id \"floating b\"",
            ),
            (
                r#"{ "mod": "a", "floating": [{ "mod": "b", "id": "a", "width": 9, "height": 9 }] }"#,
                "the id \"a\"",
            ),
            (
                r#"{ "mod": "a", "menu": { "tabs": [{ "title": "A", "action": "a.b" }, { "title": "B" }] } }"#,
                "entry 2 of \"tabs\" in \"menu\": needs a \"title\" and an \"action\"",
            ),
            (
                r#"{ "mod": "a", "menu": { "mods": [{ "title": " ", "action": "a.b" }] } }"#,
                "entry 1 of \"mods\"",
            ),
            (
                r#"{ "mod": "a", "menu": { "mods": [{ "title": "A", "action": "a.b", "arguments": 5 }] } }"#,
                "\"arguments\" is an object",
            ),
            (r#"{ "mod": "a", "menu": [] }"#, "line 1"),
            (
                r#"{ "mod": "a", "floating": [{ "mod": "b", "width": 9, "height": 9, "position": "top" }] }"#,
                "\"position\" must be \"center\", \"topLeft\"",
            ),
            (
                r#"{ "mod": "a", "floating": [{ "mod": "b", "frameless": "yes" }] }"#,
                "line 1",
            ),
        ] {
            let (panels, layout) = choose(yours);
            assert!(panels.is_empty() && layout.tree.shows_pages(), "{yours}");
            let error = layout.error.expect(yours);
            assert!(error.starts_with("Layout error in yours: "));
            assert!(error.contains(expected), "{error}");
            assert_eq!(layout.file, None);
        }
    }

    #[test]
    fn a_mod_can_be_in_a_row_and_float_too() {
        let (panels, layout) = choose(
            r#"{
                "row": [{ "mod": "a" }, { "pages": true }],
                "floating": [
                    { "mod": "a", "width": 440, "height": 520 },
                    { "mod": "a", "id": "small", "width": 100, "height": 100 }
                ]
            }"#,
        );
        assert!(layout.error.is_none() && layout.warnings.is_empty());
        let expected = [("a", "a"), ("floating a", "a"), ("small", "a")];
        assert_eq!(panels, expected.map(|(id, name)| (id.into(), name.into())));
        assert_eq!(layout.tree.panels_on_screen().len(), 1);
        let first = &layout.tree.floating[0];
        assert_eq!(first.size, Some(size(px(440.), px(520.))));
        assert_eq!(first.position, FloatingPosition::Center);
        assert!(first.closes_on_click_outside && !first.panel.is_frameless);
        assert_eq!(layout.menu, MenuItems::default());
    }

    #[test]
    fn a_panel_at_full_page_needs_no_size_and_has_no_frame() {
        let (_, layout) = choose(
            r#"{ "pages": true, "floating": [
                { "mod": "a", "position": "fullPage", "closeOnClickOutside": false },
                { "mod": "b", "position": "fullPage", "width": 9, "frameless": false }
            ] }"#,
        );
        assert!(layout.error.is_none());
        let [a, b] = &layout.tree.floating[..] else {
            panic!("there are two");
        };
        for panel in [a, b] {
            assert_eq!(panel.position, FloatingPosition::FullPage);
            assert!(panel.goes_under_panel_that_slides_in);
            // The layout gives it the page area, so the mod doesn't decide its size.
            assert!(!panel.panel.is_frameless && panel.size.is_none());
        }
        assert!(!a.closes_on_click_outside && b.closes_on_click_outside);
        assert_eq!(layout.warnings.len(), 2, "{:?}", layout.warnings);
        assert!(layout.warnings[0].contains("\"width\" is ignored"));
        assert!(layout.warnings[1].contains("\"frameless\" is ignored"));
    }

    #[test]
    fn a_panel_says_what_happens_when_another_slides_over_it() {
        let (_, layout) = choose(
            r#"{ "pages": true, "floating": [
                { "mod": "a", "position": "topLeft", "width": 9, "height": 9 },
                { "mod": "b", "position": "topLeft", "width": 9, "height": 9,
                  "whenAnotherPanelSlidesOver": "goesUnderPanel" },
                { "mod": "c", "width": 9, "height": 9 },
                { "mod": "d", "width": 9, "height": 9, "whenAnotherPanelSlidesOver": "goesUnderPanel" },
                { "mod": "e", "position": "fullPage", "whenAnotherPanelSlidesOver": "movesWithPanel" }
            ] }"#,
        );
        assert!(layout.error.is_none(), "{:?}", layout.error);
        let goes_under = |index: usize| layout.tree.floating[index].goes_under_panel_that_slides_in;
        assert_eq!(
            (0..5).map(goes_under).collect::<Vec<_>>(),
            [false, true, false, true, true]
        );
        assert_eq!(layout.warnings.len(), 1, "{:?}", layout.warnings);
        assert!(layout.warnings[0].contains("\"movesWithPanel\" is ignored"));
        let (_, layout) = choose(
            r#"{ "pages": true, "floating": [
                { "mod": "a", "width": 9, "height": 9, "whenAnotherPanelSlidesOver": "under" }
            ] }"#,
        );
        assert!(layout.error.unwrap().contains("must be \"goesUnderPanel\""));
    }

    #[test]
    fn a_frameless_panel_has_no_size_and_can_stay_in_a_corner() {
        let (_, layout) = choose(
            r#"{ "pages": true, "floating": [
                { "mod": "a", "frameless": true, "position": "bottomLeft", "closeOnClickOutside": false },
                { "mod": "b", "frameless": true, "width": 9 }
            ] }"#,
        );
        assert!(layout.error.is_none());
        let [a, b] = &layout.tree.floating[..] else {
            panic!("there are two");
        };
        assert!(a.panel.is_frameless && a.size.is_none() && !a.closes_on_click_outside);
        assert_eq!(a.position, FloatingPosition::BottomLeft);
        assert!(b.size.is_none() && b.closes_on_click_outside);
        assert_eq!(layout.warnings.len(), 1);
        assert!(layout.warnings[0].contains("entry 2 of \"floating\": \"width\" is ignored"));
    }

    #[test]
    fn menus_keep_the_order_of_their_items() {
        let (_, layout) = choose(
            r#"{ "pages": true, "menu": {
                "tabs": [
                    { "title": "Z", "action": "a.z" },
                    { "title": "A", "action": "a.a", "arguments": { "text": "x" } }
                ],
                "history": 5
            } }"#,
        );
        let tabs = layout.menu.tabs.iter();
        let tabs: Vec<_> = tabs
            .map(|item| (&*item.title, &*item.runs.action, &item.runs.arguments))
            .collect();
        let arguments = serde_json::json!({ "text": "x" });
        assert_eq!(tabs, [("Z", "a.z", &Value::Null), ("A", "a.a", &arguments)]);
        assert!(layout.menu.mods.is_empty() && layout.error.is_none());
        assert_eq!(layout.warnings.len(), 1);
        assert!(layout.warnings[0].contains("no menu \"history\""));
    }

    #[test]
    fn unknown_settings_are_ignored_with_a_warning() {
        let (panels, layout) = choose(
            r#"{ "row": [
                { "mod": "a", "colour": "red" },
                { "pages": { "header": "pane-header" }, "menu": {}, "floating": [] }
            ] }"#,
        );
        assert_eq!(panels, [("a".into(), "a".into())]);
        assert!(layout.error.is_none());
        assert_eq!(layout.warnings.len(), 4);
        for (warning, name) in layout
            .warnings
            .iter()
            .zip(["colour", "floating", "menu", "header"])
        {
            assert!(warning.contains(&format!("\"{name}\"")), "{warning}");
        }
    }

    #[test]
    fn the_page_has_square_corners_unless_it_has_a_corner_radius() {
        let (_, square) = choose(r#"{ "row": [{ "mod": "a" }, { "pages": true }] }"#);
        assert_eq!(square.tree.corner_radius_of_pages, px(0.));
        let (_, round) =
            choose(r#"{ "row": [{ "mod": "a" }, { "pages": true, "cornerRadius": 10 }] }"#);
        assert_eq!(round.tree.corner_radius_of_pages, px(10.));
        assert!(round.warnings.is_empty(), "{:?}", round.warnings);
        let (_, beside_mod) =
            choose(r#"{ "row": [{ "mod": "a", "cornerRadius": 10 }, { "pages": true }] }"#);
        assert_eq!(beside_mod.tree.corner_radius_of_pages, px(0.));
        assert!(beside_mod.warnings[0].contains("only works beside \"pages\""));
        let (_, negative) = choose(r#"{ "pages": true, "cornerRadius": -1 }"#);
        assert!(negative.error.unwrap().contains("\"cornerRadius\" must be"));
    }

    #[test]
    fn pages_can_be_left_out() {
        let (panels, layout) = choose(r#"{ "mod": "a" }"#);
        assert_eq!(panels.len(), 1);
        assert!(layout.error.is_none());
        assert!(!layout.tree.shows_pages());
    }

    #[test]
    fn mods_can_be_left_out() {
        let file_with_mods = |name: &str| {
            let text = r#"{ "row": [
                { "mod": "a" },
                { "column": [{ "mod": "b" }, { "mod": "b", "id": "c" }] },
                PAGES
              ],
              "floating": [{ "mod": "b", "id": "d", "width": 9, "height": 9 }],
              "menu": { "tabs": [
                { "title": "A", "action": "a.go" }, { "title": "B", "action": "b.go" }
              ] } }"#;
            file("yours", &text.replace("PAGES", name))
        };
        let pages = r#"{ "pages": true }"#;
        let layout = choose_layout(file_with_mods(pages)).without_mods(|mod_id| mod_id == "b");
        let panels: Vec<_> = layout.tree.panels().map(|panel| &*panel.id).collect();
        assert_eq!(panels, ["a"]);
        assert_eq!(layout.tree.panels_on_screen().len(), 1);
        assert_eq!(
            layout.tree.entries[layout.tree.root].shows.children().len(),
            2
        );
        assert_eq!(layout.menu.tabs.len(), 1);
        assert!(layout.tree.shows_pages());

        let nothing = choose_layout(file_with_mods(r#"{ "mod": "e" }"#)).without_mods(|_| true);
        assert!(nothing.tree.shows_pages() && nothing.tree.panels().count() == 0);
    }

    #[test]
    fn with_no_usable_layout_the_page_is_still_shown() {
        let missing = TextFile {
            path: "yours".into(),
            text: Err("No such file".into()),
        };
        for (file, expected) in [(file("yours", "{"), "EOF"), (missing, "No such file")] {
            let layout = choose_layout(file);
            assert!(layout.tree.shows_pages() && layout.tree.panels().count() == 0);
            assert_eq!(layout.file, None);
            assert!(layout.error.unwrap().contains(expected));
        }
    }

    fn edge_of(mod_id: &str, layout: &str) -> Option<EdgeOfWindow> {
        let (_, layout) = choose(layout);
        assert_eq!(layout.error, None);
        let tree = layout.tree;
        tree.find_edge_that_a_panel_touches(
            tree.find_docked_entry(DockedEntryToFind::WithMod(mod_id))
                .unwrap(),
        )
    }

    #[test]
    fn a_panel_touches_the_edge_that_nothing_is_before() {
        use EdgeOfWindow::{Bottom, Left, Right, Top};
        let in_row =
            r#"{ "row": [{ "mod": "a" }, { "mod": "b" }, { "pages": true }, { "mod": "c" }] }"#;
        let in_column =
            r#"{ "column": [{ "mod": "a" }, { "mod": "b" }, { "pages": true }, { "mod": "c" }] }"#;
        let nested = r#"{ "row": [
            { "column": [{ "mod": "a" }, { "mod": "b" }, { "mod": "c" }], "size": 200 },
            { "column": [{ "mod": "bar", "size": 40 }, { "pages": true }] },
            { "row": [{ "mod": "inner" }, { "mod": "outer" }] }
        ] }"#;
        let behind_hidden = r#"{ "row": [
            { "mod": "a", "hidden": true },
            { "column": [{ "mod": "b", "hidden": true }] },
            { "mod": "c" }, { "pages": true }
        ] }"#;
        for (layout, expected) in [
            (in_row, [("a", Some(Left)), ("b", None), ("c", Some(Right))]),
            (
                in_column,
                [("a", Some(Top)), ("b", None), ("c", Some(Bottom))],
            ),
            // The middle one only touches the side of the column.
            (
                nested,
                [("a", Some(Top)), ("b", Some(Left)), ("c", Some(Bottom))],
            ),
            (
                nested,
                [("bar", Some(Top)), ("inner", None), ("outer", Some(Right))],
            ),
            (
                behind_hidden,
                [("a", Some(Left)), ("b", Some(Left)), ("c", Some(Left))],
            ),
        ] {
            for (mod_id, edge) in expected {
                assert_eq!(edge_of(mod_id, layout), edge, "{mod_id} in {layout}");
            }
        }
        assert_eq!(edge_of("a", r#"{ "mod": "a" }"#), None);
    }

    #[test]
    fn a_panel_knows_what_is_beside_it_at_each_edge() {
        use WhatIsBeside::{Pages, Panel, Several};
        // The Arc config: strips around the page, and a sidebar beside them.
        let (_, layout) = choose(
            r#"{ "row": [
                { "mod": "tabs", "hidden": true },
                { "column": [
                    { "mod": "frame", "id": "frame-top" },
                    { "row": [{ "pages": true }, { "mod": "frame", "id": "frame-right" }] },
                    { "mod": "frame", "id": "frame-bottom" }
                ] }
            ] }"#,
        );
        let tree = layout.tree;
        let beside_with = |id: &str, include_hidden: bool| {
            let is_it =
                |entry: &&Entry| matches!(&entry.shows, Shows::Mod(panel) if panel.id == id);
            let entry = tree.entries.iter().position(|entry| is_it(&entry)).unwrap();
            let edges = [
                EdgeOfWindow::Left,
                EdgeOfWindow::Right,
                EdgeOfWindow::Top,
                EdgeOfWindow::Bottom,
            ];
            edges.map(|edge| tree.find_what_is_beside(entry, edge, include_hidden))
        };
        let beside = |id: &str| beside_with(id, true);
        let panel = |id: &str| Some(Panel(id.into()));
        // With hidden ones, as in the file.
        assert_eq!(beside("tabs"), [None, Some(Several), None, None]);
        assert_eq!(
            beside("frame-top"),
            [panel("tabs"), None, None, Some(Several)]
        );
        assert_eq!(
            beside("frame-right"),
            [Some(Pages), None, panel("frame-top"), panel("frame-bottom")]
        );
        assert_eq!(
            beside("frame-bottom"),
            [panel("tabs"), None, Some(Several), None]
        );
        // As on screen. A hidden panel itself still knows where it would be, to slide in there.
        let on_screen = |id: &str| beside_with(id, false);
        assert_eq!(on_screen("frame-top"), [None, None, None, Some(Several)]);
        assert_eq!(on_screen("frame-bottom"), [None, None, Some(Several), None]);
        assert_eq!(on_screen("tabs"), [None, Some(Several), None, None]);
    }

    #[test]
    fn only_the_first_hidden_panel_at_an_edge_shows_there() {
        let (_, layout) = choose(
            r#"{ "row": [
                { "mod": "a", "hidden": true },
                { "mod": "b", "hidden": true, "autoShowOnHoverIfHidden": true },
                { "mod": "c", "hidden": true, "autoShowOnHoverIfHidden": true },
                { "pages": true },
                { "mod": "shown", "autoShowOnHoverIfHidden": true },
                { "mod": "d", "hidden": true, "autoShowOnHoverIfHidden": true }
            ] }"#,
        );
        assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
        let tree = layout.tree;
        let found = tree.find_hidden_panels_that_show_at_edges();
        let expected = [("b", EdgeOfWindow::Left), ("d", EdgeOfWindow::Right)];
        let expected = expected.map(|(id, edge)| {
            (
                tree.find_docked_entry(DockedEntryToFind::WithMod(id))
                    .unwrap(),
                edge,
            )
        });
        assert_eq!(found, expected);
    }

    #[test]
    fn a_panel_that_touches_no_edge_can_not_show_there() {
        let (_, layout) = choose(
            r#"{ "row": [
                { "mod": "a" },
                { "mod": "b", "autoShowOnHoverIfHidden": true, "hidden": true },
                { "pages": true, "autoShowOnHoverIfHidden": true }
            ] }"#,
        );
        let [of_pages, of_panel] = &layout.warnings[..] else {
            panic!("{:?}", layout.warnings);
        };
        assert!(of_pages.contains("entry 3 of the row") && of_pages.contains("only works for"));
        assert!(of_panel.contains("entry 2 of the row") && of_panel.contains("no side"));
        assert!(!layout.tree.has_panels_that_show_at_edges());
    }
}
