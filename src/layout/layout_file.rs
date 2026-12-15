//! Understands the text of `layout.json`. The format is in docs/05-ui.md.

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
    /// The file it came from, or `None` if none could be used.
    pub file: Option<PathBuf>,
    /// Why files before that one were refused.
    pub errors: Vec<String>,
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
}

const NAMES_OF_POSITIONS: &str =
    "\"center\", \"topLeft\", \"topRight\", \"bottomLeft\" or \"bottomRight\"";

/// Uses the first file that makes sense. If none does, the page gets the whole
/// window, so there is always something to show.
pub fn choose_layout(files: Vec<TextFile>) -> ChosenLayout {
    let mut errors = Vec::new();
    for TextFile { path: file, text } in files {
        let path = file.display();
        match text.and_then(|text| understand_layout(&text)) {
            Ok(UnderstoodLayout {
                tree,
                menu,
                warnings,
            }) => {
                let warnings = warnings.iter().map(|warning| format!("{path}: {warning}"));
                return ChosenLayout {
                    tree,
                    menu,
                    errors,
                    warnings: warnings.collect(),
                    file: Some(file),
                };
            }
            Err(error) => errors.push(format!("Layout error in {path}: {error}")),
        }
    }
    ChosenLayout {
        tree: LayoutTree::with_only_pages(),
        menu: MenuItems::default(),
        file: None,
        errors,
        warnings: Vec::new(),
    }
}

/// Where an entry is in [`LayoutTree::entries`].
pub(super) type EntryIndex = usize;

pub(super) struct LayoutTree {
    pub entries: Vec<Entry>,
    pub root: EntryIndex,
    /// In the order of the file.
    pub floating: Vec<FloatingPanel>,
}

pub(super) struct Entry {
    pub shows: Shows,
    /// How long it is along its row or column. Without one, it shares the space
    /// that is left.
    pub size: Option<Pixels>,
    /// How much of the space that is left it gets, compared with the others.
    pub share: f32,
    pub min: Option<Pixels>,
    pub max: Option<Pixels>,
    pub resizable: bool,
    pub hidden: bool,
}

