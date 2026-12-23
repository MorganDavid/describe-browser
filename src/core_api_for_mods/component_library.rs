//! `core/component-library`: buttons and such that any view mod can have, and work that several
//! of them share but draw in their own way, such as finding suggestions. It is JavaScript, so
//! that an agent can copy a component into a mod and change it there. So each file only uses
//! what every mod can, and not the other files.

use crate::mod_runtime::ModuleInJavaScript;

/// Keep this in step with `component-library/`.
pub(super) const COMPONENT_LIBRARY: ModuleInJavaScript = ModuleInJavaScript {
    name: "core/component-library",
    first_file: "index.js",
    files: &[
        ("index.js", include_str!("../../component-library/index.js")),
        (
            "address-field.js",
            include_str!("../../component-library/address-field.js"),
        ),
        (
            "back-and-forward-buttons.js",
            include_str!("../../component-library/back-and-forward-buttons.js"),
        ),
        (
            "connection-problem.js",
            include_str!("../../component-library/connection-problem.js"),
        ),
        (
            "context-menu.js",
            include_str!("../../component-library/context-menu.js"),
        ),
        (
            "copy-button.js",
            include_str!("../../component-library/copy-button.js"),
        ),
        (
            "downloads-button.js",
            include_str!("../../component-library/downloads-button.js"),
        ),
        (
            "new-tab-button.js",
            include_str!("../../component-library/new-tab-button.js"),
        ),
        (
            "panel-resize-handle.js",
            include_str!("../../component-library/panel-resize-handle.js"),
        ),
        (
            "reload-button.js",
            include_str!("../../component-library/reload-button.js"),
        ),
        (
            "search-suggestions.js",
            include_str!("../../component-library/search-suggestions.js"),
        ),
        (
            "tab-list-for-horizontal-tabs.js",
            include_str!("../../component-library/tab-list-for-horizontal-tabs.js"),
        ),
        (
            "tab-list-for-vertical-tabs.js",
            include_str!("../../component-library/tab-list-for-vertical-tabs.js"),
        ),
        (
            "window-drag-area.js",
            include_str!("../../component-library/window-drag-area.js"),
        ),
    ],
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs, path::Path};

    #[test]
    fn every_component_is_there_and_can_be_copied_by_itself() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("component-library");
        let in_folder = fs::read_dir(folder).unwrap().map(|file| {
            let name = file.unwrap().file_name();
            name.to_string_lossy().into_owned()
        });
        let in_folder: BTreeSet<_> = in_folder.filter(|name| name.ends_with(".js")).collect();
        let known = COMPONENT_LIBRARY
            .files
            .iter()
            .map(|(name, _)| name.to_string());
        assert_eq!(known.collect::<BTreeSet<_>>(), in_folder);
        let (_, index) = COMPONENT_LIBRARY.files[0];
        for (name, code) in &COMPONENT_LIBRARY.files[1..] {
            assert!(index.contains(&format!("from \"./{name}\"")), "{name}");
            assert!(!code.contains("from \"."), "{name} uses another file");
            assert!(!code.contains(COMPONENT_LIBRARY.name), "{name}");
        }
    }
}
