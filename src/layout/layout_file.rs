//! Understands the text of `layout.json`. The format is in docs/05-ui.md.

use crate::mod_finder::TextFile;
use gpui::{Axis, Pixels, px};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{collections::HashSet, path::PathBuf};

/// A layout that makes sense, and what was wrong on the way to it.
pub struct ChosenLayout {
    pub(super) tree: LayoutTree,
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
}

/// Uses the first file that makes sense. If none does, the page gets the whole
/// window, so there is always something to show.
pub fn choose_layout(files: Vec<TextFile>) -> ChosenLayout {
    let mut errors = Vec::new();
    for TextFile { path: file, text } in files {
        let path = file.display();
        match text.and_then(|text| understand_layout(&text)) {
            Ok((tree, warnings)) => {
                let warnings = warnings.iter().map(|warning| format!("{path}: {warning}"));
                return ChosenLayout {
                    tree,
                    errors,
                    warnings: warnings.collect(),
                    file: Some(file),
                };
            }
            Err(error) => errors.push(format!("{path}: {error}")),
        }
    }
    ChosenLayout {
        tree: LayoutTree::with_only_pages(),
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
    /// Every panel, including hidden ones.
    pub fn panels(&self) -> impl Iterator<Item = &Panel> {
        self.entries.iter().filter_map(|entry| match &entry.shows {
            Shows::Mod(panel) => Some(panel),
            _ => None,
        })
    }

    /// Every panel that isn't hidden, and isn't in something hidden.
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
        }
    }

    /// The entries of a row or column that take up space.
    pub fn visible_among(&self, children: &[EntryIndex]) -> Vec<EntryIndex> {
        let visible = children.iter().copied();
        visible
            .filter(|&child| !self.entries[child].hidden)
            .collect()
    }

    /// Whether web pages have an area on screen.
    pub fn shows_pages(&self) -> bool {
        self.shows_pages_in(self.root)
    }

    fn shows_pages_in(&self, entry: EntryIndex) -> bool {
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
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

/// The second part of the answer is warnings.
fn understand_layout(text: &str) -> Result<(LayoutTree, Vec<String>), String> {
    let root: EntryInFile = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut reader = LayoutReader::default();
    let root = reader.add(root, "the first entry")?;
    let tree = LayoutTree {
        entries: reader.entries,
        root,
    };
    Ok((tree, reader.warnings))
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
        let size = read_length("size", entry.size, location)?;
        let min = read_length("min", entry.min, location)?;
        let max = read_length("max", entry.max, location)?;
        if let (Some(min), Some(max)) = (min, max)
            && min > max
        {
            return Err(format!("{location}: \"min\" is larger than \"max\""));
        }
        let id = entry.id.or_else(|| entry.r#mod.clone());
        if let Some(id) = &id
            && !self.ids.insert(id.clone())
        {
            return Err(format!(
                "two entries have the id \"{id}\". Give one of them another \"id\""
            ));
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
            (r#"{ "mod": "a", "max": 1e300 }"#, "\"max\""),
            (r#"{ "mod": "a", "min": 20, "max": 10 }"#, "larger than"),
        ] {
            let (panels, layout) = choose(yours);
            assert_eq!(panels, [("shipped".into(), "shipped".into())], "{yours}");
            assert_eq!(layout.errors.len(), 1, "{yours}");
            assert!(layout.errors[0].starts_with("yours: "));
            assert!(layout.errors[0].contains(expected), "{}", layout.errors[0]);
            assert_eq!(layout.file, Some("shipped".into()));
        }
    }

    #[test]
    fn unknown_settings_are_ignored_with_a_warning() {
        let (panels, layout) = choose(
            r#"{ "row": [
                { "mod": "a", "colour": "red" },
                { "pages": { "header": "pane-header" } }
            ] }"#,
        );
        assert_eq!(panels, [("a".into(), "a".into())]);
        assert!(layout.errors.is_empty());
        assert_eq!(layout.warnings.len(), 2);
        assert!(layout.warnings[0].contains("\"colour\""));
        assert!(layout.warnings[1].contains("\"header\""));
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