pub(super) enum Shows {
    Split {
        axis: Axis,
        children: Vec<EntryIndex>,
    },
    Mod(Panel),
    Pages,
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
            Shows::Pages => {}
            Shows::Mod(panel) => panels.push(panel),
            Shows::Split { children, .. } => {
                for &child in children {
                    self.add_panels_on_screen_in(child, panels);
                }
            }
        }
    }

    pub fn with_only_pages() -> Self {
        let pages = Entry {
            shows: Shows::Pages,
            size: None,
            share: 1.,
            min: None,
            max: None,
            resizable: true,
            hidden: false,
        };
        Self {
            entries: vec![pages],
            root: 0,
            floating: Vec::new(),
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
                Shows::Mod(_) | Shows::Pages => true,
                Shows::Split { children, .. } => {
                    children.iter().any(|&child| self.takes_space(child))
                }
            }
    }

    /// Hides the panel with this mod, or shows it if it is hidden. Of several, the first in
    /// the file. Returns whether there is one that doesn't float.
    pub fn show_or_hide_docked_panel(&mut self, mod_id: &str) -> bool {
        let Some(path) = self.find_path_to_docked_panel(mod_id) else {
            return false;
        };
        let is_on_screen = path.iter().all(|&entry| !self.entries[entry].hidden);
        match path.last() {
            Some(&panel) if is_on_screen => self.entries[panel].hidden = true,
            _ => self.show_entries(&path),
        }
        true
    }

    /// Shows the panel with this mod, if it is hidden. Returns whether there is one that
    /// doesn't float.
    pub fn show_docked_panel(&mut self, mod_id: &str) -> bool {
        let path = self.find_path_to_docked_panel(mod_id);
        self.show_entries(path.as_deref().unwrap_or_default());
        path.is_some()
    }

    /// Hides the panel with this mod. Returns whether there is one that doesn't float.
    pub fn hide_docked_panel(&mut self, mod_id: &str) -> bool {
        let path = self.find_path_to_docked_panel(mod_id);
        if let Some(&panel) = path.as_ref().and_then(|path| path.last()) {
            self.entries[panel].hidden = true;
        }
        path.is_some()
    }

    fn show_entries(&mut self, entries: &[EntryIndex]) {
        for &entry in entries {
            self.entries[entry].hidden = false;
        }
    }

    /// The panel is last, after every row and column that it is in.
    fn find_path_to_docked_panel(&self, mod_id: &str) -> Option<Vec<EntryIndex>> {
        let mut path = Vec::new();
        self.add_path_to_docked_panel(mod_id, self.root, &mut path)
            .then_some(path)
    }

    fn add_path_to_docked_panel(
        &self,
        mod_id: &str,
        entry: EntryIndex,
        path: &mut Vec<EntryIndex>,
    ) -> bool {
        path.push(entry);
        let is_found = match &self.entries[entry].shows {
            Shows::Mod(panel) => panel.mod_id == mod_id,
            Shows::Pages => false,
            Shows::Split { children, .. } => children
                .iter()
                .any(|&child| self.add_path_to_docked_panel(mod_id, child, path)),
        };
        if !is_found {
            path.pop();
        }
        is_found
    }

    /// Whether a panel with this mod is in a row or column, hidden or not.
    pub fn has_docked_panel(&self, mod_id: &str) -> bool {
        self.find_path_to_docked_panel(mod_id).is_some()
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
                Shows::Mod(_) => false,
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
    id: Option<String>,
    size: Option<f32>,
    min: Option<f32>,
    max: Option<f32>,
    resizable: Option<bool>,
    hidden: Option<bool>,
    /// Only in the first entry, like `menu`.
    floating: Option<Vec<FloatingPanelInFile>>,
    menu: Option<MenusInFile>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

#[derive(Deserialize)]
struct FloatingPanelInFile {
    r#mod: Option<String>,
    id: Option<String>,
    width: Option<f32>,
    height: Option<f32>,
    position: Option<Value>,
    frameless: Option<bool>,
    #[serde(rename = "closeOnClickOutside")]
    close_on_click_outside: Option<bool>,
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
    Ok(UnderstoodLayout {
        tree: LayoutTree {
            entries: reader.entries,
            root,
            floating,
        },
        menu: menu.unwrap_or_default(),
        warnings: reader.warnings,
    })
}

#[derive(Default)]
struct LayoutReader {
    entries: Vec<Entry>,
    warnings: Vec<String>,
    ids: HashSet<String>,
    has_pages: bool,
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
        let min = read_length("min", entry.min, location)?;
        let max = read_length("max", entry.max, location)?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(format!("{location}: \"min\" is larger than \"max\""));
        }
        let id = entry.id.or_else(|| entry.r#mod.clone());
        if let Some(id) = &id {
            self.add_id(id)?;
        }
        let shows = match (entry.row, entry.column, entry.r#mod, entry.pages) {
            (Some(row), None, None, None) => {
                self.add_split(Axis::Horizontal, row, "row", location)?
            }
            (None, Some(column), None, None) => {
                self.add_split(Axis::Vertical, column, "column", location)?
            }
            (None, None, Some(mod_id), None) => Shows::Mod(Panel {
                id: id.unwrap_or_else(|| mod_id.clone()),
                mod_id,
                is_frameless: false,
            }),
            (None, None, None, Some(pages)) => {
                self.read_pages(&pages, location)?;
                Shows::Pages
            }
            _ => {
                return Err(format!(
                    "{location}: needs exactly one of \"row\", \"column\", \"mod\" or \"pages\""
                ));
            }
        };
        self.entries.push(Entry {
            shows,
            size,
            share: 1.,
            min,
            max,
            resizable: entry.resizable.unwrap_or(true),
            hidden: entry.hidden.unwrap_or(false),
        });
        Ok(self.entries.len() - 1)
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
        let mod_id = panel
            .r#mod
            .ok_or_else(|| format!("{location}: needs a \"mod\""))?;
        let read = |name, length| match read_length(name, length, location)? {
            Some(length) if length > px(0.) => Ok(length),
            _ => Err(format!(
                "{location}: needs a \"width\" and a \"height\", in pixels, such as 440"
            )),
        };
        let is_frameless = panel.frameless.unwrap_or(false);
        let size = match is_frameless {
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
        let position = match panel.position {
            None => FloatingPosition::default(),
            Some(position) => serde_json::from_value(position)
                .map_err(|_| format!("{location}: \"position\" must be {NAMES_OF_POSITIONS}"))?,
        };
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
        })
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

    const SHIPPED: &str = r#"{ "row": [{ "mod": "shipped" }, { "pages": true }] }"#;

    /// The panels' IDs and mods, from your file or else the shipped one.
    fn choose(yours: &str) -> (Vec<(String, String)>, ChosenLayout) {
        let layout = choose_layout(vec![file("yours", yours), file("shipped", SHIPPED)]);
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
        assert!(layout.errors.is_empty());
        assert!(layout.warnings.is_empty());
    }

    #[test]
    fn a_layout_with_a_mistake_is_refused_and_the_next_one_is_used() {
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
            assert_eq!(panels, [("shipped".into(), "shipped".into())], "{yours}");
            assert_eq!(layout.errors.len(), 1, "{yours}");
            assert!(layout.errors[0].starts_with("Layout error in yours: "));
            assert!(layout.errors[0].contains(expected), "{}", layout.errors[0]);
            assert_eq!(layout.file, Some("shipped".into()));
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
        assert!(layout.errors.is_empty() && layout.warnings.is_empty());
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
    fn a_frameless_panel_has_no_size_and_can_stay_in_a_corner() {
        let (_, layout) = choose(
            r#"{ "pages": true, "floating": [
                { "mod": "a", "frameless": true, "position": "bottomLeft", "closeOnClickOutside": false },
                { "mod": "b", "frameless": true, "width": 9 }
            ] }"#,
        );
        assert!(layout.errors.is_empty());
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
        assert!(layout.menu.mods.is_empty() && layout.errors.is_empty());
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
        assert!(layout.errors.is_empty());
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
    fn pages_can_be_left_out() {
        let (panels, layout) = choose(r#"{ "mod": "a" }"#);
        assert_eq!(panels.len(), 1);
        assert!(layout.errors.is_empty());
        assert!(!layout.tree.shows_pages());
    }

    #[test]
    fn with_no_usable_layout_the_page_is_still_shown() {
        let unreadable = TextFile {
            path: "shipped".into(),
            text: Err("permission denied".into()),
        };
        let layout = choose_layout(vec![file("yours", "{"), unreadable]);
        assert!(layout.tree.shows_pages());
        assert_eq!(layout.file, None);
        assert_eq!(layout.errors.len(), 2);
        assert!(layout.errors[1].contains("permission denied"));
        assert!(choose_layout(Vec::new()).tree.shows_pages());
    }
}
